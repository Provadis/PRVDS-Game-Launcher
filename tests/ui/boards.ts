import type { Page } from "@playwright/test";
import type { Board, BoardField, BoardSlot } from "../../src/lib/types";
import { game, type Start } from "./app";

export const field = (id: string, title: string, more: Partial<BoardField> = {}): BoardField => ({
  id,
  title,
  x: 0,
  y: 0,
  cols: 2,
  rows: 1,
  slots: [],
  ...more,
});

export const slots = (...ids: number[]): BoardSlot[] => ids.map((gameId, col) => ({ col, row: 0, gameId }));

const NAMES = ["Abzu", "Bastion", "Celeste", "Dredge", "Elden Ring"];

/** A board with two fields next to each other, five games in the library. */
export const withFields = (...fields: BoardField[]): Start => ({
  games: NAMES.map((name, i) => game(i + 1, name, { playtimeSecs: i * 3600, collections: i < 3 ? [1] : [] })),
  answers: {
    list_boards: [{ id: 1, name: "Abend", fields, followGame: false } satisfies Board],
    list_collections: [{ id: 1, name: "Koop", count: 3 }],
    save_board: "({ board }) => structuredClone(board)",
  },
});

export const open = async (page: Page, edit = true) => {
  await page.getByRole("button", { name: "Abend", exact: true }).click();
  if (edit) await page.getByRole("button", { name: "Bearbeiten" }).click();
};
