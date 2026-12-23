// Undo for a board that is being edited: snapshots of the whole draft.
import type { Board } from "./types";

/** Changes that come in many small steps, from typing or a slider. */
const STEPWISE = ["name", "title", "dim", "borderColor"];
/** A pause this long (ms) starts a new action. */
const PAUSE = 1000;
const MAX_STEPS = 100;

/** The one stepwise value that differs, or null if anything else does. */
function stepwiseChange(a: Board, b: Board): string | null {
  const rest = (x: Board) => JSON.stringify(x, (k, v) => (STEPWISE.includes(k) ? null : v));
  if (rest(a) !== rest(b)) return null;
  const values = (x: Board) =>
    new Map<string, unknown>([
      ["name", x.name],
      ["dim", x.background?.dim],
      ...x.fields.flatMap((f): [string, unknown][] => [
        [`title ${f.id}`, f.title],
        [`color ${f.id}`, f.borderColor],
      ]),
    ]);
  const before = values(a);
  const changed = [...values(b)].filter(([k, v]) => before.get(k) !== v);
  return changed.length === 1 ? changed[0][0] : null;
}

const equal = (a: Board | undefined, b: Board) => JSON.stringify(a) === JSON.stringify(b);

export class UndoSteps {
  #past = $state.raw<Board[]>([]);
  #now: Board | null = null;
  #last: { what: string | null; at: number } = { what: null, at: 0 };

  get any() {
    return this.#past.length > 0;
  }

  /** Starts over with this board, or with none. */
  reset(board: Board | null) {
    this.#past = [];
    this.#now = board;
    this.#last = { what: null, at: 0 };
  }

  /** Takes note of the board after a change. */
  record(board: Board) {
    if (!this.#now || equal(this.#now, board)) return;
    const what = stepwiseChange(this.#now, board);
    const at = Date.now();
    const goesOn = what !== null && what === this.#last.what && at - this.#last.at < PAUSE;
    if (!goesOn) this.#past = [...this.#past, this.#now].slice(-MAX_STEPS);
    // Typed and deleted again: nothing left to undo.
    else if (equal(this.#past.at(-1), board)) this.#past = this.#past.slice(0, -1);
    this.#now = board;
    this.#last = { what, at };
  }

  /** The board before the last action. */
  undo(): Board | null {
    const board = this.#past.at(-1);
    if (!board) return null;
    this.#past = this.#past.slice(0, -1);
    this.#now = board;
    this.#last = { what: null, at: 0 };
    return board;
  }
}
