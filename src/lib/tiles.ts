// Placing tiles of different sizes on the slot grid of a board's field.
import { TILE_SIZES, type BoardField, type BoardSlot, type TileSize } from "./types";

type Spot = { col: number; row: number; size: TileSize };
type Tile = { col: number; row: number; size?: TileSize };

export const span = (size: TileSize | undefined) => TILE_SIZES.find((s) => s.id === size) ?? TILE_SIZES[0];

/** The slots a tile covers. */
export function area(s: Tile): [number, number][] {
  const { cols, rows } = span(s.size);
  return Array.from({ length: cols * rows }, (_, i) => [s.col + (i % cols), s.row + Math.floor(i / cols)]);
}

function overlap(a: Tile, b: Tile) {
  const [x, y] = [span(a.size), span(b.size)];
  return a.col < b.col + y.cols && b.col < a.col + x.cols && a.row < b.row + y.rows && b.row < a.row + x.rows;
}

/** Whether all tiles lie inside the field without touching each other. */
function valid(f: BoardField, slots: BoardSlot[]) {
  return slots.every((s, i) => {
    const { cols, rows } = span(s.size);
    if (s.col < 0 || s.row < 0 || s.col + cols > f.cols || s.row + rows > f.rows) return false;
    return slots.slice(i + 1).every((o) => !overlap(s, o));
  });
}

const same = (a: Tile, b: Tile) => a.col === b.col && a.row === b.row;

/** Where a tile goes in another size without pushing other games away. It
 * grows to the right and down if it can, else to the left or up. */
export function placeFor(f: BoardField, slot: BoardSlot, size: TileSize): { col: number; row: number } | null {
  const others = f.slots.filter((s) => !same(s, slot));
  const { cols, rows } = span(size);
  for (let up = 0; up < rows; up++)
    for (let left = 0; left < cols; left++) {
      const to = { col: slot.col - left, row: slot.row - up };
      if (valid(f, [{ ...slot, ...to, size }, ...others])) return to;
    }
  return null;
}

/** The spot for a tile dropped on a slot, moved inside at the edges. */
export function dropSpot(f: BoardField, col: number, row: number, size: TileSize, moving?: BoardSlot): Spot | null {
  const { cols, rows } = span(size);
  if (cols > f.cols || rows > f.rows) return null;
  const onto = f.slots.find((s) => s !== moving && overlap(s, { col, row }));
  // On a tile of the same size: right on it, so they trade places.
  if (onto && span(onto.size).id === span(size).id) return { col: onto.col, row: onto.row, size };
  return { col: Math.min(col, f.cols - cols), row: Math.min(row, f.rows - rows), size };
}

type Plan = { landing: Spot; slots: [BoardField, BoardSlot[]][] };

/** A game from the list: into a free slot, or in place of the game there. */
export function replaceAt(f: BoardField, gameId: number, spot: Spot): Plan {
  const there = f.slots.find((s) => overlap(s, spot));
  const at = there ?? spot;
  const size = there?.size ?? "normal";
  const slots = [...f.slots.filter((s) => s !== there), { col: at.col, row: at.row, gameId, size }];
  return { landing: { col: at.col, row: at.row, size }, slots: [[f, slots]] };
}

/** A game from another slot. What is in its way goes to where it was; null
 * if that has no room for it. */
export function swapInto(from: BoardField, src: BoardSlot, to: BoardField, spot: Spot): Plan | null {
  const inWay = to.slots.filter((s) => s !== src && overlap(s, spot));
  let at = spot;
  // A small tile on a larger one: they trade corners.
  if (inWay.length === 1 && area(inWay[0]).length > area(spot).length) at = { ...spot, col: inWay[0].col, row: inWay[0].row };
  const moved = inWay.map((s) => ({ ...s, col: src.col + s.col - at.col, row: src.row + s.row - at.row }));
  const rest = (f: BoardField) => f.slots.filter((s) => s !== src && !inWay.includes(s));
  const tile = { ...src, col: at.col, row: at.row };
  const target = [...rest(to), tile, ...(from === to ? moved : [])];
  if (!valid(to, target)) return null;
  const slots: Plan["slots"] = [[to, target]];
  if (from !== to) {
    const source = [...rest(from), ...moved];
    if (!valid(from, source)) return null;
    slots.push([from, source]);
  }
  return { landing: at, slots };
}
