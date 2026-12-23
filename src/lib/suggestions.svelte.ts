import { api } from "./api";
import { notPlayedFor } from "./format";
import { t } from "./i18n.svelte";
import { app } from "./state.svelte";
import type { Game, Suggestion, SuggestionReason } from "./types";

/** The suggestions of the day. They stay until tomorrow or a click on "new". */
class Suggestions {
  list = $state<Suggestion[]>([]);
  #seed: number | null = null;
  #extra = 0;

  async load() {
    const d = new Date();
    const seed = (d.getFullYear() * 400 + d.getMonth() * 31 + d.getDate()) * 1000 + this.#extra;
    if (seed === this.#seed) return;
    this.#seed = seed;
    try {
      this.list = await api.suggestions(seed);
    } catch (e) {
      this.#seed = null;
      app.error(e);
    }
  }

  renew() {
    this.#extra++;
    return this.load();
  }

  /** After a restored backup the games are others. */
  forget() {
    this.#seed = null;
  }
}

export const suggestions = new Suggestions();

export function reasonLabel(reason: SuggestionReason, game: Game): string {
  switch (reason.type) {
    case "planned":
      return t("Steht auf deiner Liste");
    case "neverPlayed":
      return t("Noch nie gespielt");
    case "new":
      return t("Neu in deiner Bibliothek");
    case "genre":
      return t("Du spielst gern {genre}", { genre: reason.genre });
    case "longAgo": {
      const text = game.lastPlayed ? notPlayedFor(game.lastPlayed) : "";
      return text.charAt(0).toUpperCase() + text.slice(1);
    }
  }
}
