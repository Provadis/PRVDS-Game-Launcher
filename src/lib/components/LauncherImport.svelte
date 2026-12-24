<script lang="ts">
  import { t } from "#lib/i18n.svelte.ts";
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "#lib/api.ts";
  import { app } from "#lib/state.svelte.ts";
  import { placeholderColors } from "#lib/format.ts";
  import { platformLabel, PLATFORMS, type LauncherCandidate, type Platform } from "#lib/types.ts";
  import { tidyDesktop, tidyDesktopShortcuts } from "#lib/launchers.ts";
  import Icon from "./Icon.svelte";
  import ImportTabs from "./ImportTabs.svelte";
  import "./wizard.css";

  let candidates = $state<LauncherCandidate[]>([]);
  let selected = $state<Record<string, boolean>>({});
  let scanning = $state(true);
  let importing = $state(false);

  let unreachable = $state<string[]>([]);
  // Service of each game when scanned: correcting it must not move the card.
  let scannedAs = $state<Record<string, Platform>>({});

  const keyOf = (c: LauncherCandidate) => `${c.game.storePlatform ?? c.game.platform}:${c.game.platformId}`;

  let groups = $derived(
    PLATFORMS.map((p) => ({ platform: p.id, items: candidates.filter((c) => scannedAs[keyOf(c)] === p.id) })).filter(
      (g) => g.items.length,
    ),
  );
  let fresh = $derived(candidates.filter((c) => c.existingId === null).length);
  let count = $derived(candidates.filter((c) => selected[keyOf(c)]).length);

  async function scan() {
    scanning = true;
    try {
      const { games: found, unreachable: missing } = await api.scanLaunchers();
      scannedAs = Object.fromEntries(found.map((c) => [keyOf(c), c.game.platform]));
      candidates = found;
      unreachable = missing;
      // Preselect what isn't in the library yet.
      selected = Object.fromEntries(found.map((c) => [keyOf(c), c.existingId === null]));
    } catch (e) {
      app.error(e);
    } finally {
      scanning = false;
    }
  }

  function setGroup(p: Platform, value: boolean) {
    for (const c of candidates) if (scannedAs[keyOf(c)] === p) selected[keyOf(c)] = value;
  }

  // Games in the library keep their corrections there, on import.
  function remember(c: LauncherCandidate, platform: Platform | null, exe: string | null) {
    if (c.existingId === null) api.saveFolderChoice(c.game.platformId, platform, exe).catch((e) => app.error(e));
  }

  function setPlatform(c: LauncherCandidate, p: Platform) {
    const store = c.game.storePlatform ?? c.game.platform;
    c.game.storePlatform = store === p ? null : store;
    c.game.platform = p;
    remember(c, p, null);
  }

  const fileOf = (path: string) => path.split(/[\\/]/).pop() ?? path;
  const exeOf = (c: LauncherCandidate) => (c.game.launch.kind === "exe" ? c.game.launch.path : "");

  /** Path below the game's folder, to tell exes with the same name apart. */
  function exeLabel(c: LauncherCandidate, path: string): string {
    const dir = c.game.installDir;
    return dir && path.toLowerCase().startsWith(dir.toLowerCase()) ? path.slice(dir.length).replace(/^[\\/]+/, "") : path;
  }

  function setExe(c: LauncherCandidate, path: string) {
    if (path === exeOf(c)) return;
    if (!c.game.exes.includes(path)) c.game.exes.push(path);
    c.game.launch = { kind: "exe", path, args: "" };
    // A launcher starts another exe, which is then found through the folder.
    c.game.processExe = /launcher/i.test(fileOf(path)) ? null : fileOf(path);
    remember(c, null, path);
  }

  async function pickExe(c: LauncherCandidate) {
    try {
      const path = await open({
        multiple: false,
        defaultPath: c.game.installDir ?? undefined,
        filters: [{ name: t("Programme"), extensions: ["exe"] }],
      });
      if (typeof path === "string") setExe(c, path);
    } catch (e) {
      app.error(e);
    }
  }

  async function doImport() {
    const games = candidates.filter((c) => selected[keyOf(c)]).map((c) => $state.snapshot(c.game));
    if (!games.length) return;
    importing = true;
    try {
      const added = await api.importLauncherGames(games);
      for (const g of added) app.upsert(g);
      app.toast(t("{n} Spiele übernommen. Cover werden geladen …", { n: added.length }));
      if (tidyDesktopShortcuts()) await tidyDesktop();
      app.selectSource({ kind: "all" });
    } catch (e) {
      app.error(e);
    } finally {
      importing = false;
    }
  }

  onMount(scan);
</script>

