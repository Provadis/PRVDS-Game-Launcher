<script lang="ts">
  import { t } from "#lib/i18n.svelte.ts";
  import { api } from "#lib/api.ts";
  import { app } from "#lib/state.svelte.ts";
  import type { Bookmark, Game } from "#lib/types.ts";
  import BookmarkDialog from "./BookmarkDialog.svelte";
  import Icon from "./Icon.svelte";

  let { game }: { game: Game } = $props();
  let editing = $state<Bookmark | "new" | null>(null);
  let running = $derived(app.running.includes(game.id));

  const locked = (b: Bookmark) => b.kind === "program" && running;

  async function toggle(b: Bookmark, box: HTMLInputElement) {
    try {
      app.upsert(await api.saveBookmark(game.id, b.id, { ...$state.snapshot(b), enabled: box.checked }));
    } catch (e) {
      box.checked = b.enabled;
      app.error(e);
    }
  }

  async function remove(b: Bookmark) {
    try {
      app.upsert(await api.deleteBookmark(game.id, b.id));
      app.toast(t("„{name}“ entfernt", { name: b.name }));
    } catch (e) {
      app.error(e);
    }
  }

  async function open(b: Bookmark) {
    try {
      await api.openBookmark(game.id, b.id);
    } catch (e) {
      app.error(e);
    }
  }

  async function setDefault(launchWithBookmarks: boolean) {
    try {
      app.upsert(await api.updateGame(game.id, { launchWithBookmarks }));
    } catch (e) {
      app.error(e);
    }
  }
</script>

<section class="panel" aria-labelledby="bookmarks-title">
  <header>
    <h2 id="bookmarks-title">{t("Bookmarks")}</h2>
    <button class="btn" onclick={() => (editing = "new")}><Icon name="plus" size={16} />{t("Bookmark hinzufügen")}</button>
  </header>

  {#if game.bookmarks.length}
    <fieldset>
      <legend>{t("Beim Klick auf „Spielen“")}</legend>
      <label class:on={!game.launchWithBookmarks}>
        <input type="radio" name="launch-default" checked={!game.launchWithBookmarks} onchange={() => setDefault(false)} />
        {t("Starte nur das Spiel")}
      </label>
      <label class:on={game.launchWithBookmarks}>
        <input type="radio" name="launch-default" checked={game.launchWithBookmarks} onchange={() => setDefault(true)} />
        {t("Starte Spiel mit Bookmarks")}
      </label>
    </fieldset>
    <p class="muted">{t("Mit Bookmarks öffnet der Launcher zuerst alle angehakten Einträge, wartet 5 Sekunden und startet dann das Spiel.")}</p>
    <ul>
      {#each game.bookmarks as b (b.id)}
        <li class:off={!b.enabled}>
          <input
            type="checkbox"
            checked={b.enabled}
            onchange={(e) => toggle(b, e.currentTarget)}
            aria-label={t("{name} beim Start mit öffnen", { name: b.name })}
            title={t("Beim Start mit öffnen")} />
          <span class="kind"><Icon name={b.kind === "link" ? "link" : "app"} /></span>
          <span class="text">
            <strong>{b.name}</strong>
            <span class="target" title={b.args ? `${b.target} ${b.args}` : b.target}>{b.target}{b.args ? ` ${b.args}` : ""}</span>
          </span>
          <button
            class="btn small"
            onclick={() => open(b)}
            disabled={locked(b)}
            aria-label={t("{name} öffnen", { name: b.name })}
            title={locked(b) ? t("Das Spiel läuft. Programme lassen sich erst danach öffnen.") : undefined}>{t("Öffnen")}</button>
          <button class="tool" onclick={() => (editing = b)} aria-label={t("{name} bearbeiten", { name: b.name })} title={t("Bearbeiten")}><Icon name="edit" size={16} /></button>
          <button class="tool" onclick={() => remove(b)} aria-label={t("{name} entfernen", { name: b.name })} title={t("Entfernen")}><Icon name="trash" size={16} /></button>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="muted">{t("Hinterlege Guides, Karten oder Programme, die du zu diesem Spiel offen haben möchtest. Auf Wunsch öffnen sie sich vor jedem Start.")}</p>
  {/if}
</section>

{#if editing}
  <BookmarkDialog {game} bookmark={editing === "new" ? null : editing} onclose={() => (editing = null)} />
{/if}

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
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  h2 {
    font-size: 20px;
    font-weight: 600;
  }
  p {
    margin: 0;
    font-size: 14px;
    line-height: 1.5;
  }
  fieldset {
    margin: 0;
    padding: 0;
    border: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }
  legend {
    padding: 0;
    margin-bottom: 8px;
    font-size: 13px;
    color: var(--text-muted);
  }
  fieldset label {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 16px;
    border-radius: 10px;
    border: 1px solid var(--border-strong);
    font-size: 14px;
    font-weight: 600;
    cursor: pointer;
  }
  fieldset label.on {
    border-color: var(--accent);
    background: var(--surface-2);
  }
  input[type="radio"],
  input[type="checkbox"] {
    accent-color: var(--accent);
    width: 16px;
    height: 16px;
    margin: 0;
    flex-shrink: 0;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 0;
  }
  li + li {
    border-top: 1px solid var(--border);
  }
  .kind {
    display: flex;
    color: var(--text-muted);
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .off .text,
  .off .kind {
    opacity: 0.55;
  }
  strong,
  .target {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  strong {
    font-weight: 600;
    font-size: 15px;
  }
  .target {
    font-size: 13px;
    color: var(--text-muted);
  }
  .small {
    padding: 7px 12px;
    font-size: 13px;
  }
  .tool {
    display: flex;
    padding: 8px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--text-muted);
  }
  .tool:hover {
    color: var(--text);
    background: var(--surface-3);
  }
</style>
