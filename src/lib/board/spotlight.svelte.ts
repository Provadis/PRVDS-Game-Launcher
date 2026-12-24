// Which game each switcher shows, and the one whose picture is the background.
import { onDestroy } from "svelte";
import { prefersReducedMotion } from "svelte/motion";
import type { BoardEditor } from "./editor.svelte";
import type { Game } from "../types";

/** Passing over a game does nothing; only staying on it does. */
const FOLLOW_AFTER = 250;
/** Long enough to cross the gaps between games. */
const RETURN_AFTER = 600;

type Place = { key: string; game: Game };

export class Spotlight {
  readonly #editor: BoardEditor;
  /** The game each switcher shows, by tile. */
  showing = $state<Record<string, number>>({});
  /** The tiles under the pointer and with the keyboard focus. */
  pointed = $state<string | null>(null);
  focused = $state<string | null>(null);
  /** The game in the spotlight, and its place, as it may be shown twice. */
  spot = $state.raw<Place | null>(null);
  gameShown = $state(false);
  gameCovers = $state(false);
  spotTimer: ReturnType<typeof setTimeout> | undefined;
  follows = $derived.by(() => !!this.#editor.shown?.followGame && !this.#editor.editing && !prefersReducedMotion.current);

  constructor(editor: BoardEditor) {
    this.#editor = editor;
    $effect(() => {
      if (!this.follows) this.dropSpotlight();
    });
    onDestroy(() => clearTimeout(this.spotTimer));
  }

  shownGame = (key: string, games: Game[]) => games.find((g) => g.id === this.showing[key]) ?? games[0];

  show(key: string, game: Game) {
    this.showing[key] = game.id;
    if (this.pointed === key || this.focused === key) this.aim({ key, game });
  }

  aim(next: Place | null) {
    clearTimeout(this.spotTimer);
    if (next && !this.follows) return;
    this.spotTimer = setTimeout(() => (this.spot = next), next ? FOLLOW_AFTER : RETURN_AFTER);
  }

  dropSpotlight() {
    clearTimeout(this.spotTimer);
    this.spot = null;
  }

  /** For another board. */
  reset() {
    this.showing = {};
    this.dropSpotlight();
  }
}
