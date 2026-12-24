// The colours of the covers, which tint the fields of a board ("aura").
import { untrack } from "svelte";
import { auraOf, boardAuraOn, fieldWash, vivid } from "../aura";
import { span } from "../tiles";
import type { Board, BoardField, Game } from "../types";
import { placed } from "./fields";

// Cover colours that tint the fields ("aura"), keyed by game and cover.
const auraOn = boardAuraOn();
const auraKey = (g: Game) => `${g.id}:${g.coverPath ?? ""}`;

export class BoardColours {
  auras = $state<Record<string, [number, number, number]>>({});

  constructor(shown: () => Board | null) {
    $effect(() => {
      const board = shown();
      if (!board) return;
      for (const f of board.fields) {
        if (!auraOn && f.style !== "border") continue;
        for (const g of placed(f).flatMap((p) => p.games)) {
          const k = auraKey(g);
          if (untrack(() => this.auras[k])) continue;
          auraOf(g).then((rgb) => (this.auras[k] = rgb));
        }
      }
    });
  }

  auraFor(g: Game) {
    return auraOn ? this.auras[auraKey(g)] : undefined;
  }

  /** The colours of the covers in view, by column. */
  coloursOf(f: BoardField) {
    // Only what is in view at first counts, so a long collection does not
    // turn into a grey average.
    return placed(f).flatMap(({ games, ...at }) => {
      // A switcher counts with its first game, so the field keeps its colours.
      const rgb = at.col < f.cols ? this.auras[auraKey(games[0])] : undefined;
      return rgb ? [{ col: at.col + (span(at).cols - 1) / 2, rgb }] : [];
    });
  }

  washOf = (f: BoardField) => (auraOn && f.style !== "bare" ? fieldWash(f.cols, this.coloursOf(f)) : null);

  borderOf(f: BoardField) {
    if (f.style !== "border") return null;
    if (f.borderColor) return `linear-gradient(${f.borderColor}, ${f.borderColor})`;
    return fieldWash(f.cols, this.coloursOf(f).map((c) => ({ ...c, rgb: vivid(c.rgb) })), 1);
  }
}
