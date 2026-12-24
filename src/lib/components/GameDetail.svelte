<script lang="ts">
  import { t } from "#lib/i18n.svelte.ts";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { api } from "#lib/api.ts";
  import { app } from "#lib/state.svelte.ts";
  import { formatPlaytime, formatSize, placeholderColors, relativeDay } from "#lib/format.ts";
  import { coverAccent } from "#lib/theme.svelte.ts";
  import { platformLabel, type ArtKind, type Game, type GamePatch } from "#lib/types.ts";
  import ArtPicker from "./ArtPicker.svelte";
  import BookmarksPanel from "./BookmarksPanel.svelte";
  import CollectionsPanel from "./CollectionsPanel.svelte";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";
  import PlaytimePanel from "./PlaytimePanel.svelte";
  import StatusPanel from "./StatusPanel.svelte";
  import TagEditor from "./TagEditor.svelte";
  import TrackingPanel from "./TrackingPanel.svelte";

  let { id }: { id: number } = $props();
  let game = $derived(app.byId.get(id));
  const accent = coverAccent(() => game);
  let menuOpen = $state(false);
  let launchMenu = $state(false);
  let running = $derived(app.running.includes(id));
  let renaming = $state(false);
  let nameDraft = $state("");
  let picker = $state<ArtKind | null>(null);
  let dropping = $state(false);
  let refreshing = $state(false);
  let leaving = $state(false);
  let hero = $derived(game?.heroPath ? convertFileSrc(game.heroPath) : null);
  let colors = $derived(placeholderColors(game?.name ?? ""));
  let backLabel = $derived.by(() => {
    const b = app.back;
    if (b.kind === "board") return app.boards.find((x) => x.id === b.id)?.name ?? t("Bibliothek");
    if (b.kind === "settings") return t("Einstellungen");
    if (b.kind === "storage") return t("Speicherplatz");
    if (b.kind === "import") return t("Import");
    return t("Bibliothek");
  });

  // Drop an image file anywhere on the page to use it as cover.
  const hasFiles = (e: DragEvent) => !!e.dataTransfer?.types.includes("Files");

  function onDragOver(e: DragEvent) {
    if (!hasFiles(e)) return;
    e.preventDefault();
    dropping = true;
  }

  function onDragLeave(e: DragEvent) {
    // Only when the pointer leaves the window, not between child elements.
    if (!e.relatedTarget) dropping = false;
  }

  async function onDrop(e: DragEvent) {
    if (!hasFiles(e)) return;
    e.preventDefault();
    dropping = false;
    const file = Array.from(e.dataTransfer?.files ?? []).find((f) => /\.(png|jpe?g|webp|gif)$/i.test(f.name));
    if (!file || !game) return;
    // Not even read if it is too large.
    if (file.size > 25 * 1024 * 1024) {
      app.error(t("Das Bild ist größer als 25 MB"));
      return;
    }
    try {
      app.upsert(await api.setCoverFromBytes(game.id, new Uint8Array(await file.arrayBuffer())));
      app.toast(t("Cover übernommen"));
    } catch (err) {
      app.error(err);
    }
  }

  async function refresh() {
    if (!game) return;
    menuOpen = false;
    refreshing = true;
    try {
      app.upsert(await api.refreshMetadata(game.id));
      app.toast(t("Infos aktualisiert"));
    } catch (e) {
      app.error(e);
    } finally {
      refreshing = false;
    }
  }

  async function patch(p: GamePatch) {
    if (!game) return;
    try {
      app.upsert(await api.updateGame(game.id, p));
    } catch (e) {
      app.error(e);
    }
  }

  function startRename() {
    if (!game) return;
    nameDraft = game.name;
    renaming = true;
    menuOpen = false;
  }

  async function saveRename(e: SubmitEvent) {
    e.preventDefault();
    await patch({ name: nameDraft });
    renaming = false;
  }

  async function remove(game: Game, withoutShortcut = false) {
    leaving = true;
    try {
      await api.removeGame(game.id, withoutShortcut);
      app.remove(game.id);
      app.goBack();
      app.toast(t("„{name}“ entfernt", { name: game.name }));
    } catch (e) {
      app.error(e);
    } finally {
      leaving = false;
    }
  }

  async function undo() {
    menuOpen = false;
    if (!game) return;
    const bookmarksGone = game.bookmarks.length ? " " + t("Die Bookmarks werden gelöscht.") : "";
    let lost: boolean;
    try {
      lost = !(await api.canPutBack(game.id));
    } catch (e) {
      app.error(e);
      return;
    }
    if (lost) {
      if (!confirm(t("Die Verknüpfung von „{name}“ fehlt im App-Ordner und kann nicht zurück auf den Desktop. Trotzdem aus der Bibliothek entfernen? Spielzeit und Tags gehen verloren.", { name: game.name }) + bookmarksGone)) return;
      await remove(game, true);
      return;
    }
    if (game.source === "connector" || !game.journalId) {
      if (!confirm(t("„{name}“ aus der Bibliothek entfernen? Das Spiel bleibt installiert, Spielzeit und Tags gehen verloren.", { name: game.name }) + (game.journalId ? " " + t("Die Desktop-Verknüpfung kommt zurück.") : "") + bookmarksGone)) return;
      await remove(game);
      return;
    }
    if (!confirm(t("„{name}“ zurück auf den Desktop legen? Das Spiel verschwindet dabei aus der Bibliothek. Importierst du es wieder, sind Spielzeit, Bookmarks und Plätze auf Boards wieder da.", { name: game.name }))) return;
    leaving = true;
    try {
      const path = await api.undoImport(game.id);
      app.remove(game.id);
      app.goBack();
      app.toast(t("Verknüpfung wiederhergestellt: {path}", { path }));
    } catch (e) {
      app.error(e);
    } finally {
      leaving = false;
    }
  }
