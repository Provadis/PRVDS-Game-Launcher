<script lang="ts">
  // Moves a switcher on a board from game to game: by itself after a while,
  // or with its arrows. Lies over the tile, which draws the game itself.
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { prefersReducedMotion } from "svelte/motion";
  import { attention } from "$lib/attention.svelte";
  import { t } from "$lib/i18n.svelte";
  import type { Game } from "$lib/types";
  import Icon from "./Icon.svelte";

  let {
    games,
    index,
    wide = false,
    held = false,
    onshow,
  }: {
    games: Game[];
    index: number;
    /** Shows the background pictures instead of the covers. */
    wide?: boolean;
    /** Stays where it is, so nobody starts the wrong game. */
    held?: boolean;
    onshow: (game: Game) => void;
  } = $props();

  const EVERY = 7000;
  /** Up to this much later, so several switchers do not change in step. */
  const SPREAD = 1500;

  let still = $derived(held || !attention.here || prefersReducedMotion.current);
  let count = $derived(games.length);

  const at = (i: number) => games[(i + count) % count];

  /** Loads the picture first, so there is something to fade in. */
  async function load(game: Game) {
    const path = (wide && game.heroPath) || game.coverPath;
    if (!path) return;
    const img = new Image();
    img.src = convertFileSrc(path);
    // Broken file: the tile shows what it has instead.
    await img.decode().catch(() => {});
  }

  $effect(() => {
    if (still || count < 2) return;
    const next = index + 1;
    let stale = false;
    const timer = setTimeout(async () => {
      await load(at(next));
      if (!stale) onshow(at(next));
    }, EVERY + Math.random() * SPREAD);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  });
</script>

<button class="step prev" onclick={() => onshow(at(index - 1))} aria-label={t("Vorheriges Spiel im Switcher")} title={t("Vorheriges Spiel")}><Icon name="chevronLeft" size={18} /></button>
<button class="step next" onclick={() => onshow(at(index + 1))} aria-label={t("Nächstes Spiel im Switcher")} title={t("Nächstes Spiel")}><Icon name="chevronRight" size={18} /></button>
<span class="marks" aria-hidden="true">
  {#each games as g, i (g.id)}<i class:on={i === index}></i>{/each}
</span>

<style>
  .step {
    position: absolute;
    top: 50%;
    width: 30px;
    height: 30px;
    margin-top: -15px;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: rgb(10 11 14 / 0.78);
    color: #fff;
    display: grid;
    place-items: center;
    opacity: 0;
    transition: opacity 0.18s;
  }
  .step:hover {
    background: rgb(10 11 14 / 0.95);
  }
  .prev {
    left: 6px;
  }
  .next {
    right: 6px;
  }
  :global(.game:hover) .step,
  .step:focus-visible {
    opacity: 1;
  }
  .marks {
    position: absolute;
    inset: auto 10px 6px;
    display: flex;
    gap: 3px;
    pointer-events: none;
  }
  .marks i {
    flex: 1;
    max-width: 28px;
    height: 3px;
    border-radius: 2px;
    background: rgb(255 255 255 / 0.45);
    box-shadow: 0 0 3px rgb(0 0 0 / 0.7);
    transition: background-color 0.4s;
  }
  .marks i.on {
    background: #fff;
  }
</style>
