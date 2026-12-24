import { describe, expect, test } from "vitest";
import { arrange, guides, snapMove, type Rect } from "#lib/align.ts";

const rect = (l: number, t: number, w = 100, h = 50): Rect => ({ l, t, r: l + w, b: t + h });

describe("snapMove", () => {
  test("alone, a field sits on the grid", () => {
    expect(snapMove(rect(35, 50), [], 24)).toEqual({ l: 24, t: 48 });
  });
  test("it never leaves the board", () => {
    expect(snapMove(rect(-80, -30), [], 24)).toEqual({ l: 0, t: 0 });
  });
  test("the edge of another field wins over a grid place as near", () => {
    // 247 is 7 px from the grid at 240 and 8 px from the field at 255.
    expect(snapMove(rect(247, 500), [rect(255, 0)], 24).l).toBe(255);
  });
  test("between two fields it finds equal gaps", () => {
    const others = [rect(0, 0), rect(330, 0)];
    expect(snapMove(rect(168, 0), others, 24).l).toBe(165);
  });
});

describe("guides", () => {
  test("fields with the same left edge get a line along both", () => {
    expect(guides(rect(48, 200, 80), [rect(48, 0)])).toContainEqual({ l: 48, t: 0, w: 0, h: 250 });
  });
  test("nothing in line, no guides", () => {
    expect(guides(rect(500, 500), [rect(0, 0, 90, 40)])).toEqual([]);
  });
});

describe("arrange", () => {
  const rects = [rect(0, 0), rect(150, 40, 50), rect(400, 10, 200)];
  test("left, right and centre move only sideways", () => {
    expect(arrange(rects, "left").map((p) => p.l)).toEqual([0, 0, 0]);
    expect(arrange(rects, "right").map((p) => p.l)).toEqual([500, 550, 400]);
    expect(arrange(rects, "center").map((p) => p.l)).toEqual([250, 275, 200]);
    expect(arrange(rects, "left").map((p) => p.t)).toEqual([0, 40, 10]);
  });
  test("top, bottom and middle move only up and down", () => {
    expect(arrange(rects, "top").map((p) => p.t)).toEqual([0, 0, 0]);
    expect(arrange(rects, "bottom").map((p) => p.t)).toEqual([40, 40, 40]);
    expect(arrange(rects, "middle").map((p) => p.l)).toEqual([0, 150, 400]);
  });
  test("spreading keeps the outer ones and evens out the gaps", () => {
    const at = arrange(rects, "spreadX").map((p) => p.l);
    expect(at).toEqual([0, 225, 400]);
  });
  test("the order of the fields does not matter", () => {
    expect(arrange([...rects].reverse(), "spreadX").map((p) => p.l)).toEqual([400, 225, 0]);
  });
});
