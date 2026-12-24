<!-- The bar above a board: its name, and the buttons to edit it. -->
<script lang="ts">
  import { t } from "#lib/i18n.svelte.ts";
  import { app } from "#lib/state.svelte.ts";
  import { STATUSES } from "#lib/types.ts";
  import type { BoardEditor } from "#lib/board/editor.svelte.ts";
  import { placed } from "#lib/board/fields.ts";
  import BackgroundPicker from "../BackgroundPicker.svelte";
  import Icon from "../Icon.svelte";

  let { editor }: { editor: BoardEditor } = $props();

  let shown = $derived(editor.shown);
  let filled = $derived(shown ? shown.fields.reduce((n, f) => n + placed(f).length, 0) : 0);
</script>

<div class="bar">
  {#if editor.draft}
    <input class="name-input" bind:value={editor.draft.name} aria-label={t("Name des Boards")} />
    <span class="badge">{t("Bearbeiten")}</span>
    <span class="spacer"></span>
    <button class="btn" onclick={() => editor.addField()}><Icon name="plus" size={16} />{t("Feld hinzufügen")}</button>
    <select
      class="input collection-pick"
      aria-label={t("Feld hinzufügen, das sich selbst füllt")}
      onchange={(e) => {
        const v = e.currentTarget.value;
        e.currentTarget.value = "";
        if (v) editor.addField(v);
      }}>
      <option value="">{t("Automatisches Feld …")}</option>
      {#if app.collections.length}
        <optgroup label={t("Sammlungen")}>
          {#each app.collections as c (c.id)}
            <option value="c{c.id}">{c.name}</option>
          {/each}
        </optgroup>
      {/if}
      <optgroup label={t("Status")}>
        {#each STATUSES.filter((s) => s.id !== "none") as s (s.id)}
          <option value="s{s.id}">{t(s.label)}</option>
        {/each}
      </optgroup>
    </select>
    <span class="bg-wrap">
      <button class="btn" class:active={editor.pickingBg} onclick={() => (editor.pickingBg = !editor.pickingBg)}><Icon name="image" size={16} />{t("Hintergrund")}</button>
      {#if editor.pickingBg}
        <BackgroundPicker
          value={editor.draft.background ?? null}
          follow={editor.draft.followGame}
          onchange={(bg) => editor.draft && (editor.draft.background = bg)}
          onfollow={(on) => editor.draft && (editor.draft.followGame = on)}
          onclose={() => (editor.pickingBg = false)} />
      {/if}
    </span>
    <button class="btn" onclick={() => editor.undo()} disabled={!editor.steps.any} title={t("Letzte Aktion rückgängig machen (Strg+Z)")}><Icon name="undo" size={16} />{t("Rückgängig")}</button>
    <button class="btn" onclick={() => editor.endEdit()}>{t("Abbrechen")}</button>
    <button class="btn primary" onclick={() => editor.save()} disabled={editor.saving || !editor.draft.name.trim()}>{editor.saving ? t("Speichert …") : t("Fertig")}</button>
  {:else if shown}
    <h1>{shown.name}</h1>
    <span class="muted">{shown.fields.length === 1 ? t("1 Feld") : t("{n} Felder", { n: shown.fields.length })} · {filled === 1 ? t("1 Platz belegt") : t("{n} Plätze belegt", { n: filled })}</span>
    <span class="spacer"></span>
    <button class="btn" onclick={() => editor.startEdit()}><Icon name="edit" size={16} />{t("Bearbeiten")}</button>
  {/if}
</div>

<style>
  .bg-wrap {
    position: relative;
  }
  :global(.has-bg) .bar .btn:not(.primary):not(.active) {
    background: color-mix(in srgb, var(--bg) 60%, transparent);
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 14px;
    flex-wrap: wrap;
  }
  h1 {
    font-size: 28px;
  }
  .name-input {
    font-family: var(--font-display);
    font-size: 26px;
    font-weight: 600;
    background: transparent;
    border: 0;
    border-bottom: 2px solid var(--accent);
    color: var(--text);
    padding: 2px 0;
    min-width: 0;
    width: 320px;
    outline: none;
  }
  .badge {
    padding: 5px 12px;
    border-radius: 999px;
    background: var(--surface-3);
    font-size: 13px;
    font-weight: 600;
  }
  .spacer {
    flex: 1;
  }
  .collection-pick {
    width: auto;
    min-width: 180px;
  }
  :global(.has-bg) .bar h1,
  :global(.has-bg) .bar > .muted {
    color: #fff;
    text-shadow:
      0 1px 2px rgb(0 0 0 / 0.95),
      0 0 10px rgb(0 0 0 / 0.85),
      0 0 24px rgb(0 0 0 / 0.75);
  }
</style>
