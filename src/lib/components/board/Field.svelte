<!-- A field of a board: its title, its tiles and, while editing, its handles. -->
<script lang="ts">
  import { untrack } from "svelte";
  import { t } from "#lib/i18n.svelte.ts";
  import { app } from "#lib/state.svelte.ts";
  import { gamesOf, span } from "#lib/tiles.ts";
  import type { BoardField } from "#lib/types.ts";
  import { auto, autoLabel, cells, gameCount, gridCols, left, top } from "#lib/board/fields.ts";
  import type { BoardScreen } from "#lib/board/screen.svelte.ts";
  import FieldStylePicker from "../FieldStylePicker.svelte";
  import Icon from "../Icon.svelte";
  import SwitcherGames from "../SwitcherGames.svelte";
  import Tile from "./Tile.svelte";

  let { board, field: f }: { board: BoardScreen; field: BoardField } = $props();

  // Made once with the board, so they never change.
  const { editor, layout, drag, colours } = untrack(() => board);
  let editing = $derived(editor.editing);

  /** Turns vertical wheel turns into sideways scrolling over a field that
   * scrolls, until its end is reached; then the page scrolls on. */
  function sideScroll(el: HTMLElement) {
    const onWheel = (e: WheelEvent) => {
      if (el.scrollWidth <= el.clientWidth || Math.abs(e.deltaY) <= Math.abs(e.deltaX)) return;
      const max = el.scrollWidth - el.clientWidth;
      if ((e.deltaY < 0 && el.scrollLeft <= 0) || (e.deltaY > 0 && el.scrollLeft >= max - 1)) return;
      e.preventDefault();
      el.scrollLeft += e.deltaY;
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return { destroy: () => el.removeEventListener("wheel", onWheel) };
  }
</script>

<section
  class="field {f.style ?? "standard"}"
  class:styling={editor.styling === f.id || editor.listing?.field === f.id}
  class:dragging={editor.dragging?.id === f.id}
  class:chosen={editor.marked.includes(f.id)}
  class:blocked={editor.dragging?.id === f.id && editor.dragging.blocked}
  style="left: {left(f)}px; top: {top(f)}px; width: {layout.fieldW(f)}px; height: {layout.fieldH(f)}px{colours.washOf(f) ? `; background-image: ${colours.washOf(f)}` : ''}{colours.borderOf(f) ? `; --edge: ${colours.borderOf(f)}` : ''}" aria-label={f.title || t("Feld")}>
  <header>
    {#if editing}
      <button class="handle" class:on={editor.marked.includes(f.id)} aria-pressed={editor.marked.includes(f.id)} onpointerdown={(e) => drag.startDrag(e, f, "move")} onclick={() => editor.mark(f)} aria-label={t("Feld verschieben oder auswählen")} title={t("Ziehen zum Verschieben, klicken zum Auswählen")}>
        <Icon name="grip" size={18} />
      </button>
      <input class="title-input" value={f.title} oninput={(e) => editor.retitle(f, e.currentTarget.value)} placeholder={t("Titel")} aria-label={t("Titel des Felds")} />
      {#if auto(f)}<span class="badge small" title={t("Füllt sich von selbst")}>{autoLabel(f)}</span>{/if}
      <span class="muted size">{f.cols} × {f.rows}</span>
      <button class="icon-btn" class:on={editor.styling === f.id} aria-expanded={editor.styling === f.id} onclick={() => { editor.styling = editor.styling === f.id ? null : f.id; editor.listing = null; }} aria-label={t("Stil des Felds")} title={t("Stil des Felds")}><Icon name="palette" size={16} /></button>
      <button class="icon-btn" onclick={() => editor.removeField(f)} aria-label={t("Feld entfernen")} title={t("Feld entfernen")}><Icon name="trash" size={15} /></button>
    {:else}
      <h2>{f.title}</h2>
      {@const n = gameCount(f)}
      <span class="muted">{n === 1 ? t("1 Spiel") : t("{n} Spiele", { n })}</span>
    {/if}
  </header>
  {#if editing && editor.styling === f.id}
    <FieldStylePicker
      field={f}
      onall={() => {
        for (const o of editor.draft?.fields ?? []) Object.assign(o, { style: f.style, borderColor: f.borderColor });
      }}
      onclose={() => (editor.styling = null)} />
  {/if}
  {#if editing && editor.listing?.field === f.id}
    {@const at = editor.listing}
    {@const slot = editor.slotAt(f, at)}
    {#if slot?.others?.length}
      <SwitcherGames
        games={gamesOf(slot).flatMap((id) => app.byId.get(id) ?? [])}
        flow={slot.flow ?? "single"}
        size={slot.size ?? "normal"}
        onflow={(flow) => editor.setFlow(f, slot, flow)}
        onsize={(size) => editor.resizeTile(f, at, size)}
        ontake={(g) => editor.takeOut(f, slot, [g.id])}
        onsplit={() => editor.split(f, at)}
        onclose={() => (editor.listing = null)} />
    {/if}
  {/if}
  <div class="slots" class:scrolls={layout.scrolls(f)} use:sideScroll style="grid-template-columns: repeat({gridCols(f)}, var(--cw)); grid-template-rows: repeat({f.rows}, {layout.slotH(f)}px)">
    {#each cells(f) as tile (`${tile.col}:${tile.row}`)}
      <Tile {board} field={f} {tile} />
    {/each}
    {#if drag.landing?.field === f.id}
      {@const sp = span(drag.landing)}
      <div class="landing" style="grid-area: {drag.landing.row + 1} / {drag.landing.col + 1} / span {sp.rows} / span {sp.cols}"></div>
    {/if}
  </div>
  {#if editing}
    <button class="resize" onpointerdown={(e) => drag.startDrag(e, f, "resize")} aria-label={t("Feldgröße ändern")} title={t("Größe ändern")}></button>
  {/if}
</section>

<style>
  /* Over a background, fields turn to frosted glass. */
  .field {
    transition: background-color 0.45s;
  }
  :global(.has-bg) .field {
    background-color: color-mix(in srgb, var(--surface) 62%, transparent);
    backdrop-filter: blur(14px) saturate(1.2);
    border-color: rgb(255 255 255 / 0.08);
  }
  .badge {
    padding: 5px 12px;
    border-radius: 999px;
    background: var(--surface-3);
    font-size: 13px;
    font-weight: 600;
  }
  .field {
    position: absolute;
    box-sizing: border-box;
    padding: 0 var(--pad) var(--pad);
    border-radius: 18px;
    background: var(--surface);
    border: 1px solid var(--border);
  }
  /* Frosted glass, also without a background behind it. */
  .field.glass {
    background-color: color-mix(in srgb, var(--surface-2) 42%, transparent);
    /* Darker behind bright pictures, so the title stays readable. */
    backdrop-filter: blur(20px) saturate(1.35) brightness(0.62);
    border-color: rgb(255 255 255 / 0.13);
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.08);
  }
  /* Only title and covers. */
  .field.bare {
    background: none;
    backdrop-filter: none;
    border-color: transparent;
  }
  .field.glass header > .muted {
    color: var(--text-2);
  }
  .field.bare h2 {
    /* Room for the shadow, which would be cut off. */
    margin: -24px;
    padding: 24px;
  }
  .field.bare header > .muted {
    /* Above the title's shadow. */
    position: relative;
  }
  .field.bare h2,
  .field.bare header > .muted {
    color: #fff;
    text-shadow:
      0 1px 2px rgb(0 0 0 / 0.95),
      0 0 10px rgb(0 0 0 / 0.85),
      0 0 24px rgb(0 0 0 / 0.75);
  }
  /* A ring that lies over the normal border. */
  .field.border::after {
    content: "";
    position: absolute;
    inset: -1px;
    padding: 2px;
    border-radius: 18px;
    background: var(--edge, var(--accent));
    mask:
      linear-gradient(#000 0 0) content-box exclude,
      linear-gradient(#000 0 0);
    pointer-events: none;
  }
  :global(.editing) .field {
    border: 2px dashed var(--border-strong);
  }
  :global(.has-bg .editing) .field {
    border-color: rgb(255 255 255 / 0.35);
  }
  .field.styling {
    z-index: 4;
  }
  .field {
    display: flex;
    flex-direction: column;
    /* Keeps the cover glow above the field's own background. */
    isolation: isolate;
  }
  .field.dragging {
    z-index: 5;
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.45);
  }
  .field.blocked {
    border: 2px solid #ef4444;
    box-shadow:
      0 0 0 4px rgb(239 68 68 / 0.25),
      0 0 28px rgb(239 68 68 / 0.45);
  }
  .field.chosen {
    box-shadow: 0 0 0 3px var(--accent);
  }
  .field header {
    height: var(--head);
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .field h2 {
    font-size: 19px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .field header .muted {
    font-size: 13px;
    white-space: nowrap;
  }
  .handle {
    cursor: grab;
    touch-action: none;
    border: 0;
    background: none;
    color: var(--text-muted);
    padding: 4px;
    border-radius: 6px;
    display: grid;
    place-items: center;
  }
  .handle.on {
    color: var(--on-accent);
    background: var(--accent);
  }
  .handle:active {
    cursor: grabbing;
  }
  .title-input {
    flex: 1 0 70px;
    width: 0;
    min-width: 0;
    font-family: var(--font-display);
    font-size: 18px;
    font-weight: 600;
    background: transparent;
    border: 0;
    border-bottom: 2px solid var(--accent);
    color: var(--text);
    outline: none;
  }
  .size {
    margin-left: auto;
  }
  .icon-btn {
    border: 0;
    background: none;
    color: var(--text-muted);
    padding: 4px;
    border-radius: 6px;
    display: grid;
    place-items: center;
  }
  .icon-btn.on,
  .icon-btn:hover {
    color: var(--text);
    background: var(--surface-3);
  }
  .slots {
    flex: 1;
    display: grid;
    gap: var(--gap);
    /* "safe": a field that scrolls starts at its left edge, not cut off. */
    justify-content: safe center;
    align-content: start;
  }
  .slots.scrolls {
    overflow-x: auto;
    padding-bottom: 6px;
    scrollbar-width: thin;
    scrollbar-color: var(--border-strong) transparent;
  }
  /* Such a field cuts off what sticks out: this gives leaning covers and
     their glow room without moving anything. */
  :global(.canvas:not(.editing)) .slots.scrolls {
    margin: -24px calc(-1 * var(--pad)) 0;
    padding: 24px var(--pad) 6px;
  }
  .badge.small {
    padding: 3px 9px;
    font-size: 12px;
    white-space: nowrap;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* The whole area a dragged game will take. */
  .landing {
    pointer-events: none;
    z-index: 2;
    border-radius: 12px;
    outline: 3px solid var(--accent);
    outline-offset: 2px;
    background: color-mix(in srgb, var(--accent) 28%, transparent);
  }
  .resize {
    position: absolute;
    right: 4px;
    bottom: 4px;
    width: 20px;
    height: 20px;
    border: 0;
    padding: 0;
    background: none;
    border-right: 3px solid var(--accent);
    border-bottom: 3px solid var(--accent);
    border-radius: 0 0 8px 0;
    cursor: nwse-resize;
    touch-action: none;
  }
</style>
