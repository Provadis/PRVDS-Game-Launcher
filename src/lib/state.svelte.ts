import { api } from "./api";
import { errorText } from "./errors";
import { logError } from "./log";
import { emptyQuery, type Board, type Collection, type Game, type GameQuery, type LaunchProgress, type Layout, type Orphan, type SavedView } from "./types";
import { readPref } from "./prefs";
import { gamesOf, withGames } from "./tiles";
import { t } from "./i18n.svelte";

export type Screen =
  | { kind: "library" }
  | { kind: "detail"; id: number }
  | { kind: "board"; id: number }
  | { kind: "import"; from?: "desktop" | "launchers" }
  | { kind: "storage" }
  | { kind: "settings" };

export type Source =
  | { kind: "all" }
  | { kind: "favorites" }
  | { kind: "recent" }
  | { kind: "collection"; id: number }
  | { kind: "view"; id: number };

export interface Toast {
  id: number;
  text: string;
  kind: "info" | "error";
  action?: { label: string; run: () => void };
}

let toastId = 0;

class AppState {
  games = $state<Game[]>([]);
  byId = $derived(new Map(this.games.map((g) => [g.id, g])));
  collections = $state<Collection[]>([]);
  views = $state<SavedView[]>([]);
  boards = $state<Board[]>([]);
  tags = $state<string[]>([]);
  running = $state<number[]>([]);
  screen = $state<Screen>({ kind: "library" });
  /** Where the back button of a game's page leads. */
  back = $state<Screen>({ kind: "library" });
  source = $state<Source>({ kind: "all" });
  query = $state<GameQuery>(emptyQuery());
  layout = $state<Layout>({ mode: "grid", coverSize: 200 });
  visibleIds = $state<number[]>([]);
  loaded = $state(false);
  toasts = $state<Toast[]>([]);
  /** Shortcuts without a game that wait for a decision. */
  orphans = $state<Orphan[]>([]);
  /** Quick launch search (Ctrl+K). */
  quickOpen = $state(false);
  /** Bookmarks are opening (`startsAt` null) or the game is about to start. */
  launching = $state<{ gameId: number; startsAt: number | null } | null>(null);

  /** How far an import from the desktop or the way back there is. */
  progress = $state<{ done: number; total: number } | null>(null);

  visible = $derived(this.visibleIds.map((id) => this.byId.get(id)).filter((g): g is Game => !!g));

  async load() {
    const [games, collections, views, tags, running, boards] = await Promise.all([
      api.listGames(),
      api.listCollections(),
      api.listViews(),
      api.listTags(),
      api.runningGames(),
      api.listBoards(),
    ]);
    this.boards = boards;
    this.games = games;
    this.collections = collections;
    this.views = views;
    this.tags = tags;
    this.running = running;
    this.loaded = true;
  }

  /** Takes over the stored layout of the library. */
  loadLayout() {
    try {
      const saved = JSON.parse(readPref("layout") ?? "null");
      if (saved?.mode) this.layout = saved;
    } catch {
      // Unreadable: keep the current one.
    }
  }

  async reloadMeta() {
    const [collections, tags] = await Promise.all([api.listCollections(), api.listTags()]);
    this.collections = collections;
    this.tags = tags;
  }

  /** Opens a game's page and remembers where it was opened from. */
  openGame(id: number) {
    if (this.screen.kind !== "detail") this.back = this.screen;
    this.screen = { kind: "detail", id };
  }

  /** Back from a game's page to where it was opened from. */
  goBack() {
    const b = this.back;
    const gone = b.kind === "board" && !this.boards.some((x) => x.id === b.id);
    this.screen = gone ? { kind: "library" } : b;
  }

  upsert(game: Game) {
    // A new list, or what depends on the whole list (the query) would not notice.
    if (this.byId.has(game.id)) this.upsertAll([game]);
    else this.games = [...this.games, game];
  }

  /** Games that came into the library. Those that were there before are back on
   * their boards and in their collections, too. */
  async welcome(games: Game[]) {
    const boards = await api.listBoards();
    for (const g of games) this.upsert(g);
    this.boards = boards;
    await this.reloadMeta();
  }

  upsertAll(games: Game[]) {
    const fresh = new Map(games.map((g) => [g.id, g]));
    this.games = this.games.map((g) => fresh.get(g.id) ?? g);
  }

  remove(id: number) {
    this.games = this.games.filter((g) => g.id !== id);
    // Boards keep a gap where the game was, a switcher its other games.
    for (const b of this.boards)
      for (const f of b.fields) f.slots = f.slots.flatMap((s) => withGames(s, gamesOf(s).filter((g) => g !== id)));
  }

  /** The query sent to the backend: user filters plus the selected source. */
  effectiveQuery(): GameQuery {
    const q: GameQuery = $state.snapshot(this.query);
    switch (this.source.kind) {
      case "favorites":
        q.favoritesOnly = true;
        break;
      case "recent":
        q.played = "played";
        break;
      case "collection":
        q.collection = this.source.id;
        break;
    }
    return q;
  }

  async refreshVisible() {
    try {
      this.visibleIds = await api.queryGames(this.effectiveQuery());
    } catch (e) {
      this.error(e);
    }
  }

  selectSource(source: Source) {
    this.source = source;
    this.screen = { kind: "library" };
    if (source.kind === "view") {
      const v = this.views.find((x) => x.id === source.id);
      if (v) {
        const def = $state.snapshot(v.definition);
        this.query = { ...emptyQuery(), ...def.query, collection: def.query.collection ?? null };
        this.layout = def.layout;
      }
      return;
    }
    const keepSearch = this.query.search;
    this.query = emptyQuery();
    this.query.search = keepSearch;
    if (source.kind === "recent") {
      this.query.sort = "lastPlayed";
      this.query.descending = true;
    }
  }

  toast(text: string, kind: Toast["kind"] = "info", action?: Toast["action"]) {
    const id = this.note(text, kind, action);
    setTimeout(() => this.dismiss(id), action ? 9000 : 4500);
  }

  /** A toast that stays until it is closed. */
  note(text: string, kind: Toast["kind"] = "info", action?: Toast["action"]) {
    const id = ++toastId;
    this.toasts.push({ id, text, kind, action });
    return id;
  }

  dismiss(id: number) {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  error(e: unknown) {
    logError(e);
    this.toast(errorText(e), "error");
  }

  /** Starts a game. Without `withBookmarks` the game's own default applies. */
  async launch(id: number, withBookmarks: boolean | null = null) {
    // A second click during the countdown must not start anything else.
    if (this.launching) return;
    try {
      const game = await api.launchGame(id, withBookmarks);
      if (!game) {
        this.toast(t("Start abgebrochen"));
        return;
      }
      this.upsert(game);
      this.toast(t("{name} wird gestartet", { name: game.name }));
    } catch (e) {
      this.error(e);
    }
  }

  async cancelLaunch() {
    try {
      await api.cancelLaunch();
    } catch (e) {
      this.error(e);
    }
  }

  setLaunchProgress(p: LaunchProgress | null) {
    this.launching = p && {
      gameId: p.gameId,
      startsAt: p.startsInMs === null ? null : Date.now() + p.startsInMs,
    };
  }
}

export const app = new AppState();
