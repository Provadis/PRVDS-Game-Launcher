<!-- One board: its fields on a canvas, the bar above it and, while it is being
  edited, the list of games beside it. -->
<script lang="ts">
  import { untrack } from "svelte";
  import { t } from "#lib/i18n.svelte.ts";
  import { GAP, CW, HEAD, PAD, STEP, left } from "#lib/board/fields.ts";
  import { BoardScreen } from "#lib/board/screen.svelte.ts";
  import BoardBackdrop from "./BoardBackdrop.svelte";
  import GameBackdrop from "./GameBackdrop.svelte";
  import Icon from "./Icon.svelte";
  import Bar from "./board/Bar.svelte";
  import Field from "./board/Field.svelte";
  import GamePool from "./board/GamePool.svelte";
  import Selections from "./board/Selections.svelte";

  let { id }: { id: number } = $props();

  const board = new BoardScreen(() => id);
  const { editor, layout, drag, spotlight } = board;
  let shown = $derived(editor.shown);
  let editing = $derived(editor.editing);

  let canvasW = $derived(
    shown ? Math.max(0, ...shown.fields.map((f) => left(f) + layout.fieldW(f))) + (editing ? 240 : 0) : 0,
  );
  let canvasH = $derived(
    shown ? Math.max(0, ...shown.fields.map(layout.bottom)) + (editing ? 320 : 0) : 0,
  );

  function onKey(e: KeyboardEvent) {
    if (!editing) return;
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "z") {
      // Text fields undo their own typing.
      const el = e.target as HTMLElement;
      if (el.matches("textarea, input:not([type=range], [type=checkbox], [type=radio], [type=color])")) return;
      e.preventDefault();
      editor.undo();
    }
    if (e.key !== "Escape") return;
    if (editor.picked || editor.marked.length) editor.unpick();
    else editor.endEdit();
  }

  // Leave edit mode when switching to another board.
  $effect(() => {
    void id;
    untrack(() => {
      editor.endEdit();
      spotlight.reset();
    });
  });
</script>

<svelte:window onkeydown={onKey} />

{#if shown}
  <div class="board-screen" class:has-bg={!!shown.background || spotlight.gameShown}>
    {#if shown.background}
      <BoardBackdrop bg={shown.background} paused={spotlight.gameCovers} />
    {/if}
    <GameBackdrop game={spotlight.spot?.game ?? null} bind:shown={spotlight.gameShown} bind:covered={spotlight.gameCovers} />
    <main class="scroll" bind:clientWidth={layout.mainW}>
      <Bar {editor} />

      {#if editing}
        <p class="muted hint">{t("Spiele aus der Liste rechts in einen Platz ziehen, Felder am Griff verschieben und an der Ecke größer ziehen. Leere Plätze bleiben als Lücke.")} {t("Mehrere Spiele anklicken, um sie zu einem Switcher zusammenzufassen.")} {t("Mehrere Felder am Griff anklicken, um sie auszurichten.")}</p>
      {/if}

      {#if !shown.fields.length && !editing}
        <div class="empty">
          <p class="muted">{t("Dieses Board ist noch leer.")}</p>
          <button class="btn primary" onclick={() => { editor.startEdit(); editor.addField(); }}><Icon name="plus" size={16} />{t("Erstes Feld anlegen")}</button>
        </div>
      {/if}

      <div class="canvas" class:editing style="width: {canvasW}px; height: {canvasH}px; --cw: {CW}px; --gap: {GAP}px; --pad: {PAD}px; --head: {HEAD}px; --step: {STEP}px">
        {#each shown.fields as f (f.id)}
          <Field {board} field={f} />
        {/each}
        {#each drag.lines as line}
          <div class="line" style="left: {line.l - 1}px; top: {line.t - 1}px; width: {line.w + 2}px; height: {line.h + 2}px"></div>
        {/each}
      </div>
    </main>

    <Selections {editor} />
    {#if editing}<GamePool {drag} />{/if}
  </div>
{:else}
  <main class="scroll"><p class="muted">{t("Dieses Board gibt es nicht mehr.")}</p></main>
{/if}

<style>
  .board-screen {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    height: 100vh;
  }
  .board-screen > main,
  .board-screen > :global(aside) {
    position: relative;
    z-index: 1;
  }
  /* Above the game list, so the background picker can reach over it. */
  .board-screen > main {
    z-index: 2;
  }
  main {
    flex: 1;
    min-width: 0;
    overflow: auto;
    padding: 36px 48px;
    display: flex;
    flex-direction: column;
    gap: 28px;
  }
  .hint {
    font-size: 14px;
    margin: -16px 0 0;
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 12px;
  }
  .canvas {
    position: relative;
    flex-shrink: 0;
    min-width: 100%;
  }
  .canvas.editing {
    background-image: radial-gradient(circle, var(--border) 1px, transparent 1px);
    background-size: var(--step) var(--step);
  }
  .line {
    position: absolute;
    z-index: 6;
    background: var(--accent);
    pointer-events: none;
  }
</style>
