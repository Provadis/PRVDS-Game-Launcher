// Placing tiles of different sizes on the slot grid of a board's field.
import { MAX_FIELD_COLS, MAX_FIELD_ROWS, TILE_SIZES, type BoardField, type BoardSlot, type TileSize } from "./types";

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

/** A game from the list: into a free slot, into the switcher there, or in
 * place of the game there. */
export function replaceAt(f: BoardField, gameId: number, spot: Spot): Plan {
  const there = f.slots.find((s) => overlap(s, spot));
  const at = there ?? spot;
  const size = there?.size ?? "normal";
  const tile = there?.others?.length ? withGames(there, [...gamesOf(there), gameId]) : [{ col: at.col, row: at.row, gameId, size }];
  const slots = [...f.slots.filter((s) => s !== there), ...tile];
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

// ---- switchers: one tile for several games ----------------------------------

/** All games of a tile, in order. */
export const gamesOf = (s: BoardSlot) => [s.gameId, ...(s.others ?? [])];

/** The tile with these games instead, or none if there are none. */
export function withGames(s: BoardSlot, games: number[]): BoardSlot[] {
  const [gameId, ...others] = new Set(games);
  return gameId === undefined ? [] : [{ ...s, gameId, others }];
}

/** Puts the games of several tiles into the first of them. */
export function group(f: BoardField, tiles: BoardSlot[]): BoardSlot[] {
  const [first, ...rest] = [...tiles].sort((a, b) => a.row - b.row || a.col - b.col);
  return f.slots.flatMap((s) => (s === first ? withGames(first, [first, ...rest].flatMap(gamesOf)) : rest.includes(s) ? [] : [s]));
}

/** Takes games out of a switcher and gives each a free slot of its own, from
 * the switcher on. Without room the field grows as little as it can, to a size
 * that `fits`; null if there is none. A game left alone is a normal tile again. */
export function release(f: BoardField, tile: BoardSlot, games: number[], fits: (cols: number, rows: number) => boolean) {
  const others = f.slots.filter((s) => s !== tile);
  const stays = withGames(tile, gamesOf(tile).filter((g) => !games.includes(g)));
  if (stays[0] && !stays[0].others?.length) stays[0].size = "normal";
  const taken = new Set([...others, ...stays].flatMap((s) => area(s).map(String)));
  const missing = games.length - (f.cols * f.rows - taken.size);
  let { cols, rows } = f;
  if (missing > 0) {
    const wider = f.cols + Math.ceil(missing / f.rows);
    const taller = f.rows + Math.ceil(missing / f.cols);
    const sizes = [
      { cols: wider, rows: f.rows },
      { cols: f.cols, rows: taller },
    ].filter((s) => s.cols <= MAX_FIELD_COLS && s.rows <= MAX_FIELD_ROWS && fits(s.cols, s.rows));
    if (!sizes.length) return null;
    ({ cols, rows } = sizes.reduce((a, b) => (b.cols * b.rows < a.cols * a.rows ? b : a)));
  }
  const free: { col: number; row: number }[] = [];
  for (let row = 0; row < rows; row++) for (let col = 0; col < cols; col++) if (!taken.has(String([col, row]))) free.push({ col, row });
  const after = free.findIndex((s) => s.row > tile.row || (s.row === tile.row && s.col >= tile.col));
  const spots = after < 0 ? free : [...free.slice(after), ...free.slice(0, after)];
  const single = games.map((gameId, i): BoardSlot => ({ ...spots[i], gameId, size: "normal" }));
  return { cols, rows, slots: [...others, ...stays, ...single] };
}
