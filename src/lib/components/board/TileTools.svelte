<!-- The buttons over a tile while its board is being edited. -->
<script lang="ts">
  import { t } from "#lib/i18n.svelte.ts";
  import { sizesFor, type BoardField } from "#lib/types.ts";
  import type { BoardDrag } from "#lib/board/drag.svelte.ts";
  import type { BoardEditor } from "#lib/board/editor.svelte.ts";
  import type { Tile } from "#lib/board/fields.ts";
  import Icon from "../Icon.svelte";

  let {
    editor,
    drag,
    field: f,
    tile,
    marked,
    band,
  }: { editor: BoardEditor; drag: BoardDrag; field: BoardField; tile: Tile; marked: boolean; band: boolean } = $props();

  let { col, row, size, games, flow } = $derived(tile);
  let name = $derived(games[0].name);
  let several = $derived(games.length > 1);
  let open = $derived(editor.listing?.field === f.id && editor.listing.col === col && editor.listing.row === row);
</script>

<button class="pick" aria-pressed={marked} onclick={() => editor.pick(f, `${col}:${row}`)} aria-label={t("{name} auswählen", { name: several ? t("Switcher mit {n} Spielen", { n: games.length }) : name })}>
  {#if marked}<span class="tick"><Icon name="check" size={20} stroke={3} /></span>{/if}
</button>
{#if several}
  <span class="switcher">
    <button aria-expanded={open} onclick={() => editor.list(open ? null : { field: f.id, col, row })} aria-label={t("Spiele im Switcher")} title={t("Spiele im Switcher")}><Icon name="layers" size={15} />{games.length}</button>
    <button onclick={() => editor.split(f, { col, row })} title={t("Switcher auflösen")}>{t("Auflösen")}</button>
  </span>
{/if}
<button class="remove" onclick={() => editor.removeTile(f, tile)} aria-label={several ? t("Switcher aus dem Feld nehmen") : t("{name} aus dem Feld nehmen", { name })} title={t("Entfernen")}><Icon name="close" size={14} /></button>
<span class="sizes" role="group" aria-label={t("Größe von {name}", { name })}>
  {#each sizesFor(flow) as s (s.id)}
    <button class:on={s.id === size} aria-pressed={s.id === size} onclick={() => editor.resizeTile(f, { col, row }, s.id)} aria-label={t(s.label)} title={t(s.label)}><Icon name={s.icon} size={16} /></button>
  {/each}
</span>
{#if band}
  <!-- Draggable itself, or the tile would be dragged instead. -->
  <button
    class="resize"
    draggable="true"
    ondragstart={(e) => {
      e.preventDefault();
      e.stopPropagation();
    }}
    onpointerdown={(e) => drag.pullBand(e, f, tile)}
    aria-label={t("Länge des Bands ändern")}
    title={t("Länge ändern")}></button>
{/if}

<style>
  .sizes {
    position: absolute;
    left: 6px;
    top: 6px;
    display: flex;
    padding: 2px;
    border-radius: 10px;
    background: rgba(10, 11, 14, 0.85);
  }
  .sizes button {
    width: 25px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 7px;
    background: none;
    color: #fff;
    display: grid;
    place-items: center;
  }
  .sizes button:hover {
    background: rgba(255, 255, 255, 0.16);
  }
  .sizes button.on {
    background: var(--accent);
    color: var(--on-accent);
  }
  .pick {
    position: absolute;
    inset: 0;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    background: none;
    cursor: inherit;
    display: grid;
    place-items: center;
  }
  .pick:hover {
    box-shadow: inset 0 0 0 2px rgb(255 255 255 / 0.5);
  }
  .pick[aria-pressed="true"] {
    background: color-mix(in srgb, var(--accent) 24%, transparent);
    box-shadow: 0 0 0 3px var(--accent);
  }
  .tick {
    width: 38px;
    height: 38px;
    border-radius: 999px;
    background: var(--accent);
    color: var(--on-accent);
    display: grid;
    place-items: center;
  }
  .switcher {
    position: absolute;
    left: 6px;
    right: 6px;
    bottom: 6px;
    display: flex;
    gap: 2px;
    padding: 2px;
    border-radius: 10px;
    background: rgba(10, 11, 14, 0.85);
    max-width: 150px;
  }
  .switcher button {
    height: 26px;
    padding: 0 7px;
    border: 0;
    border-radius: 7px;
    background: none;
    color: #fff;
    font-size: 13px;
    font-weight: 600;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
  }
  .switcher button:last-child {
    flex: 1;
  }
  .switcher button:hover,
  .switcher button[aria-expanded="true"] {
    background: rgba(255, 255, 255, 0.16);
  }
  .remove {
    position: absolute;
    top: 6px;
    right: 6px;
    width: 26px;
    height: 26px;
    border-radius: 8px;
    border: 0;
    background: rgba(10, 11, 14, 0.78);
    color: var(--text);
    display: grid;
    place-items: center;
  }
  .resize {
    position: absolute;
    right: 0;
    bottom: 0;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    border-right: 5px solid var(--accent);
    border-bottom: 5px solid var(--accent);
    border-radius: 0 0 10px 0;
    background: none;
    cursor: nwse-resize;
    touch-action: none;
    filter: drop-shadow(0 0 2px rgb(0 0 0 / 0.8));
  }
</style>
