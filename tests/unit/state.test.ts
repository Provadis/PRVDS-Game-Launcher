import { beforeEach, describe, expect, test, vi } from "vitest";
import { i18n } from "#lib/i18n.svelte.ts";
import { app } from "#lib/state.svelte.ts";
import { emptyQuery, type Board } from "#lib/types.ts";
import { game } from "../ui/game";

const backend = vi.hoisted(() => ({ answers: {} as Record<string, unknown>, errors: {} as Record<string, unknown>, calls: [] as [string, any][] }));
vi.mock("@tauri-apps/api/core", () => ({
  convertFileSrc: (path: string) => path,
  invoke: async (cmd: string, args: unknown) => {
    backend.calls.push([cmd, args]);
    const answer = backend.answers[cmd] ?? null;
    if (cmd in backend.errors) throw backend.errors[cmd];
    return answer;
  },
}));

const board = (...slots: Board["fields"][0]["slots"]): Board => ({
  id: 1,
  name: "Abend",
  followGame: false,
  fields: [{ id: "f0", title: "", x: 0, y: 0, cols: 4, rows: 1, slots }],
});

beforeEach(() => {
  backend.answers = {};
  backend.errors = {};
  i18n.lang = "de";
  backend.calls = [];
  app.games = [game(1, "Abzu"), game(2, "Bastion"), game(3, "Celeste")];
  app.boards = [];
  app.views = [];
  app.toasts = [];
  app.query = emptyQuery();
  app.source = { kind: "all" };
  app.screen = { kind: "library" };
  app.launching = null;
});

describe("games", () => {
  test("a changed game replaces the old one in a new list", () => {
    const before = app.games;
    app.upsert(game(2, "Bastion", { favorite: true }));
    expect(app.games).not.toBe(before);
    expect(app.games.map((g) => g.id)).toEqual([1, 2, 3]);
    expect(app.byId.get(2)?.favorite).toBe(true);
  });
  test("a new game is added", () => {
    app.upsert(game(4, "Dredge"));
    expect(app.games).toHaveLength(4);
  });
  test("a removed game leaves the boards as well", () => {
    app.boards = [board({ col: 0, row: 0, gameId: 1 }, { col: 1, row: 0, gameId: 2, others: [1, 3] })];
    app.remove(1);
    expect(app.byId.has(1)).toBe(false);
    expect(app.boards[0].fields[0].slots).toEqual([{ col: 1, row: 0, gameId: 2, others: [3] }]);
  });
});

describe("what the library shows", () => {
  test("the source is part of the query, but not of the filters", () => {
    app.selectSource({ kind: "collection", id: 7 });
    expect(app.effectiveQuery().collection).toBe(7);
    expect(app.query.collection).toBeNull();
    app.selectSource({ kind: "favorites" });
    expect(app.effectiveQuery()).toMatchObject({ favoritesOnly: true, collection: null });
  });
  test("another source clears the filters, but keeps the search", () => {
    app.query = { ...emptyQuery(), search: "ab", tags: ["Koop"] };
    app.selectSource({ kind: "recent" });
    expect(app.query).toMatchObject({ search: "ab", tags: [], sort: "lastPlayed", descending: true });
    expect(app.effectiveQuery().played).toBe("played");
  });
  test("a saved view brings its filters and layout; older ones lack some", () => {
    const old = { search: "x", collection: undefined } as never;
    app.views = [{ id: 1, name: "Alt", definition: { query: old, layout: { mode: "list", coverSize: 150 } } }];
    app.selectSource({ kind: "view", id: 1 });
    expect(app.query).toEqual({ ...emptyQuery(), search: "x" });
    expect(app.layout.mode).toBe("list");
  });
  test("the visible games follow the answer of the backend", async () => {
    backend.answers.query_games = [3, 1, 99];
    await app.refreshVisible();
    expect(app.visible.map((g) => g.name)).toEqual(["Celeste", "Abzu"]);
  });
});

describe("the way back from a game", () => {
  test("leads to where it was opened from", () => {
    app.boards = [board()];
    app.screen = { kind: "board", id: 1 };
    app.openGame(1);
    app.openGame(2);
    app.goBack();
    expect(app.screen).toEqual({ kind: "board", id: 1 });
  });
  test("leads to the library if the board is gone", () => {
    app.screen = { kind: "board", id: 1 };
    app.openGame(1);
    app.goBack();
    expect(app.screen).toEqual({ kind: "library" });
  });
});

describe("launching", () => {
  test("a second click while one is starting does nothing", async () => {
    app.setLaunchProgress({ gameId: 1, startsInMs: 3000 });
    await app.launch(2);
    expect(backend.calls).toEqual([]);
  });
  test("a started game is updated", async () => {
    backend.answers.launch_game = game(1, "Abzu", { playCount: 1 });
    await app.launch(1);
    expect(app.byId.get(1)?.playCount).toBe(1);
    expect(app.toasts).toHaveLength(1);
  });
  test("an error is shown in the user's language and logged in full", async () => {
    i18n.lang = "en";
    backend.errors.launch_game = { text: "Kein Zugriff auf {path}", params: { path: "C:\\ori.exe" }, detail: "os error 5" };
    await app.launch(1);
    expect(app.toasts).toMatchObject([{ kind: "error", text: "No access to C:\\ori.exe" }]);
    const message = "Kein Zugriff auf C:\\ori.exe (os error 5)";
    expect(backend.calls.at(-1)).toEqual(["log_ui", { level: "error", message }]);
  });
});
