<!-- A slot of a field: a game, a switcher with several of them, or nothing. -->
<script lang="ts">
  import { untrack } from "svelte";
  import { prefersReducedMotion } from "svelte/motion";
  import { fade } from "svelte/transition";
  import { rgba } from "#lib/aura.ts";
  import { t } from "#lib/i18n.svelte.ts";
  import { app } from "#lib/state.svelte.ts";
  import { span } from "#lib/tiles.ts";
  import type { BoardField, Game } from "#lib/types.ts";
  import { GAP, auto, type Tile } from "#lib/board/fields.ts";
  import type { BoardScreen } from "#lib/board/screen.svelte.ts";
  import Band from "../Band.svelte";
  import Cover from "../Cover.svelte";
  import Switcher from "../Switcher.svelte";
  import Tilt from "../Tilt.svelte";
  import TileArt from "./TileArt.svelte";
  import TileTools from "./TileTools.svelte";

  let { board, field: f, tile }: { board: BoardScreen; field: BoardField; tile: Tile } = $props();

  // Made once with the board, so they never change.
  const { editor, drag, spotlight, colours } = untrack(() => board);
  let editing = $derived(editor.editing);

  let { col, row, size, games, flow } = $derived(tile);
  let sp = $derived(span(tile));
  let key = $derived(`${f.id}:${col}:${row}`);
  /** The game it shows; a switcher has more. */
  let g = $derived<Game | undefined>(editing ? games[0] : spotlight.shownGame(key, games));
  let aura = $derived(g && colours.auraFor(g));
  let large = $derived(size !== "normal");
  let several = $derived(games.length > 1);
  let band = $derived(several && (flow === "horizontal" || flow === "vertical"));
  let marked = $derived(editing && editor.isPicked(f, `${col}:${row}`));
  let soft = $derived(several && !editing && !prefersReducedMotion.current);
  let held = $derived(spotlight.pointed === key || spotlight.focused === key);

  /** The slot of the field under the pointer: a tile may cover several. */
  function slotUnder(e: DragEvent & { currentTarget: HTMLElement }): [number, number] {
    const r = e.currentTarget.getBoundingClientRect();
    return [
      col + Math.floor(((e.clientX - r.left) / r.width) * sp.cols),
      row + Math.floor(((e.clientY - r.top) / r.height) * sp.rows),
    ];
  }

  const byKeyboard = (e: FocusEvent) => (e.target as Element).matches(":focus-visible");
</script>

