// How large the fields of a board are drawn, which depends on the window.
import { CH, CW, GAP, HEAD, PAD, SCROLLBAR, STEP, colsW, coversH, gridCols, left, toStep, top } from "./fields";
import type { Board, BoardField } from "../types";

const MAIN_PAD = 48;

export class BoardLayout {
  /** The board as it is shown. */
  readonly #shown: () => Board | null;
  // A field is at most as wide as the window; anything wider scrolls
  // sideways inside the field.
  mainW = $state(0);

  constructor(shown: () => Board | null) {
    this.#shown = shown;
  }

  maxW(left: number) {
    const avail = Math.floor((this.mainW - 2 * MAIN_PAD - left) / STEP) * STEP;
    return Math.max(colsW(1), avail);
  }

  /** Shown width of a field where it is. */
  fieldW = (f: BoardField) => Math.min(colsW(f.cols), this.mainW ? this.maxW(left(f)) : Infinity);

  /** Whether the field's games are wider than the field. */
  scrolls = (f: BoardField) => colsW(gridCols(f)) > this.fieldW(f);

  /** The least room below the covers. */
  minFoot = (f: BoardField) => 2 * PAD + (this.scrolls(f) ? SCROLLBAR : 0);

  naturalH = (f: BoardField) => toStep(HEAD + coversH(f) + this.minFoot(f));

  fieldH = (f: BoardField) => Math.max(this.naturalH(f), f.height ?? 0);

  bottom = (f: BoardField) => top(f) + this.fieldH(f);

  stretched = (f: BoardField) => this.fieldH(f) > this.naturalH(f);

  /** Height of a slot. A field pulled to the edge of another one shares its
   * extra height among its rows, so that the covers end level as well. */
  slotH(f: BoardField) {
    if (!this.stretched(f)) return CH;
    const mate = this.#shown()?.fields.find((o) => o.id !== f.id && !this.stretched(o) && this.bottom(o) === this.bottom(f));
    const foot = Math.max(this.minFoot(f), mate ? this.naturalH(mate) - HEAD - coversH(mate) : 0);
    return Math.max(CH, (this.fieldH(f) - HEAD - foot - (f.rows - 1) * GAP) / f.rows);
  }

  rect(f: BoardField, cols = f.cols, rows = f.rows) {
    const g = { ...f, cols, rows };
    return { l: left(g), t: top(g), r: left(g) + this.fieldW(g), b: this.bottom(g) };
  }
}
