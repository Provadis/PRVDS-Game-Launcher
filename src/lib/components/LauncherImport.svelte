<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { onMount } from "svelte";
  import { api } from "$lib/api";
  import { app } from "$lib/state.svelte";
  import { placeholderColors } from "$lib/format";
  import { PLATFORMS, platformLabel, type FolderChoice, type LauncherCandidate, type Platform } from "$lib/types";
  import { tidyDesktop, tidyDesktopShortcuts } from "$lib/launchers";
  import Icon from "./Icon.svelte";
  import ImportTabs from "./ImportTabs.svelte";
  import "./wizard.css";

  let candidates = $state<LauncherCandidate[]>([]);
  let offline = $state<string[]>([]);
  let selected = $state<Record<string, boolean>>({});
  let scanning = $state(true);
  let importing = $state(false);

  // Not the platform of folder games: it can be corrected right here.
  const keyOf = (c: LauncherCandidate) =>
    c.folder ? `dir:${c.folder.detected.installDir}` : `${c.game.platform}:${c.game.platformId || c.game.installDir}`;

  let groups = $derived(
    PLATFORMS.map((p) => ({ platform: p.id, items: candidates.filter((c) => c.game.platform === p.id) })).filter(
      (g) => g.items.length,
    ),
  );
  let fresh = $derived(candidates.filter((c) => c.existingId === null).length);
  let count = $derived(candidates.filter((c) => selected[keyOf(c)]).length);

  async function scan() {
    scanning = true;
    try {
      const found = await api.scanLaunchers();
      candidates = found.games;
      offline = found.offline;
      // Preselect what isn't in the library yet.
      selected = Object.fromEntries(found.games.map((c) => [keyOf(c), c.existingId === null]));
    } catch (e) {
      app.error(e);
    } finally {
      scanning = false;
    }
  }

  async function correct(c: LauncherCandidate, change: Partial<FolderChoice>) {
    if (!c.folder) return;
    const choice = { ...$state.snapshot(c.folder.choice), ...change };
    try {
      c.game = await api.setFolderChoice($state.snapshot(c.folder), choice);
      c.folder.choice = choice;
    } catch (e) {
      app.error(e);
    }
  }

  /** Path of an exe within its game's folder. */
  const within = (dir: string | null, exe: string) => (dir && exe.startsWith(dir) ? exe.slice(dir.length + 1) : exe);

  /** What starts without a correction of the exe. */
  function suggested(c: LauncherCandidate): string {
    const f = c.folder!;
    const launch = f.detected.launch;
    const own = c.game.platform === f.detected.platform;
    if (own && (launch.kind === "url" || launch.args)) return t("Start über {launcher}", { launcher: platformLabel(c.game.platform) });
    const exe = launch.kind === "exe" ? launch.path : f.exes[0];
    return t("Vorschlag: {exe}", { exe: within(f.detected.installDir, exe) });
  }

  function setGroup(p: Platform, value: boolean) {
    for (const c of candidates) if (c.game.platform === p) selected[keyOf(c)] = value;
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
    {#each offline as path (path)}
      <p class="notice">{t("Der Ordner „{path}“ ist nicht erreichbar und wurde übersprungen. Ist das Laufwerk angeschlossen?", { path })}</p>
    {/each}
    {#if !scanning && candidates.length === 0}
      <div class="empty">
        <h2>{t("Keine installierten Spiele gefunden")}</h2>
        <p class="muted">
          {t("Gelesen werden Steam, Epic, Ubisoft Connect, EA App, Battle.net und Riot. Ist ein Launcher installiert, aber leer, findet sich hier nichts. Weitere Orte kannst du in den Einstellungen unter „Spiele-Ordner“ angeben.")}
        </p>
        <button class="btn" onclick={scan}><Icon name="refresh" />{t("Erneut suchen")}</button>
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
            {@render item(c)}
          {/each}
        </div>
      </section>
    {/each}
  </div>

  <footer>
    <div class="summary">
      <strong>{t("{n} von {total} ausgewählt", { n: count, total: candidates.length })}</strong>
      <span class="muted">{t("Gestartet wird über den jeweiligen Launcher, Spiele ohne Launcher direkt.")} {tidyDesktopShortcuts() ? t("Passende Desktop-Verknüpfungen werden weggeräumt.") : t("Dein Desktop bleibt unverändert.")}</span>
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
  <div class="cell">
  <label class="item" class:on={selected[k]}>
    <span class="thumb" style="--a: {colors[0]}; --b: {colors[1]}"></span>
    <span class="text">
      <span class="title" title={c.game.name}>{c.game.name}</span>
      <span class="file" title={c.game.installDir ?? ""}>{c.game.installDir ?? c.game.platformId}</span>
      {#if c.existingId !== null}<span class="plat">{t("Schon in der Bibliothek")}</span>{/if}
    </span>
    <input type="checkbox" bind:checked={selected[k]} />
  </label>
  {#if c.folder && c.existingId === null}
    {@const f = c.folder}
    <div class="fix">
      <select
        class="input"
        aria-label={t("Dienst für {path}", { path: c.game.name })}
        value={c.game.platform}
        onchange={(e) => correct(c, { platform: e.currentTarget.value as Platform })}>
        {#each PLATFORMS as p (p.id)}<option value={p.id}>{t(p.label)}</option>{/each}
      </select>
      {#if f.exes.length}
        <select
          class="input"
          aria-label={t("Startdatei für {name}", { name: c.game.name })}
          title={c.game.launch.kind === "exe" ? c.game.launch.path : c.game.launch.url}
          value={f.choice.exe ?? ""}
          onchange={(e) => correct(c, { exe: e.currentTarget.value || null })}>
          <option value="">{suggested(c)}</option>
          {#each f.exes as exe (exe)}<option value={exe}>{within(f.detected.installDir, exe)}</option>{/each}
          {#if f.choice.exe && !f.exes.includes(f.choice.exe)}<option value={f.choice.exe}>{f.choice.exe}</option>{/if}
        </select>
      {/if}
    </div>
  {/if}
  </div>
{/snippet}

<style>
  .cell {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .fix {
    display: flex;
    gap: 6px;
  }
  .fix select {
    flex: 1;
    min-width: 0;
    padding: 6px 8px;
    font-size: 12px;
  }
  .notice {
    margin: 0;
    padding: 12px 16px;
    border-radius: 12px;
    border: 1px solid var(--border-strong);
    color: var(--star);
    overflow-wrap: anywhere;
  }
</style>
