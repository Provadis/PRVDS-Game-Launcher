import { describe, expect, test } from "vitest";
import { area, dropSpot, gamesOf, group, release, replaceAt, resizeIn, span, swapInto, withGames } from "#lib/tiles.ts";
import type { BoardField, BoardSlot } from "#lib/types.ts";

const slot = (gameId: number, col: number, row = 0, more: Partial<BoardSlot> = {}): BoardSlot => ({ col, row, gameId, ...more });
const field = (cols: number, rows: number, ...slots: BoardSlot[]): BoardField => ({ id: "f", title: "", x: 0, y: 0, cols, rows, slots });
const always = () => true;
const never = () => false;

/** Every tile inside the field, and no slot taken twice. */
function expectValid(f: { cols: number; rows: number; slots: BoardSlot[] }) {
  const taken = f.slots.flatMap(area);
  expect(new Set(taken.map(String)).size).toBe(taken.length);
  for (const [col, row] of taken) {
    expect(col).toBeGreaterThanOrEqual(0);
    expect(row).toBeGreaterThanOrEqual(0);
    expect(col).toBeLessThan(f.cols);
    expect(row).toBeLessThan(f.rows);
  }
}
const at = (slots: BoardSlot[], id: number) => slots.find((s) => gamesOf(s).includes(id));

test("the slots a tile takes", () => {
  expect(span({})).toMatchObject({ cols: 1, rows: 1 });
  expect(span({ size: "banner" })).toMatchObject({ cols: 3, rows: 1 });
  expect(span({ size: "custom", cols: 4, rows: 2 })).toEqual({ cols: 4, rows: 2 });
  expect(area({ col: 1, row: 1, size: "big" })).toEqual([[1, 1], [2, 1], [1, 2], [2, 2]]);
});

describe("resizing", () => {
  test("with room, the others stay and the field keeps its size", () => {
    const small = slot(1, 0);
    const f = field(5, 2, small, slot(2, 3));
    const out = resizeIn(f, small, { size: "big" }, never)!;
    expect(out).toMatchObject({ cols: 5, rows: 2 });
    expect(at(out.slots, 1)).toMatchObject({ col: 0, row: 0, size: "big" });
    expect(at(out.slots, 2)).toMatchObject({ col: 3, row: 0 });
    expectValid(out);
  });
  test("what is in the way moves aside", () => {
    const small = slot(1, 0);
    const f = field(5, 1, small, slot(2, 1), slot(3, 2));
    const out = resizeIn(f, small, { size: "banner" }, never)!;
    expect(out.slots).toHaveLength(3);
    expectValid(out);
  });
  test("without room the field grows, unless it can't", () => {
    const small = slot(1, 0);
    const f = field(2, 1, small, slot(2, 1));
    const out = resizeIn(f, small, { size: "big" }, always)!;
    expect(out.cols * out.rows).toBeGreaterThanOrEqual(5);
    expectValid(out);
    expect(resizeIn(f, small, { size: "big" }, never)).toBeNull();
  });
  test("a band pulled by its corner keeps its place", () => {
    const band = slot(1, 1, 0, { others: [2], flow: "horizontal", size: "banner" });
    const out = resizeIn(field(6, 1, band), band, { size: "custom", cols: 4, rows: 1 }, never, true)!;
    expect(at(out.slots, 1)).toMatchObject({ col: 1, row: 0, cols: 4, rows: 1 });
  });
  test("back to normal drops the size of a band", () => {
    const band = slot(1, 0, 0, { size: "custom", cols: 4, rows: 1 });
    const out = resizeIn(field(4, 1, band), band, { size: "normal" }, never)!;
    expect(out.slots[0].cols).toBeUndefined();
  });
});

describe("dropping", () => {
  test("a large tile stays inside the field", () => {
    expect(dropSpot(field(4, 2), 3, 1, { size: "big" })).toMatchObject({ col: 2, row: 0 });
    expect(dropSpot(field(2, 1), 0, 0, { size: "big" })).toBeNull();
  });
  test("a game from the list takes a free slot or the place of another", () => {
    const f = field(2, 1, slot(1, 0));
    expect(replaceAt(f, 9, { col: 1, row: 0 }).slots[0][1]).toHaveLength(2);
    const [[, slots]] = replaceAt(f, 9, { col: 0, row: 0 }).slots;
    expect(slots.map((s) => s.gameId)).toEqual([9]);
  });
  test("on a switcher it joins the others, once", () => {
    const f = field(2, 1, slot(1, 0, 0, { others: [2] }));
    expect(gamesOf(replaceAt(f, 3, { col: 0, row: 0 }).slots[0][1][0])).toEqual([1, 2, 3]);
    expect(gamesOf(replaceAt(f, 2, { col: 0, row: 0 }).slots[0][1][0])).toEqual([1, 2]);
  });
  test("games trade places within a field and between two", () => {
    const [a, b] = [slot(1, 0), slot(2, 1)];
    const f = field(2, 1, a, b);
    const [[, slots]] = swapInto(f, a, f, { col: 1, row: 0 })!.slots;
    expect(at(slots, 1)?.col).toBe(1);
    expect(at(slots, 2)?.col).toBe(0);

    const c = slot(3, 0);
    const other = { ...field(1, 1, c), id: "g" };
    const moved = new Map(swapInto(f, a, other, { col: 0, row: 0 })!.slots.map(([f, s]) => [f.id, s]));
    expect(moved.get("g")!.map((s) => s.gameId)).toEqual([1]);
    expect(moved.get("f")!.map((s) => s.gameId).sort()).toEqual([2, 3]);
  });
  test("no trade if the other tile does not fit in the old place", () => {
    const small = slot(1, 0);
    const big = { ...field(2, 2, slot(2, 0, 0, { size: "big" })), id: "g" };
    expect(swapInto(field(1, 1, small), small, big, { col: 0, row: 0 })).toBeNull();
  });
});

describe("switchers", () => {
  test("no game twice, and no tile without games", () => {
    expect(gamesOf(withGames(slot(1, 0), [4, 4, 5])[0])).toEqual([4, 5]);
    expect(withGames(slot(1, 0), [])).toEqual([]);
  });
  test("several tiles become one, in the place of the first", () => {
    const [a, b, c] = [slot(1, 2), slot(2, 0), slot(3, 1)];
    const slots = group(field(3, 1, a, b, c), [a, b]);
    expect(slots).toHaveLength(2);
    expect(at(slots, 1)).toMatchObject({ col: 0, gameId: 2, others: [1] });
  });
  test("a game taken out gets its own slot; one left alone is a normal tile", () => {
    const tile = slot(1, 0, 0, { size: "banner", others: [2], flow: "horizontal" });
    const out = release(field(3, 1, tile), tile, [2], never)!;
    expect(at(out.slots, 1)).toMatchObject({ size: "normal", flow: "single", others: [] });
    expect(at(out.slots, 2)).toMatchObject({ col: 1, row: 0 });
    expectValid(out);
  });
  test("without room the field grows, unless it can't", () => {
    const tile = slot(1, 0, 0, { others: [2, 3] });
    const f = field(1, 1, tile);
    expect(release(f, tile, [2, 3], never)).toBeNull();
    const out = release(f, tile, [2, 3], always)!;
    expect(out.slots).toHaveLength(3);
    expectValid(out);
  });
});