<div class="wizard">
  <header>
    <button class="btn icon" onclick={() => (app.screen = { kind: "library" })} aria-label={t("Schließen")}>
      <Icon name="close" size={20} />
    </button>
    <div class="head">
      <h1>{t("Spiele aus Launchern einlesen")}</h1>
      <span class="muted">
        {#if scanning}{t("Launcher werden durchsucht …")}{:else}{t("{n} installierte Spiele gefunden, {fresh} davon neu", { n: candidates.length, fresh })}{/if}
      </span>
      <ImportTabs current="launchers" />
    </div>
  </header>

  <div class="body scroll">
    {#if unreachable.length}
      <div class="notice" role="status">
        <strong>{t("Diese Spiele-Ordner sind gerade nicht erreichbar:")}</strong>
        {#each unreachable as path (path)}<span class="path">{path}</span>{/each}
        <span class="muted">{t("Ist die Festplatte angeschlossen? Spiele aus diesen Ordnern bleiben in der Bibliothek.")}</span>
      </div>
    {/if}
    {#if !scanning && candidates.length === 0}
      <div class="empty">
        <h2>{t("Keine installierten Spiele gefunden")}</h2>
        <p class="muted">
          {t("Gelesen werden Steam, Epic, Ubisoft Connect, EA App, Battle.net und Riot. Ist ein Launcher installiert, aber leer, findet sich hier nichts.")}
          {t("Weitere Orte trägst du in den Einstellungen unter „Spiele-Ordner“ ein.")}
        </p>
        <div class="row">
          <button class="btn" onclick={scan}><Icon name="refresh" />{t("Erneut suchen")}</button>
          <button class="btn" onclick={() => (app.screen = { kind: "settings" })}>{t("Zu den Einstellungen")}</button>
        </div>
      </div>
    {/if}

    {#each groups as group (group.platform)}
      <section>
        <div class="section-head">
          <h2>{platformLabel(group.platform)}</h2>
          <span class="muted">{t("{n} installiert", { n: group.items.length })}</span>
          <span class="spacer"></span>
          <button class="btn" onclick={() => setGroup(group.platform, true)}>{t("Alle auswählen")}</button>
          <button class="btn" onclick={() => setGroup(group.platform, false)}>{t("Keine")}</button>
        </div>
        <div class="items">
          {#each group.items as c (keyOf(c))}
            {#if c.game.exes.length}
              <div class="found">
                {@render item(c)}
                {@render fixes(c)}
              </div>
            {:else}
              {@render item(c)}
            {/if}
          {/each}
        </div>
      </section>
    {/each}
  </div>

  <footer>
    <div class="summary">
      <strong>{t("{n} von {total} ausgewählt", { n: count, total: candidates.length })}</strong>
      <span class="muted">{t("Gestartet wird über den jeweiligen Launcher, bei Spielen aus eigenen Ordnern direkt.")} {tidyDesktopShortcuts() ? t("Passende Desktop-Verknüpfungen werden weggeräumt.") : t("Dein Desktop bleibt unverändert.")}</span>
    </div>
    <span class="spacer"></span>
    <button class="btn big" onclick={() => (app.screen = { kind: "library" })}>{t("Abbrechen")}</button>
    <button class="btn big primary" disabled={!count || importing} onclick={doImport}>
      {importing ? t("Wird übernommen …") : t("{n} übernehmen", { n: count })}
      <Icon name="arrowRight" />
    </button>
  </footer>
</div>

{#snippet item(c: LauncherCandidate)}
  {@const colors = placeholderColors(c.game.name)}
  {@const k = keyOf(c)}
  <label class="item" class:on={selected[k]}>
    <span class="thumb" style="--a: {colors[0]}; --b: {colors[1]}"></span>
    <span class="text">
      <span class="title" title={c.game.name}>{c.game.name}</span>
      <span class="file" title={c.game.installDir ?? ""}>{c.game.installDir ?? c.game.platformId}</span>
      {#if c.existingId !== null}<span class="plat">{t("Schon in der Bibliothek")}</span>{/if}
    </span>
    <input type="checkbox" bind:checked={selected[k]} />
  </label>
{/snippet}

{#snippet fixes(c: LauncherCandidate)}
  <div class="fixes">
    <label>
      <span>{t("Dienst")}</span>
      <select class="input" value={c.game.platform} onchange={(e) => setPlatform(c, e.currentTarget.value as Platform)}>
        {#each PLATFORMS as p (p.id)}<option value={p.id}>{platformLabel(p.id)}</option>{/each}
      </select>
    </label>
    <label>
      <span>{t("Startet mit")}</span>
      <select class="input" value={exeOf(c)} onchange={(e) => setExe(c, e.currentTarget.value)}>
        {#each c.game.exes as path (path)}<option value={path}>{exeLabel(c, path)}</option>{/each}
      </select>
    </label>
    <button class="btn icon" onclick={() => pickExe(c)} title={t("Andere Exe wählen")} aria-label={t("Andere Exe wählen")}><Icon name="folder" size={16} /></button>
  </div>
{/snippet}

<style>
  .notice {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 16px 20px;
    border-radius: 14px;
    border: 1px solid var(--star);
    font-size: 14px;
  }
  .path {
    font-family: ui-monospace, monospace;
    overflow-wrap: anywhere;
  }
  .row {
    display: flex;
    gap: 12px;
  }
  .found {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .fixes {
    display: flex;
    align-items: flex-end;
    gap: 8px;
  }
  .fixes label {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--text-2);
  }
  .fixes .input {
    padding: 8px 10px;
  }
</style>
