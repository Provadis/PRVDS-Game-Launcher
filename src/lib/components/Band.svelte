<script lang="ts">
  // The games of a switcher as a band of covers that runs past without end.
  // Each lane holds the games several times over, so it can start again
  // unseen. Only a transform changes.
  import type { Snippet } from "svelte";
  import { prefersReducedMotion } from "svelte/motion";
  import { attention } from "#lib/attention.svelte.ts";
  import { t } from "#lib/i18n.svelte.ts";
  import type { Game } from "#lib/types.ts";
  import Icon from "./Icon.svelte";

  let {
    games,
    vertical = false,
    lanes = 1,
    shown,
    gap,
    held = false,
    fixed = false,
    pane,
  }: {
    games: Game[];
    vertical?: boolean;
    /** Every second one runs the other way. */
    lanes?: number;
    /** Covers in view at a time, and the gap between them in px. */
    shown: number;
    gap: number;
    /** Stays where it is, so nobody starts the wrong game. */
    held?: boolean;
    /** Never runs and has no arrows. */
    fixed?: boolean;
    /** One cover; `twin` if the game is already there for the keyboard. */
    pane: Snippet<[game: Game, id: string, twin: boolean]>;
  } = $props();

  /** Pixels per second. */
  const SPEED = 30;

  let width = $state(0);
  let height = $state(0);
  /** Length of one cover with its gap. */
  let unit = $derived(((vertical ? height : width) + gap) / shown);
  let round = $derived(games.length * unit);
  let copies = $derived(Math.ceil(shown / games.length) + 1);
  let still = $derived(held || fixed || !attention.here || prefersReducedMotion.current);

  let tracks = $state<HTMLElement[]>([]);
  let runs: Animation[] = [];
  let frame = 0;

  $effect(() => {
    const [length, axis] = [round, vertical ? "Y" : "X"];
    runs = tracks.slice(0, lanes).map((el, lane) => {
      const run = el.animate([{ transform: "none" }, { transform: `translate${axis}(${-length}px)` }], {
        duration: (length / SPEED) * 1000,
        iterations: Infinity,
        direction: lane % 2 ? "reverse" : "normal",
      });
      // So the same game is not above itself.
      if (lane) run.currentTime = ((length / SPEED) * 1000 * lane) / lanes;
      run.pause();
      return run;
    });
    return () => {
      cancelAnimationFrame(frame);
      for (const run of runs) run.cancel();
    };
  });

  $effect(() => {
    // Also after the lanes were made anew.
    void [round, vertical, lanes];
    for (const run of runs) if (still) run.pause();
    else run.play();
  });

  /** Moves the covers on by some pixels, or back. */
  function shift(px: number) {
    cancelAnimationFrame(frame);
    const total = (round / SPEED) * 1000;
    const from = runs.map((run) => Number(run.currentTime ?? 0));
    const begin = performance.now();
    const time = prefersReducedMotion.current ? 0 : 350;
    const step = (now: number) => {
      const part = time ? Math.min(1, Math.max(0, now - begin) / time) : 1;
      const eased = 1 - (1 - part) ** 3;
      runs.forEach((run, lane) => {
        const to = from[lane] + ((lane % 2 ? -px : px) * eased * 1000) / SPEED;
        run.currentTime = ((to % total) + total) % total;
      });
      if (part < 1) frame = requestAnimationFrame(step);
    };
    step(begin);
  }

  /** Brings a cover that got the keyboard focus into view. */
  function reveal(e: FocusEvent, index: number) {
    if (!(e.target as Element).matches(":focus-visible") || !runs[0]) return;
    const now = (Number(runs[0].currentTime ?? 0) * SPEED) / 1000;
    const at = index * unit - (now % round);
    if (at < 0 || at + unit > shown * unit + 1) shift(at);
  }
</script>

<div class="band" class:vertical bind:clientWidth={width} bind:clientHeight={height} style="--gap: {gap}px; --length: {unit - gap}px">
  {#each { length: lanes }, lane (lane)}
    <div class="lane">
      <div class="track" bind:this={tracks[lane]}>
        {#each { length: copies * games.length }, i (i)}
          {@const twin = lane > 0 || i >= games.length}
          <div class="item" aria-hidden={twin || undefined} onfocusin={(e) => reveal(e, i)}>
            {@render pane(games[i % games.length], `${lane}:${i}`, twin)}
          </div>
        {/each}
      </div>
    </div>
  {/each}
</div>
{#if !fixed}
  <button class="step prev" class:vertical onclick={() => shift(-unit)} aria-label={t("Band zurückschieben")} title={t("Zurück")}><Icon name={vertical ? "arrowUp" : "chevronLeft"} size={18} /></button>
  <button class="step next" class:vertical onclick={() => shift(unit)} aria-label={t("Band weiterschieben")} title={t("Weiter")}><Icon name={vertical ? "arrowDown" : "chevronRight"} size={18} /></button>
{/if}

<style>
  .band {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    border-radius: var(--radius);
    /* "clip", as the focus could scroll it otherwise. */
    overflow: clip;
    mask-image: linear-gradient(90deg, transparent, #000 22px calc(100% - 22px), transparent);
  }
  .band.vertical {
    flex-direction: row;
    mask-image: linear-gradient(transparent, #000 22px calc(100% - 22px), transparent);
  }
  .lane {
    flex: 1;
    min-width: 0;
    min-height: 0;
  }
  .track {
    display: flex;
    width: max-content;
    height: 100%;
    gap: var(--gap);
    will-change: transform;
  }
  .vertical .track {
    flex-direction: column;
    width: 100%;
    height: max-content;
  }
  .item {
    width: var(--length);
    height: 100%;
    flex-shrink: 0;
  }
  .vertical .item {
    width: 100%;
    height: var(--length);
  }
  .step {
    position: absolute;
    top: calc(50% - 15px);
    width: 30px;
    height: 30px;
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
  .step.vertical {
    left: calc(50% - 15px);
    right: auto;
  }
  .prev.vertical {
    top: 6px;
  }
  .next.vertical {
    top: auto;
    bottom: 6px;
  }
  :global(.game:hover) .step,
  .step:focus-visible {
    opacity: 1;
  }
</style>
