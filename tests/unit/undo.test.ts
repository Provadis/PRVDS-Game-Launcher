import { beforeEach, afterEach, expect, test, vi } from "vitest";
import type { Board } from "#lib/types.ts";
import { UndoSteps } from "#lib/undo.svelte.ts";

const board = (name: string, x = 0): Board => ({
  id: 1,
  name,
  followGame: false,
  fields: [{ id: "f0", title: "", x, y: 0, cols: 1, rows: 1, slots: [] }],
});

let steps: UndoSteps;
beforeEach(() => {
  vi.useFakeTimers();
  steps = new UndoSteps();
  steps.reset(board("A"));
});
afterEach(() => void vi.useRealTimers());

test("each action is undone on its own, the last one first", () => {
  steps.record(board("A", 1));
  steps.record(board("A", 2));
  expect(steps.undo()).toEqual(board("A", 1));
  expect(steps.undo()).toEqual(board("A"));
  expect(steps.any).toBe(false);
  expect(steps.undo()).toBeNull();
});

test("nothing changed: nothing to undo", () => {
  steps.record(board("A"));
  expect(steps.any).toBe(false);
});

test("typing is one action until there is a pause", () => {
  for (const name of ["Ab", "Abe", "Aben"]) {
    vi.advanceTimersByTime(300);
    steps.record(board(name));
  }
  vi.advanceTimersByTime(2000);
  steps.record(board("Abend"));
  expect(steps.undo()?.name).toBe("Aben");
  expect(steps.undo()?.name).toBe("A");
});

test("typed and deleted again leaves nothing to undo", () => {
  steps.record(board("Ab"));
  steps.record(board("A"));
  expect(steps.any).toBe(false);
});

test("typing after another action does not swallow it", () => {
  steps.record(board("A", 1));
  steps.record(board("Ab", 1));
  expect(steps.undo()).toEqual(board("A", 1));
  expect(steps.undo()).toEqual(board("A"));
});

test("another board starts over", () => {
  steps.record(board("A", 1));
  steps.reset(board("B"));
  expect(steps.any).toBe(false);
  steps.reset(null);
  steps.record(board("C"));
  expect(steps.any).toBe(false);
});
