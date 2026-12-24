<!-- What can be done with the chosen games or fields. -->
<script lang="ts">
  import { ARRANGE } from "#lib/align.ts";
  import { t } from "#lib/i18n.svelte.ts";
  import type { BoardEditor } from "#lib/board/editor.svelte.ts";
  import Icon from "../Icon.svelte";

  let { editor }: { editor: BoardEditor } = $props();
</script>

{#if editor.picked}
  <div class="pickbar" role="toolbar" aria-label={t("Ausgewählte Spiele")}>
    <span role="status">{editor.pickedGames === 1 ? t("1 ausgewählt") : t("{n} ausgewählt", { n: editor.pickedGames })}</span>
    <button class="btn primary" disabled={editor.pickedTiles.length < 2 || editor.pickedGames < 2} onclick={() => editor.makeSwitcher()}><Icon name="layers" size={16} />{t("Zu Switcher zusammenfassen")}</button>
    <button class="btn icon" onclick={() => editor.unpick()} aria-label={t("Auswahl aufheben")} title={t("Auswahl aufheben")}><Icon name="close" size={16} /></button>
  </div>
{/if}

{#if editor.marked.length}
  <div class="pickbar" role="toolbar" aria-label={t("Felder ausrichten")}>
    <span role="status">{editor.marked.length === 1 ? t("1 Feld ausgewählt") : t("{n} Felder ausgewählt", { n: editor.marked.length })}</span>
    <span class="arrange">
      {#each ARRANGE as a (a.id)}
        <button class="icon-btn" disabled={!editor.arranged(a.id)} onclick={() => editor.align(a.id)} aria-label={t(a.label)} title={t(a.label)}><Icon name={a.icon} size={20} /></button>
      {/each}
    </span>
    <button class="btn icon" onclick={() => editor.unpick()} aria-label={t("Auswahl aufheben")} title={t("Auswahl aufheben")}><Icon name="close" size={16} /></button>
  </div>
{/if}

<style>
  .icon-btn {
    border: 0;
    background: none;
    color: var(--text-muted);
    padding: 4px;
    border-radius: 6px;
    display: grid;
    place-items: center;
  }
  .icon-btn:hover {
    color: var(--text);
    background: var(--surface-3);
  }
  .pickbar {
    position: absolute;
    left: calc((100% - 320px) / 2);
    bottom: 24px;
    transform: translateX(-50%);
    z-index: 3;
    width: max-content;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 12px 14px 12px 20px;
    border-radius: 18px;
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    box-shadow: 0 18px 50px rgb(0 0 0 / 0.55);
    font-weight: 600;
  }
  .arrange {
    display: flex;
    gap: 2px;
  }
  .arrange .icon-btn {
    padding: 7px;
    color: var(--text);
  }
  .arrange .icon-btn:disabled {
    opacity: 0.3;
    background: none;
  }
  /* Between aligning and spreading. */
  .arrange .icon-btn:nth-child(4),
  .arrange .icon-btn:nth-child(7) {
    margin-left: 10px;
  }
  .pickbar .btn.icon {
    padding: 9px;
  }
</style>
