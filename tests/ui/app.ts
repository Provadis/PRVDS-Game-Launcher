// Runs the interface in a browser against a small stand-in for the backend.
import { expect, test as base, type Page } from "@playwright/test";
import type { Game } from "../../src/lib/types";

export function game(id: number, name: string, more: Partial<Game> = {}): Game {
  return {
    id,
    name,
    platform: "other",
    storePlatform: null,
    platformId: null,
    shortcutPath: `C:\\Data\\Shortcuts\\${name}.lnk`,
    originalPath: `C:\\Users\\Ali\\Desktop\\${name}.lnk`,
    journalId: `j${id}`,
    launchTarget: null,
    launchArgs: null,
    source: "desktop",
    installed: true,
    installDir: null,
    processExe: null,
    coverPath: null,
    heroPath: null,
    addedAt: 1_700_000_000 + id,
    lastPlayed: null,
    playCount: 0,
    playtimeSecs: 0,
    favorite: false,
    hidden: false,
    genre: null,
    releaseYear: null,
    developer: null,
    summary: null,
    tags: [],
    collections: [],
    bookmarks: [],
    launchWithBookmarks: false,
    status: "none",
    notes: "",
    sizeBytes: null,
    ...more,
  };
}

/** What a command answers: a value, or a function given as text, which runs in
 * the page as `(args, state) => …`. */
type Answers = Record<string, unknown>;

export interface Start {
  games?: Game[];
  lang?: "de" | "en";
  answers?: Answers;
  /** Commands that fail, with their error. */
  errors?: Record<string, unknown>;
}

/** Runs in the page, before the app. */
function backend({ games = [], lang = "de", answers = {}, errors = {} }: Start) {
  const state = { games, orphans: [] as unknown[], prefs: { lang } as Record<string, string> };
  const find = (id: number) => state.games.find((g) => g.id === id)!;
  const change = (id: number, patch: object) => {
    const next = { ...find(id), ...patch };
    state.games = state.games.map((g) => (g.id === id ? next : g));
    return next;
  };
  const commands: Record<string, (a: any) => unknown> = {
    startup_problem: () => null,
    get_settings: () => ({
      version: "1.0.0",
      keys: { steamgriddb: false, igdbClientId: false, igdbClientSecret: false },
      dataDir: "C:\\Data",
      shortcutsDir: "C:\\Data\\Shortcuts",
      desktopDirs: [],
    }),
    journal_notice: () => null,
    orphaned_shortcuts: () => state.orphans,
    get_prefs: () => state.prefs,
    list_games: () => state.games,
    query_games: ({ query }) =>
      state.games
        .filter((g) => g.hidden === !!query.showHidden && (!query.favoritesOnly || g.favorite))
        .sort((a, b) => (query.sort === "playtime" ? b.playtimeSecs - a.playtimeSecs : a.name.localeCompare(b.name)))
        .map((g) => g.id),
    update_game: ({ id, patch }) => change(id, patch),
    remove_game: ({ id }) => void (state.games = state.games.filter((g) => g.id !== id)),
    can_put_back: () => true,
    get_autostart: () => false,
    is_log_verbose: () => false,
    art_history: () => ({ current: null, previous: [] }),
    sync_launchers: () => ({ newGames: 0, uninstalled: [], reinstalled: [] }),
    check_update: () => ({ enabled: false, update: null }),
    storage_report: () => ({ drives: [], pending: 0 }),
  };
  const w = window as any;
  w.calls = [];
  w.backend = state;
  let callbacks = 0;
  w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  w.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main" } },
    convertFileSrc: (path: string) => path,
    transformCallback(run: (payload: unknown) => void) {
      w[`_${++callbacks}`] = run;
      return callbacks;
    },
    async invoke(cmd: string, args: any) {
      if (cmd === "plugin:event|listen") {
        (w.listeners ??= {})[args.event] = w[`_${args.handler}`];
        return 0;
      }
      w.calls.push([cmd, args]);
      if (cmd in errors) throw errors[cmd];
      if (cmd in answers) {
        const a = answers[cmd];
        return typeof a === "string" && a.startsWith("(") ? eval(a)(args, state) : a;
      }
      const known = commands[cmd];
      if (known) return structuredClone(known(args));
      // Lists are empty, everything else is done without an answer.
      return cmd.startsWith("list_") || ["running_games", "suggestions", "sessions", "scan_desktop"].includes(cmd) ? [] : null;
    },
  };
}

export const test = base.extend<{ start: (s?: Start) => Promise<void> }>({
  start: async ({ page }, use) => {
    const crashes: string[] = [];
    page.on("pageerror", (e) => crashes.push(String(e)));
    await use(async (s = {}) => {
      await page.addInitScript(backend, s);
      await page.goto("/");
    });
    expect(crashes).toEqual([]);
  },
});

/** The arguments of every call of a command so far. */
export const calls = (page: Page, cmd: string): Promise<any[]> =>
  page.evaluate((c) => (window as any).calls.filter((x: any) => x[0] === c).map((x: any) => x[1]), cmd);

/** Sends an event of the backend to the app. */
export const emit = (page: Page, event: string, payload: unknown) =>
  page.evaluate(([e, p]) => (window as any).listeners[e as string]({ event: e, id: 0, payload: p }), [event, payload]);

export { expect };
