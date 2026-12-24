<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { t } from "#lib/i18n.svelte.ts";
  import { api } from "#lib/api.ts";
  import { app } from "#lib/state.svelte.ts";
  import { STATUSES, type Game, type Status } from "#lib/types.ts";
  import Icon from "./Icon.svelte";

  // One panel per game: the page renews it when another game is opened.
  let { game }: { game: Game } = $props();
  const id = untrack(() => game.id);

  let notes = $state(untrack(() => game.notes));
  let saved = $state(untrack(() => game.notes));
  let timer: ReturnType<typeof setTimeout> | undefined;

  const WAIT = 800;

  function changed() {
    clearTimeout(timer);
    timer = setTimeout(saveNotes, WAIT);
  }

  async function saveNotes() {
    clearTimeout(timer);
    const text = notes;
    if (text === saved) return;
    const before = saved;
    saved = text;
    try {
      app.upsert(await api.updateGame(id, { notes: text }));
    } catch (e) {
      // Counts as unsaved again, so the next change or leaving tries once more.
      if (saved === text) saved = before;
      app.error(e);
    }
  }

  async function setStatus(status: Status) {
    try {
      app.upsert(await api.updateGame(id, { status }));
    } catch (e) {
      app.error(e);
    }
  }

  // Leaving the page must not lose what was typed last.
  onDestroy(saveNotes);
</script>

<svelte:window onblur={saveNotes} onpagehide={saveNotes} />

<section class="panel">
  <h2>{t("Status und Notizen")}</h2>
  <div class="chips" role="radiogroup" aria-label={t("Status")}>
    {#each STATUSES as s (s.id)}
      <button class="chip" class:active={game.status === s.id} role="radio" aria-checked={game.status === s.id} onclick={() => setStatus(s.id)}>
        {#if s.icon}<Icon name={s.icon} size={14} stroke={2.4} />{/if}{t(s.label)}
      </button>
    {/each}
  </div>
  <label>
    <span class="sr-only">{t("Notizen")}</span>
    <textarea class="input" rows="4" placeholder={t("Notizen, zum Beispiel: Wo war ich stehen geblieben?")} bind:value={notes} oninput={changed} onblur={saveNotes}></textarea>
  </label>
</section>

<style>
  .panel {
    position: relative;
    padding: 26px 30px;
    border-radius: 20px;
    background: var(--surface);
    border: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  h2 {
    font-size: 20px;
    font-weight: 600;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  textarea {
    display: block;
    resize: vertical;
    min-height: 90px;
    background: var(--bg-raised);
    line-height: 1.5;
  }
</style>
