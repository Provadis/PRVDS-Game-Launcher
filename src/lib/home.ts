import { readPref, writePref } from "./prefs";
import { app } from "./state.svelte";

/** The board shown at start instead of the library, if any. */
export function homeBoardId(): number | null {
  const v = Number(readPref("homeBoard"));
  return Number.isInteger(v) && v > 0 ? v : null;
}

export function setHomeBoard(id: number | null) {
  writePref("homeBoard", id === null ? null : String(id));
}

/** Opens the start board, if one is set and still exists. */
export function openHome() {
  const id = homeBoardId();
  if (id !== null && app.boards.some((b) => b.id === id)) app.screen = { kind: "board", id };
}
