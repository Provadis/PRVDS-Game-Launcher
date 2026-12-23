// Placing tiles of different sizes on the slot grid of a board's field.
import { MAX_FIELD_COLS, MAX_FIELD_ROWS, TILE_SIZES, type BoardField, type BoardSlot, type Format } from "./types";

export type Spot = { col: number; row: number } & Format;

/** Columns and rows a tile takes. */
export function span(s: Format): { cols: number; rows: number } {
  if (s.size === "custom") return { cols: s.cols ?? 1, rows: s.rows ?? 1 };
  return TILE_SIZES.find((t) => t.id === s.size) ?? TILE_SIZES[0];
}

/** Only the size of a tile. */
const formatOf = ({ size = "normal", cols, rows }: Format): Format => (size === "custom" ? { size, cols, rows } : { size });

/** The slots a tile covers. */
export function area(s: Spot): [number, number][] {
  const { cols, rows } = span(s);
  return Array.from({ length: cols * rows }, (_, i) => [s.col + (i % cols), s.row + Math.floor(i / cols)]);
}

function overlap(a: Spot, b: Spot) {
  const [x, y] = [span(a), span(b)];
  return a.col < b.col + y.cols && b.col < a.col + x.cols && a.row < b.row + y.rows && b.row < a.row + x.rows;
}

/** Whether all tiles lie inside the field without touching each other. */
function valid(f: BoardField, slots: BoardSlot[]) {
  return slots.every((s, i) => {
    const { cols, rows } = span(s);
    if (s.col < 0 || s.row < 0 || s.col + cols > f.cols || s.row + rows > f.rows) return false;
    return slots.slice(i + 1).every((o) => !overlap(s, o));
  });
}

/** Pushes tiles out of the way of `tile` in one direction, and what they hit
 * in turn. Null if one would leave the field. */
function pushAway(tile: BoardSlot, others: BoardSlot[], cols: number, rows: number, dx: number, dy: number): BoardSlot[] | null {
  const out = others.map((s) => ({ ...s }));
  const pushing: BoardSlot[] = [tile];
  for (const by of pushing)
    for (const s of out) {
      if (s === by || !overlap(s, by)) continue;
      const [own, its] = [span(s), span(by)];
      if (dx) s.col = dx > 0 ? by.col + its.cols : by.col - own.cols;
      if (dy) s.row = dy > 0 ? by.row + its.rows : by.row - own.rows;
      if (s.col < 0 || s.row < 0 || s.col + own.cols > cols || s.row + own.rows > rows) return null;
      pushing.push(s);
    }
  return out;
}

/** Moves only the tiles under `tile`, each to the nearest free place. */
function moveAside(tile: BoardSlot, others: BoardSlot[], cols: number, rows: number): BoardSlot[] | null {
  const taken = new Set([tile, ...others.filter((s) => !overlap(s, tile))].flatMap((s) => area(s).map(String)));
  const moved = new Map<BoardSlot, BoardSlot>();
  // Large ones first, as they fit in fewer places.
  for (const s of others.filter((s) => overlap(s, tile)).sort((a, b) => area(b).length - area(a).length)) {
    const own = span(s);
    let best: BoardSlot | null = null;
    for (let row = 0; row + own.rows <= rows; row++)
      for (let col = 0; col + own.cols <= cols; col++) {
        const to = { ...s, col, row };
        if ((!best || distance(s, to) < distance(s, best)) && !area(to).some((c) => taken.has(String(c)))) best = to;
      }
    if (!best) return null;
    for (const c of area(best)) taken.add(String(c));
    moved.set(s, best);
  }
  return others.map((s) => moved.get(s) ?? s);
}

const distance = (a: Spot, b: Spot) => Math.abs(a.col - b.col) + Math.abs(a.row - b.row);

/** How many columns and rows a field may gain to make room for one tile. */
const MAX_GROWTH = 6;