</script>

<svelte:window onclick={() => (menuOpen = launchMenu = false)} ondragover={onDragOver} ondragleave={onDragLeave} ondrop={onDrop} />

{#if game}
  <div class="detail scroll follows-cover" style="--a: {colors[0]}; --b: {colors[1]}; {accent.style}">
    <div class="hero" aria-hidden="true">
      {#if hero}<img src={hero} alt="" />{/if}
      <div class="fade"></div>
    </div>
    <button class="btn back" onclick={() => app.goBack()}>
      <Icon name="chevronLeft" />{backLabel}
    </button>
    <div class="top">
      <button class="cover" onclick={() => (picker = "cover")} title={t("Cover ändern")} aria-label={t("Cover ändern")}>
        <Cover {game} radius={18} />
        <span class="cover-hint"><Icon name="image" size={16} />{dropping ? t("Bild hier ablegen") : t("Cover ändern")}</span>
      </button>
      <div class="info">
        <div class="pills">
          <span class="pill">{platformLabel(game.platform)}</span>
          {#if game.genre}<span class="pill">{game.genre}</span>{/if}
          {#if game.releaseYear}<span class="pill">{game.releaseYear}</span>{/if}
          {#if game.developer}<span class="pill">{game.developer}</span>{/if}
          {#if game.hidden}<span class="pill warn">{t("Versteckt")}</span>{/if}
        </div>
        {#if renaming}
          <form class="rename" onsubmit={saveRename}>
            <label class="sr-only" for="rename">{t("Name")}</label>
            <!-- svelte-ignore a11y_autofocus -->
            <input id="rename" class="input" bind:value={nameDraft} autofocus />
            <button class="btn primary" type="submit">{t("Speichern")}</button>
            <button class="btn" type="button" onclick={() => (renaming = false)}>{t("Abbrechen")}</button>
          </form>
        {:else}
          <h1>{game.name}</h1>
        {/if}
        <div class="actions">
          <div class="menu-wrap split" class:joined={game.bookmarks.length > 0}>
            <button class="btn big primary" onclick={() => app.launch(game.id)} disabled={!!app.launching}>
              <svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="currentColor"><path d="M7 4v16l13-8z" /></svg>
              {running ? t("Läuft gerade") : t("Spielen")}
            </button>
            {#if game.bookmarks.length}
              <button
                class="btn big primary icon"
                aria-label={t("Anders starten")}
                title={t("Anders starten")}
                aria-expanded={launchMenu}
                disabled={!!app.launching || running}
                onclick={(e) => {
                  e.stopPropagation();
                  menuOpen = false;
                  launchMenu = !launchMenu;
                }}><Icon name="chevronDown" size={20} /></button>
              {#if launchMenu}
                <div class="menu" role="menu">
                  <button role="menuitem" onclick={() => { launchMenu = false; app.launch(game.id, !game.launchWithBookmarks); }}>
                    <Icon name={game.launchWithBookmarks ? "gamepad" : "link"} />{game.launchWithBookmarks ? t("Diesmal nur das Spiel starten") : t("Diesmal mit Bookmarks starten")}
                  </button>
                </div>
              {/if}
            {/if}
          </div>
          <button
            class="btn big icon fav"
            class:on={game.favorite}
            onclick={() => patch({ favorite: !game.favorite })}
            aria-label={game.favorite ? t("Aus Favoriten entfernen") : t("Zu Favoriten")}
            aria-pressed={game.favorite}>
            <Icon name="star" size={22} fill={game.favorite} />
          </button>
          <div class="menu-wrap">
            <button
              class="btn big icon"
              aria-label={t("Mehr Optionen")}
              aria-expanded={menuOpen}
              onclick={(e) => {
                e.stopPropagation();
                launchMenu = false;
                menuOpen = !menuOpen;
              }}><Icon name="more" size={22} stroke={3} /></button>
            {#if menuOpen}
              <div class="menu" role="menu">
                <button role="menuitem" onclick={startRename}><Icon name="edit" />{t("Umbenennen")}</button>
                <button role="menuitem" onclick={() => { picker = "cover"; menuOpen = false; }}><Icon name="image" />{t("Cover ändern")}</button>
                <button role="menuitem" onclick={() => { picker = "hero"; menuOpen = false; }}><Icon name="image" />{t("Hintergrundbild ändern")}</button>
                <button role="menuitem" onclick={refresh} disabled={refreshing}><Icon name="refresh" />{t("Infos neu laden")}</button>
                <button role="menuitem" onclick={() => patch({ hidden: !game.hidden })}>
                  <Icon name={game.hidden ? "eye" : "eyeOff"} />{game.hidden ? t("Wieder anzeigen") : t("Verstecken")}
                </button>
                <button role="menuitem" class="danger" disabled={leaving} onclick={undo}>
                  <Icon name={game.source === "desktop" && game.journalId ? "undo" : "trash"} />{game.source === "desktop" && game.journalId ? t("Zurück auf den Desktop") : t("Aus Bibliothek entfernen")}
                </button>
              </div>
            {/if}
          </div>
        </div>
      </div>
      <dl class="stats">
        <div><dt>{t("Spielzeit")}</dt><dd>{formatPlaytime(game.playtimeSecs)}</dd></div>
        <div><dt>{t("Zuletzt gespielt")}</dt><dd>{relativeDay(game.lastPlayed)}</dd></div>
        <div><dt>{t("Starts")}</dt><dd>{game.playCount}</dd></div>
        <div><dt>{t("Größe")}</dt><dd>{formatSize(game)}</dd></div>
      </dl>
    </div>
    <StatusPanel {game} />
    <BookmarksPanel {game} />
    <div class="cols">
      <PlaytimePanel {game} />
      <TrackingPanel {game} />
    </div>
    {#if game.summary}
      <section class="panel">
        <h2>{t("Über das Spiel")}</h2>
        <p class="summary">{game.summary}</p>
      </section>
    {/if}
    <div class="cols">
      <section class="panel">
        <h2>{t("Sammlungen")}</h2>
        <CollectionsPanel {game} />
      </section>
      <section class="panel">
        <h2>{t("Tags")}</h2>
        <TagEditor {game} />
      </section>
    </div>
  </div>
  {#if picker}
    <ArtPicker {game} kind={picker} onclose={() => (picker = null)} />
  {/if}
{/if}

<style>
  .detail {
    position: relative;
    flex: 1;
    height: 100vh;
    padding: 32px clamp(24px, 5vw, 120px) 64px;
    display: flex;
    flex-direction: column;
    gap: 40px;
  }
  .back {
    position: relative;
    align-self: flex-start;
    background: color-mix(in srgb, var(--bg) 60%, transparent);
  }
  .hero {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    height: 520px;
    background: linear-gradient(115deg, var(--a) 0%, var(--b) 75%, var(--bg) 100%);
    overflow: hidden;
  }
  .hero img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: center 25%;
  }
  .fade {
    position: absolute;
    inset: 0;
    background: linear-gradient(180deg, color-mix(in srgb, var(--bg) 15%, transparent) 0%, color-mix(in srgb, var(--bg) 55%, transparent) 55%, var(--bg) 100%);
  }
  .top,
  .panel {
    position: relative;
  }
  .top {
    margin-top: 180px;
  }
  .cols {
    position: relative;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(440px, 1fr));
    gap: 28px;
    align-items: start;
  }
  .summary {
    margin: 0;
    line-height: 1.6;
    color: var(--text-2);
    max-width: 960px;
  }
  .top {
    display: flex;
    gap: 48px;
    align-items: flex-end;
    flex-wrap: wrap;
  }
  .cover {
    position: relative;
    width: 260px;
    flex-shrink: 0;
    padding: 0;
    border: 0;
    background: none;
    border-radius: 18px;
  }
  .cover-hint {
    position: absolute;
    left: 50%;
    bottom: 16px;
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 12px;
    border-radius: 999px;
    background: rgba(10, 11, 14, 0.85);
    font-size: 13px;
    font-weight: 600;
    white-space: nowrap;
    opacity: 0;
    transition: opacity 0.15s;
  }
  .cover:hover .cover-hint,
  .cover:focus-visible .cover-hint {
    opacity: 1;
  }
  .info {
    flex: 1;
    min-width: 320px;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  .pills {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .pill {
    padding: 5px 12px;
    border-radius: 999px;
    background: var(--surface-2);
    font-size: 13px;
    color: var(--text-2);
  }
  .pill.warn {
    color: var(--star);
  }
  h1 {
    font-size: clamp(40px, 4.4vw, 76px);
    line-height: 1;
  }
  .rename {
    display: flex;
    gap: 10px;
    max-width: 640px;
  }
  .rename .input {
    font-size: 22px;
    font-family: var(--font-display);
  }
  .actions {
    display: flex;
    gap: 12px;
    align-items: center;
  }
  .btn.big.icon {
    padding: 14px;
  }
  .fav.on {
    color: var(--star);
  }
  .menu-wrap {
    position: relative;
  }
  .split {
    display: flex;
    gap: 2px;
  }
  .split.joined > .btn:first-child {
    border-top-right-radius: 0;
    border-bottom-right-radius: 0;
  }
  .split > .btn.icon {
    border-top-left-radius: 0;
    border-bottom-left-radius: 0;
  }
  .menu {
    position: absolute;
    top: calc(100% + 8px);
    left: 0;
    z-index: 20;
    min-width: 240px;
    padding: 6px;
    border-radius: 12px;
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    box-shadow: 0 16px 40px rgba(0, 0, 0, 0.5);
    display: flex;
    flex-direction: column;
  }
  .menu button {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 12px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    text-align: left;
    white-space: nowrap;
    font-size: 14px;
  }
  .menu button:disabled {
    opacity: 0.5;
  }
  .menu button:hover {
    background: var(--surface-3);
  }
  .menu .danger {
    color: var(--danger);
  }
  .stats {
    margin: 0;
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    border-radius: 18px;
    background: var(--surface);
    border: 1px solid var(--border);
    min-width: 480px;
  }
  .stats div {
    padding: 22px 26px;
    display: flex;
    flex-direction: column-reverse;
    gap: 6px;
  }
  .stats div + div {
    border-left: 1px solid var(--border);
  }
  dt {
    font-size: 13px;
    color: var(--text-muted);
  }
  dd {
    margin: 0;
    font-family: var(--font-display);
    font-size: 30px;
    font-weight: 600;
    white-space: nowrap;
  }
  .panel {
    padding: 26px 30px;
    border-radius: 20px;
    background: var(--surface);
    border: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .panel h2 {
    font-size: 20px;
    font-weight: 600;
  }
</style>
