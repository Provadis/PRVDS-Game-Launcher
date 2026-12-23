import { SvelteSet } from "svelte/reactivity";
import { api } from "./api";
import { t } from "./i18n.svelte";
import { app } from "./state.svelte";
import type { BulkAction, Game } from "./types";

/** Games marked in the library, to edit them together. */
class Selection {
  ids = new SvelteSet<number>();
  /** Turned on with the button: clicks mark although nothing is marked yet. */
  mode = $state(false);
  busy = $state(false);
  /** Where a range starts. */
  #anchor: number | null = null;

  active = $derived(this.mode || this.ids.size > 0);
  games = $derived(app.visible.filter((g) => this.ids.has(g.id)));

  toggle(id: number) {
    if (!this.ids.delete(id)) this.ids.add(id);
    this.#anchor = id;
  }

  /** Marks everything from the last clicked game to this one. */
  range(id: number) {
    const order = app.visibleIds;
    const to = order.indexOf(id);
    const from = this.#anchor === null ? to : order.indexOf(this.#anchor);
    if (from < 0 || to < 0) return this.toggle(id);
    for (const x of order.slice(Math.min(from, to), Math.max(from, to) + 1)) this.ids.add(x);
  }

  all() {
    for (const g of app.visible) this.ids.add(g.id);
  }

  clear() {
    this.ids.clear();
    this.mode = false;
    this.#anchor = null;
  }

  /** Games that are no longer shown must not stay marked unseen. */
  keepVisible() {
    const visible = new Set(app.visibleIds);
    for (const id of [...this.ids]) if (!visible.has(id)) this.ids.delete(id);
    if (this.#anchor !== null && !visible.has(this.#anchor)) this.#anchor = null;
  }

  /** A click on a game: marks it, or opens it when nothing is being marked. */
  click(e: MouseEvent, id: number) {
    if (e.shiftKey) this.range(id);
    else if (e.ctrlKey || e.metaKey || this.active) this.toggle(id);
    else app.openGame(id);
  }

  /** The games a drag starting on `game` moves: all marked ones if it is one of them. */
  dragged(game: Game): Game[] {
    return this.ids.has(game.id) ? this.games : [game];
  }

  /** Edits games together and offers to take it back. */
  async edit(games: Game[], action: BulkAction, done: (n: number) => string) {
    if (!games.length || this.busy) return;
    this.busy = true;
    try {
      const r = await api.bulkEdit([{ ids: games.map((g) => g.id), action }]);
      app.upsertAll(r.games);
      await app.reloadMeta();
      const n = new Set(r.undo.flatMap((s) => s.ids)).size;
      if (!n) app.toast(t("Das war schon bei allen so"));
      else
        app.toast(done(n), "info", {
          label: t("Rückgängig"),
          run: async () => {
            try {
              app.upsertAll((await api.bulkEdit(r.undo)).games);
              await app.reloadMeta();
            } catch (e) {
              app.error(e);
            }
          },
        });
    } catch (e) {
      app.error(e);
    } finally {
      this.busy = false;
    }
  }
}

export const selection = new Selection();

export const GAME_MIME = "application/x-game-id";
/** All games of a drag, as a JSON list of ids. */
export const GAMES_MIME = "application/x-game-ids";

export function dragGames(e: DragEvent, game: Game) {
  const games = selection.dragged(game);
  e.dataTransfer?.setData(GAME_MIME, String(game.id));
  e.dataTransfer?.setData(GAMES_MIME, JSON.stringify(games.map((g) => g.id)));
  e.dataTransfer?.setData("text/plain", games.map((g) => g.name).join(", "));
  if (games.length > 1 && e.dataTransfer) {
    const hint = document.createElement("div");
    hint.className = "drag-hint";
    hint.textContent = t("{n} Spiele", { n: games.length });
    document.body.append(hint);
    e.dataTransfer.setDragImage(hint, -12, -8);
    setTimeout(() => hint.remove());
  }
}
