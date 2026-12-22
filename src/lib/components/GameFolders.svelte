<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "$lib/api";
  import { app } from "$lib/state.svelte";
  import { t } from "$lib/i18n.svelte";
  import { PLATFORMS, platformLabel, type GameFolder, type Platform } from "$lib/types";
  import Icon from "./Icon.svelte";

  let folders = $state<GameFolder[]>([]);
  let loading = $state(true);

  async function load() {
    loading = true;
    try {
      folders = await api.listGameFolders();
    } catch (e) {
      app.error(e);
    } finally {
      loading = false;
    }
  }

  async function add() {
    try {
      const path = await open({ directory: true, multiple: false, title: t("Spiele-Ordner wählen") });
      if (typeof path !== "string") return;
      await api.addGameFolder(path);
      await load();
    } catch (e) {
      app.error(t(String(e)));
    }
  }

  async function remove(f: GameFolder) {
    if (!confirm(t("Ordner „{path}“ von der Liste nehmen? Spiele und Dateien bleiben, wo sie sind.", { path: f.path }))) return;
    try {
      await api.removeGameFolder(f.id);
      folders = folders.filter((x) => x.id !== f.id);
    } catch (e) {
      app.error(e);
    }
  }

  async function setPlatform(f: GameFolder, platform: Platform | null) {
    const before = f.platform;
    f.platform = platform;
    try {
      const changed = await api.setGameFolderPlatform(f.id, platform);
      for (const g of changed) app.upsert(g);
      if (changed.length) {
        const n = changed.length;
        app.toast(n === 1 ? t("Dienst bei „{name}“ geändert", { name: changed[0].name }) : t("Dienst bei {n} Spielen in der Bibliothek geändert", { n }));
      }
    } catch (e) {
      f.platform = before;
      app.error(t(String(e)));
    }
  }

  function automatic(f: GameFolder): string {
    const found = f.detected.map((d) => platformLabel(d.platform)).join(", ");
    return found ? t("Automatisch ({found})", { found }) : t("Automatisch");
  }

  function summary(f: GameFolder): string {
    if (!f.detected.length) return t("Keine Spiele erkannt");
    return f.detected.map((d) => `${platformLabel(d.platform)}: ${d.games === 1 ? t("1 Spiel") : t("{n} Spiele", { n: d.games })}`).join(" · ");
  }

  onMount(load);
</script>

<section class="panel" aria-busy={loading}>
  <h2>{t("Spiele-Ordner")}</h2>
  <p class="muted">
    {t("Orte, an denen zusätzlich nach Spielen gesucht wird, auch nach solchen ohne Launcher. Der Dienst wird pro Spiel erkannt. Stimmt er nicht, kannst du ihn hier für den ganzen Ordner ändern oder später beim einzelnen Spiel.")}
  </p>
  {#if folders.length}
    <ul>
      {#each folders as f (f.id)}
        <li>
          <Icon name="folder" size={20} />
          <div class="text">
            <span class="path">{f.path}</span>
            {#if f.available}
              <span class="muted">{summary(f)}</span>
            {:else}
              <span class="offline">{t("Nicht erreichbar. Ist das Laufwerk angeschlossen? Die Spiele daraus bleiben in der Bibliothek.")}</span>
            {/if}
          </div>
          <select
            class="input"
            aria-label={t("Dienst für {path}", { path: f.path })}
            value={f.platform ?? ""}
            onchange={(e) => setPlatform(f, (e.currentTarget.value || null) as Platform | null)}>
            <option value="">{automatic(f)}</option>
            {#each PLATFORMS as p (p.id)}<option value={p.id}>{t(p.label)}</option>{/each}
          </select>
          <button class="btn icon" onclick={() => remove(f)} aria-label={t("{name} entfernen", { name: f.path })} title={t("Entfernen")}><Icon name="trash" size={16} /></button>
        </li>
      {/each}
    </ul>
  {/if}
  <div class="row">
    <button class="btn" onclick={add} disabled={loading}><Icon name="plus" size={16} />{t("Ordner hinzufügen")}</button>
    {#if folders.length}
      <button class="btn" onclick={load} disabled={loading}><Icon name="refresh" size={16} />{loading ? t("Sucht …") : t("Erneut suchen")}</button>
      <button class="btn primary" onclick={() => (app.screen = { kind: "import", from: "launchers" })}><Icon name="layers" size={16} />{t("Gefundene Spiele übernehmen")}</button>
    {/if}
  </div>
</section>

<style>
  .panel {
    padding: 28px 32px;
    border-radius: 20px;
    background: var(--surface);
    border: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  h2 {
    font-size: 21px;
    font-weight: 600;
  }
  p {
    margin: 0;
    line-height: 1.55;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 14px;
    flex-wrap: wrap;
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: 12px;
  }
  .text {
    flex: 1;
    min-width: 260px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 13px;
  }
  .path {
    font-family: ui-monospace, monospace;
    font-size: 14px;
    overflow-wrap: anywhere;
  }
  .offline {
    color: var(--star);
  }
  select {
    width: 240px;
  }
  .row {
    display: flex;
    gap: 12px;
    flex-wrap: wrap;
  }
</style>