/** Gives a tile another size. Tiles in its way move aside, as little as
 * possible; without room the field grows as little as it can, to a size that
 * `fits`. Null if there is none. `anchored` keeps its top left corner. */
export function resizeIn(f: BoardField, tile: BoardSlot, format: Format, fits: (cols: number, rows: number) => boolean, anchored = false) {
  const others = f.slots.filter((s) => s !== tile);
  const own = span(format);
  // The least it takes, also far beyond the field.
  const least = {
    cols: Math.max(f.cols, own.cols + (anchored ? tile.col : 0)),
    rows: Math.max(f.rows, own.rows + (anchored ? tile.row : 0)),
  };
  const steps = Array.from({ length: MAX_GROWTH + 1 }, (_, i) => i);
  const fieldSizes = steps
    .flatMap((c) => steps.map((r) => ({ cols: least.cols + c, rows: least.rows + r })))
    .filter((s) => s.cols <= MAX_FIELD_COLS && s.rows <= MAX_FIELD_ROWS)
    .sort((a, b) => a.cols * a.rows - b.cols * b.rows);
  for (const { cols, rows } of fieldSizes) {
    const grows = cols > f.cols || rows > f.rows;
    if (grows && !fits(cols, rows)) continue;
    let best: { cost: number; slots: BoardSlot[] } | null = null;
    // It grows to the right and down if it can, else to the left or up.
    for (let up = 0; up < (anchored ? 1 : own.rows); up++)
      for (let left = 0; left < (anchored ? 1 : own.cols); left++) {
        const to = { ...tile, col: tile.col - left, row: tile.row - up, cols: undefined, rows: undefined, ...format };
        if (to.col < 0 || to.row < 0 || to.col + own.cols > cols || to.row + own.rows > rows) continue;
        const ways = [
          pushAway(to, others, cols, rows, 1, 0),
          pushAway(to, others, cols, rows, 0, 1),
          pushAway(to, others, cols, rows, -1, 0),
          pushAway(to, others, cols, rows, 0, -1),
          moveAside(to, others, cols, rows),
        ];
        for (const moved of ways) {
          if (!moved) continue;
          // Growing to the other side is better than moving another tile.
          const cost = moved.reduce((n, s, i) => n + distance(s, others[i]), (left + up) / 10);
          if (!best || cost < best.cost) best = { cost, slots: [...moved, to] };
        }
      }
    if (best) return { cols, rows, slots: best.slots };
  }
  return null;
}

/** The spot for a tile dropped on a slot, moved inside at the edges. */
export function dropSpot(f: BoardField, col: number, row: number, format: Format, moving?: BoardSlot): Spot | null {
  const { cols, rows } = span(format);
  if (cols > f.cols || rows > f.rows) return null;
  const onto = f.slots.find((s) => s !== moving && overlap(s, { col, row }));
  // On a tile of the same size: right on it, so they trade places.
  if (onto && span(onto).cols === cols && span(onto).rows === rows) return { col: onto.col, row: onto.row, ...formatOf(format) };
  return { col: Math.min(col, f.cols - cols), row: Math.min(row, f.rows - rows), ...formatOf(format) };
}

type Plan = { landing: Spot; slots: [BoardField, BoardSlot[]][] };

/** A game from the list: into a free slot, into the switcher there, or in
 * place of the game there. */
export function replaceAt(f: BoardField, gameId: number, spot: Spot): Plan {
  const there = f.slots.find((s) => overlap(s, spot));
  const at = there ?? spot;
  const format = formatOf(there ?? {});
  const tile = there?.others?.length ? withGames(there, [...gamesOf(there), gameId]) : [{ col: at.col, row: at.row, gameId, ...format }];
  const slots = [...f.slots.filter((s) => s !== there), ...tile];
  return { landing: { col: at.col, row: at.row, ...format }, slots: [[f, slots]] };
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
  if (stays[0] && !stays[0].others?.length) Object.assign(stays[0], { size: "normal", cols: undefined, rows: undefined, flow: "single" });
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
