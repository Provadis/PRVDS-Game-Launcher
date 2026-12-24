<script lang="ts">
  import { t } from "#lib/i18n.svelte.ts";
  import { onMount } from "svelte";
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "#lib/api.ts";
  import { formatDate } from "#lib/format.ts";
  import { app } from "#lib/state.svelte.ts";
  import type { ArtHistory, ArtKind, ArtOption, ArtVersion, Game } from "#lib/types.ts";
  import Icon from "./Icon.svelte";

  let { game, kind, onclose }: { game: Game; kind: ArtKind; onclose: () => void } = $props();

  let options = $state<ArtOption[]>([]);
  let history = $state<ArtHistory>({ current: null, previous: [] });
  let loading = $state(true);
  let applying = $state<string | null>(null);

  onMount(async () => {
    // Local, so it is there long before the search results.
    api.artHistory(game.id, kind).then((h) => (history = h)).catch((e) => app.error(e));
    try {
      options = await api.artOptions(game.id, kind);
    } catch (e) {
      app.error(e);
    } finally {
      loading = false;
    }
  });

  function sourceLabel(source: string | null): string {
    if (source === "own") return t("Eigenes Bild");
    return source ?? t("Unbekannte Quelle");
  }

  async function restore(v: ArtVersion) {
    applying = v.path;
    try {
      app.upsert(await api.restoreArt(game.id, v.id));
      onclose();
    } catch (e) {
      app.error(e);
    } finally {
      applying = null;
    }
  }

  async function setAuto(auto: boolean) {
    if (!history.current) return;
    history.current.chosen = !auto;
    try {
      await api.setArtAuto(game.id, kind, auto);
    } catch (e) {
      history.current.chosen = auto;
      app.error(e);
    }
  }

  async function pick(o: ArtOption) {
    applying = o.url;
    try {
      app.upsert(await api.setArtFromUrl(game.id, kind, o.url, o.source));
      onclose();
    } catch (e) {
      app.error(e);
    } finally {
      applying = null;
    }
  }

  async function pickFile() {
    const path = await open({ multiple: false, filters: [{ name: t("Bilder"), extensions: ["png", "jpg", "jpeg", "webp"] }] });
    if (typeof path !== "string") return;
    try {
      app.upsert(await api.setArtFromFile(game.id, kind, path));
      onclose();
    } catch (e) {
      app.error(e);
    }
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />

<div class="backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="art-title">
    <header>
      <h2 id="art-title">{t(kind === "cover" ? "Cover für {name}" : "Hintergrundbild für {name}", { name: game.name })}</h2>
      {#if history.current}
        <label class="auto" title={t("Übernimmt neue Bilder aus dem Store. Aus: Dieses Bild bleibt.")}>
          <input type="checkbox" checked={!history.current.chosen} onchange={(e) => setAuto(e.currentTarget.checked)} />
          <span>{t("Automatisch aktualisieren")}</span>
        </label>
      {/if}
      <button class="btn" onclick={pickFile}><Icon name="folder" size={16} />{t("Eigenes Bild")}</button>
      <button class="btn icon" onclick={onclose} aria-label={t("Schließen")}><Icon name="close" /></button>
    </header>
    <div class="body scroll">
      {#if history.previous.length}
        <h3>{t("Frühere Bilder")}</h3>
        <div class="previous scroll" class:hero={kind === "hero"}>
          {#each history.previous as v (v.id)}
            {@const source = sourceLabel(v.source)}
            {@const date = formatDate(v.replacedAt ?? 0)}
            <button
              class="opt"
              onclick={() => restore(v)}
              disabled={!!applying}
              aria-label={t("Früheres Bild wiederherstellen ({source}, bis {date})", { source, date })}
            >
              <img src={convertFileSrc(v.path)} alt="" />
              <span class="src">{source}<br />{t("bis {date}", { date })}</span>
            </button>
          {/each}
        </div>
        <h3>{t("Verfügbare Bilder")}</h3>
      {/if}
      {#if loading}
        <p class="muted">{t("Suche nach Bildern …")}</p>
      {:else if options.length === 0}
        <div class="empty">
          <p>{t("Keine Bilder gefunden.")}</p>
          <p class="muted">
            {t("Für mehr Treffer trag in den Einstellungen einen SteamGridDB-Key ein, oder wähle ein eigenes Bild. Du kannst ein Bild auch direkt auf das Cover ziehen.")}
          </p>
          <button class="btn" onclick={() => { onclose(); app.screen = { kind: "settings" }; }}>{t("Zu den Einstellungen")}</button>
        </div>
      {:else}
        <div class="grid" class:hero={kind === "hero"}>
          {#each options as o (o.url)}
            <button class="opt" onclick={() => pick(o)} disabled={!!applying} aria-label={t("Bild von {source} wählen", { source: o.source })}>
              <img src={o.thumb} alt="" loading="lazy" />
              <span class="src">{applying === o.url ? t("Wird geladen …") : o.source}</span>
            </button>
          {/each}
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 50;
    background: rgba(5, 6, 8, 0.7);
    display: grid;
    place-items: center;
    padding: 32px;
  }
  .dialog {
    width: min(1200px, 100%);
    max-height: 100%;
    display: flex;
    flex-direction: column;
    border-radius: 20px;
    background: var(--bg-raised);
    border: 1px solid var(--border-strong);
    box-shadow: 0 30px 80px rgba(0, 0, 0, 0.6);
    overflow: hidden;
  }
  header {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 20px 24px;
    border-bottom: 1px solid var(--border);
  }
  header h2 {
    flex: 1;
    font-size: 22px;
  }
  .body {
    padding: 24px;
  }
  h3 {
    margin: 0 0 12px;
    font-size: 15px;
    font-weight: 600;
  }
  .auto {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 14px;
    color: var(--text-2);
  }
  /* One row, so the search results stay in view. */
  .previous {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 140px;
    gap: 12px;
    overflow-x: auto;
    padding-bottom: 10px;
    margin-bottom: 22px;
  }
  .previous.hero {
    grid-auto-columns: 280px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(160px, 1fr));
    gap: 16px;
  }
  .grid.hero {
    grid-template-columns: repeat(auto-fill, minmax(320px, 1fr));
  }
  .opt {
    position: relative;
    padding: 0;
    border: 2px solid transparent;
    border-radius: 12px;
    overflow: hidden;
    background: var(--surface);
    aspect-ratio: 2 / 3;
  }
  .hero .opt {
    aspect-ratio: 96 / 31;
  }
  .opt:hover,
  .opt:focus-visible {
    border-color: var(--accent);
  }
  .opt img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .src {
    position: absolute;
    left: 8px;
    bottom: 8px;
    padding: 3px 8px;
    text-align: left;
    border-radius: 6px;
    background: rgba(10, 11, 14, 0.8);
    font-size: 11px;
    font-weight: 600;
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
  }
  .empty p {
    margin: 0;
    max-width: 640px;
    line-height: 1.5;
  }
</style>
