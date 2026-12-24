// The fields of a board: where they sit, and which games they show.
import { t } from "../i18n.svelte";
import { app } from "../state.svelte";
import { area, gamesOf } from "../tiles";
import { statusLabel, type BoardField, type Flow, type Game, type TileSize } from "../types";

// Geometry (px). Fields sit on a 24 px grid, covers are 2:3.
export const STEP = 24;
export const CW = 132;
export const CH = 198;
export const GAP = 14;
export const PAD = 16;
export const HEAD = 46;

// Sizes are rounded up to whole grid steps, so field edges line up with
// each other; the covers sit centred in the extra space.
export const toStep = (px: number) => Math.ceil(px / STEP) * STEP;
export const colsW = (cols: number) => toStep(cols * CW + (cols - 1) * GAP + 2 * PAD);
/** Room for the scrollbar of a field that scrolls sideways. */
export const SCROLLBAR = 12;

export const left = (f: BoardField) => f.x * STEP + (f.dx ?? 0);
export const top = (f: BoardField) => f.y * STEP + (f.dy ?? 0);
/** A place in px as a field stores it. */
export const place = (l: number, t: number) => ({ x: Math.floor(l / STEP), dx: l % STEP, y: Math.floor(t / STEP), dy: t % STEP });

/** Height of its rows with covers in their own shape. */
export const coversH = (f: BoardField) => f.rows * CH + (f.rows - 1) * GAP;

/** Shows the games of a collection or with a status instead of placed ones. */
export const auto = (f: BoardField) => f.collectionId != null || f.status != null;
export function autoGames(f: BoardField): Game[] {
  const cid = f.collectionId;
  return app.games
    .filter((g) => !g.hidden && (cid != null ? g.collections.includes(cid) : g.status === f.status))
    .sort((a, b) => a.name.localeCompare(b.name));
}

/** Columns of the slot grid: such a field grows sideways to fit all its games. */
export function gridCols(f: BoardField) {
  if (!auto(f)) return f.cols;
  return Math.max(f.cols, Math.ceil(autoGames(f).length / f.rows));
}

/** With more than one game it is a switcher. */
export type Tile = { col: number; row: number; size: TileSize; cols?: number; rows?: number; games: Game[]; flow?: Flow };
/** Every tile in a field with its place. */
export function placed(f: BoardField): Tile[] {
  if (auto(f)) {
    const cols = gridCols(f);
    return autoGames(f).map((game, i) => ({ col: i % cols, row: Math.floor(i / cols), size: "normal", games: [game] }));
  }
  return f.slots.flatMap((s) => {
    const games = gamesOf(s).flatMap((id) => app.byId.get(id) ?? []);
    return games.length ? [{ col: s.col, row: s.row, size: s.size ?? "normal", cols: s.cols, rows: s.rows, games, flow: s.flow }] : [];
  });
}

export const gameCount = (f: BoardField) => placed(f).reduce((n, p) => n + p.games.length, 0);

/** What the slot grid shows, row by row: tiles and the free slots between. */
export function cells(f: BoardField): Tile[] {
  const out = placed(f);
  const taken = new Set(out.flatMap((p) => area(p).map(String)));
  const cols = gridCols(f);
  for (let row = 0; row < f.rows; row++)
    for (let col = 0; col < cols; col++) if (!taken.has(String([col, row]))) out.push({ col, row, size: "normal", games: [] });
  return out.sort((a, b) => a.row - b.row || a.col - b.col);
}

/** What a field that fills itself shows, for the edit mode. */
export function autoLabel(f: BoardField) {
  if (f.collectionId == null) return t("Status: {name}", { name: statusLabel(f.status ?? "none") });
  const name = app.collections.find((c) => c.id === f.collectionId)?.name;
  return name ? t("Sammlung: {name}", { name }) : t("Sammlung (gelöscht)");
}
