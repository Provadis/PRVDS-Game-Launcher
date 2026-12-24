<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "#lib/api.ts";
  import { app } from "#lib/state.svelte.ts";
  import { t } from "#lib/i18n.svelte.ts";
  import { platformLabel, PLATFORMS, type FolderStatus, type Platform } from "#lib/types.ts";
  import Icon from "./Icon.svelte";

  let folders = $state<FolderStatus[]>([]);
  let scanning = $state(true);
  // A slow scan must not overwrite the result of a later one.
  let run = 0;

  async function load() {
    const mine = ++run;
    scanning = true;
    try {
      const found = await api.listGameFolders();
      if (mine === run) folders = found;
    } catch (e) {
      app.error(e);
    } finally {
      if (mine === run) scanning = false;
    }
  }

  async function add() {
    try {
      const paths = await open({ directory: true, multiple: true });
      if (!paths?.length) return;
      await api.addGameFolders(paths);
    } catch (e) {
      app.error(e);
    }
    await load();
  }

  async function remove(f: FolderStatus) {
    try {
      await api.removeGameFolder(f.id);
    } catch (e) {
      app.error(e);
    }
    await load();
  }

  async function change(f: FolderStatus, value: string) {
    try {
      for (const g of await api.setFolderPlatform(f.id, (value || null) as Platform | null)) app.upsert(g);
    } catch (e) {
      app.error(e);
    }
    await load();
  }

  function status(f: FolderStatus): string {
    if (f.games === 0) return t("Keine Spiele gefunden");
    return f.games === 1 ? t("1 Spiel gefunden") : t("{n} Spiele gefunden", { n: f.games });
  }

  const detected = (f: FolderStatus) =>
    f.detected.length ? t("Automatisch ({name})", { name: f.detected.map(platformLabel).join(", ") }) : t("Automatisch");

  onMount(load);
</script>

<section class="panel">
  <h2>{t("Spiele-Ordner")}</h2>
  <p class="muted">
    {t("Füge Ordner hinzu, in denen Spiele liegen, die kein Launcher kennt, zum Beispiel auf einer zweiten Festplatte. Der Dienst wird automatisch erkannt. Stimmt er nicht, kannst du ihn hier für den ganzen Ordner ändern, für einzelne Spiele beim Einlesen oder in den Spieldetails.")}
  </p>
  {#if folders.length}
    <ul>
      {#each folders as f (f.id)}
        <li>
          <Icon name="folder" size={20} />
          <div class="text">
            <span class="path">{f.path}</span>
            {#if f.reachable}
              <span class="muted">{status(f)}</span>
            {:else}
              <span class="warn">{t("Nicht erreichbar. Ist die Festplatte angeschlossen? Spiele aus diesem Ordner bleiben in der Bibliothek.")}</span>
            {/if}
          </div>
          <select class="input" value={f.platform ?? ""} onchange={(e) => change(f, e.currentTarget.value)} aria-label={t("Dienst für {path}", { path: f.path })}>
            <option value="">{detected(f)}</option>
            {#each PLATFORMS as p (p.id)}
              <option value={p.id}>{platformLabel(p.id)}</option>
            {/each}
          </select>
          <button class="btn icon" onclick={() => remove(f)} title={t("Ordner entfernen")} aria-label={t("{name} entfernen", { name: f.path })}><Icon name="trash" size={16} /></button>
        </li>
      {/each}
    </ul>
  {/if}
  <div class="row">
    <button class="btn" onclick={add}><Icon name="plus" size={16} />{t("Ordner hinzufügen")}</button>
    {#if folders.length}
      <button class="btn" onclick={load} disabled={scanning}><Icon name="refresh" size={16} />{scanning ? t("Sucht …") : t("Erneut suchen")}</button>
      <button class="btn" onclick={() => (app.screen = { kind: "import", from: "launchers" })}><Icon name="layers" size={16} />{t("Spiele einlesen")}</button>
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
    padding: 12px 14px;
    border-radius: 12px;
    border: 1px solid var(--border);
  }
  .text {
    flex: 1;
    min-width: 0;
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
  .warn {
    color: var(--star);
  }
  select {
    width: 220px;
    flex-shrink: 0;
  }
  .row {
    display: flex;
    gap: 12px;
    flex-wrap: wrap;
  }
</style>