{#snippet art(g: Game)}
  {#key g.id}
    <!-- The old game stays below until the new one covers it. -->
    <span class="layer" class:dim={!g.installed} in:fade={{ duration: soft ? 600 : 0 }} out:fade={{ delay: soft ? 300 : 0, duration: soft ? 400 : 0 }}>
      <TileArt game={g} {size} caption={!editing} />
    </span>
  {/key}
{/snippet}

{#snippet start(game: Game, twin = false)}
  <button class="play" tabindex={twin ? -1 : 0} onclick={() => app.launch(game.id)} aria-label={t("{name} spielen", { name: game.name })} title={t("Spielen")}>
    <svg aria-hidden="true" width="17" height="17" viewBox="0 0 24 24" fill="currentColor"><path d="M7 4v16l13-8z" /></svg>
  </button>
{/snippet}

{#snippet pane(game: Game, at: string, twin: boolean)}
  <div
    class="pane"
    role="presentation"
    onpointerenter={() => spotlight.aim({ key: `${key}#${at}`, game })}
    onpointerleave={() => spotlight.aim(null)}
    onfocusin={(e) => byKeyboard(e) && spotlight.aim({ key: `${key}#${at}`, game })}>
    {#if editing}
      <Cover {game} showBadge={false} radius={10} fill />
    {:else}
      <button class="open" tabindex={twin ? -1 : 0} onclick={() => app.openGame(game.id)} aria-label={t("{name} öffnen", { name: game.name })}>
        <span class="layer" class:dim={!game.installed}><TileArt {game} /></span>
      </button>
      {@render start(game, twin)}
    {/if}
  </div>
{/snippet}

{#snippet running()}
  <Band
    {games}
    {pane}
    vertical={flow === "vertical"}
    lanes={flow === "vertical" ? sp.cols : sp.rows}
    shown={flow === "vertical" ? sp.rows : sp.cols}
    gap={GAP}
    {held}
    fixed={editing} />
{/snippet}

<div
  class="slot"
  class:filled={!!g}
  style="grid-area: {row + 1} / {col + 1} / span {sp.rows} / span {sp.cols}"
  role="listitem"
  ondragover={(e) => drag.onSlotOver(e, f, ...slotUnder(e))}
  ondragleave={(e) => !e.currentTarget.contains(e.relatedTarget as Node | null) && (drag.landing = null)}
  ondrop={(e) => drag.onSlotDrop(e, f, ...slotUnder(e))}>
  {#if g}
    <div
      class="game"
      class:several
      class:marked
      class:band
      class:glow={!!aura && !band}
      class:back={spotlight.gameShown && spotlight.spot && spotlight.spot.key.split("#")[0] !== key}
      style="--radius: {large ? 14 : 10}px{aura ? `; --aura: ${rgba(aura, 1)}` : ''}"
      draggable={editing && !auto(f)}
      ondragstart={(e) => drag.dragGame(e, g.id, { field: f.id, col, row, size })}
      ondragend={() => drag.dragEnd()}
      onpointerenter={() => {
        spotlight.pointed = key;
        // In a band, each cover does this itself.
        if (!band) spotlight.aim({ key, game: g });
      }}
      onpointerleave={() => {
        spotlight.pointed = null;
        spotlight.aim(null);
      }}
      onfocusin={(e) => {
        if (!byKeyboard(e)) return;
        spotlight.focused = key;
        if (!band) spotlight.aim({ key, game: g });
      }}
      onfocusout={() => {
        spotlight.focused = null;
        spotlight.aim(null);
      }}
      role="presentation">
      {#if editing}
        {#if band}{@render running()}{:else}{@render art(g)}{/if}
        {#if !auto(f)}<TileTools {editor} {drag} field={f} {tile} {marked} {band} />{/if}
      {:else if band}
        {@render running()}
        <span class="veil"></span>
      {:else}
        <Tilt degrees={large ? 3.3 : 10} zoom={large ? 1.02 : 1.07} radius={large ? 14 : 10}>
          <button class="open" onclick={() => app.openGame(g.id)} aria-label={t("{name} öffnen", { name: g.name })}>
            {@render art(g)}
            <span class="veil"></span>
          </button>
          {#snippet overlay()}
            {#if several}
              <Switcher {games} index={games.indexOf(g)} wide={size === "banner"} {held} onshow={(game) => spotlight.show(key, game)} />
            {/if}
            {@render start(g)}
          {/snippet}
        </Tilt>
      {/if}
    </div>
  {:else if editing && !auto(f)}
    <span class="plus" aria-hidden="true">+</span>
  {/if}
</div>

<style>
  .game.glow::before {
    content: "";
    position: absolute;
    inset: 2px -8px -10px;
    border-radius: 18px;
    background: var(--aura);
    filter: blur(24px);
    opacity: 0.4;
    z-index: -1;
    pointer-events: none;
    transition:
      opacity 0.2s,
      background-color 0.6s;
  }
  .game.glow:hover::before {
    opacity: 0.65;
  }
  .slot {
    position: relative;
    border-radius: 10px;
  }
  :global(.editing) .slot:not(.filled) {
    border: 2px dashed var(--border-strong);
    display: grid;
    place-items: center;
  }
  /* The caption names the game then. */
  .game:not(.band):hover .open :global(.title),
  .pane:hover .open :global(.title),
  .open:focus-visible :global(.title) {
    opacity: 0;
  }
  .plus {
    color: var(--text-muted);
    font-size: 26px;
  }
  .game {
    position: relative;
    height: 100%;
  }
  /* Steps back while another game has the spotlight. Inside the leaning
     cover, or its enlarged edge would stick out as a rim. */
  .veil {
    position: absolute;
    inset: 0;
    border-radius: var(--radius);
    background: rgb(6 7 10 / 0.34);
    opacity: 0;
    transition: opacity 0.45s;
    pointer-events: none;
  }
  .game.back .veil {
    opacity: 1;
  }
  /* The game pointed at comes forward at once, not only with its background. */
  .game:hover .veil,
  .game:has(:focus-visible) .veil {
    opacity: 0;
    transition-duration: 0.2s;
  }
  .pane {
    position: relative;
    height: 100%;
  }
  .layer {
    position: absolute;
    inset: 0;
  }
  .layer.dim :global(.cover) {
    opacity: 0.45;
    filter: grayscale(0.8);
  }
  :global(.editing) .game {
    cursor: grab;
  }
  .open {
    padding: 0;
    border: 0;
    background: none;
    position: relative;
    display: block;
    width: 100%;
    height: 100%;
    border-radius: 10px;
  }
  /* The leaning cover lies over its neighbours. */
  .slot:hover,
  .slot:has(:focus-visible) {
    z-index: 1;
  }
  .play {
    position: absolute;
    right: 8px;
    top: 8px;
    width: 42px;
    height: 42px;
    box-shadow: 0 4px 14px rgb(0 0 0 / 0.45);
    border-radius: 999px;
    border: 0;
    background: var(--accent);
    color: var(--on-accent);
    display: grid;
    place-items: center;
    opacity: 0;
    transition: opacity 0.18s;
  }
  .game:not(.band):hover .play,
  .pane:hover .play,
  .play:focus-visible {
    opacity: 1;
  }
</style>
