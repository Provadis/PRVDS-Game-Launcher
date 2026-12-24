<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { app } from "#lib/state.svelte.ts";
  import type { KeyCheck, KeyChecks, Settings, UpdateChannel, UpdateCheck } from "#lib/types.ts";
  import { autoCheckUpdates, setAutoCheckUpdates, setUpdateChannel, updateChannel } from "#lib/updates.ts";
  import { setSyncLaunchersOnStart, setTidyDesktopShortcuts, syncLaunchersOnStart, tidyDesktop, tidyDesktopShortcuts } from "#lib/launchers.ts";
  import { autoUpdateArt, setAutoUpdateArt } from "#lib/artwork.ts";
  import { boardAuraOn, setBoardAura } from "#lib/aura.ts";
  import { readPref, writePref } from "#lib/prefs.ts";
  import { appearance } from "#lib/theme.svelte.ts";
  import { errorText } from "#lib/errors.ts";
  import { i18n, setLang, t } from "#lib/i18n.svelte.ts";
  import GameFolders from "./GameFolders.svelte";
  import Appearance from "./Appearance.svelte";
  import Backups from "./Backups.svelte";
  import { suggestions as daily } from "#lib/suggestions.svelte.ts";
  import Icon from "./Icon.svelte";
  import KeyInput from "./KeyInput.svelte";

  let settings = $state<Settings | null>(null);
  // Null keeps the stored key, an empty text removes it.
  let sgdb = $state<string | null>(null);
  let igdbId = $state<string | null>(null);
  let igdbSecret = $state<string | null>(null);
  let checks = $state<KeyChecks | null>(null);
  let saving = $state(false);
  let restoring = $state(false);
  let channel = $state<UpdateChannel>(updateChannel());
  let autoCheck = $state(autoCheckUpdates());
  let checking = $state(false);
  let installing = $state(false);
  let check = $state<UpdateCheck | null>(null);

  onMount(async () => {
    try {
      settings = await api.getSettings();
    } catch (e) {
      app.error(e);
    }
  });

  async function save(e: SubmitEvent) {
    e.preventDefault();
    saving = true;
    try {
      checks = await api.saveKeys({ steamgriddb: sgdb, igdbClientId: igdbId, igdbClientSecret: igdbSecret });
      sgdb = igdbId = igdbSecret = null;
      settings = await api.getSettings();
      app.toast(t("API-Keys gespeichert"));
    } catch (err) {
      app.error(err);
    } finally {
      saving = false;
    }
  }

  function checkText(check: KeyCheck): string {
    switch (check) {
      case "valid":
        return t("Key funktioniert");
      case "invalid":
        return t("Key ungültig. Bitte prüfen und neu eintragen.");
      case "incomplete":
        return t("Client-ID und Client-Secret werden beide gebraucht.");
      case "unreachable":
        return t("Dienst nicht erreichbar. Der Key ist gespeichert, aber nicht geprüft.");
    }
  }

  async function refetchMissing() {
    const missing = app.games.filter((g) => !g.coverPath || !g.genre);
    if (!missing.length) {
      app.toast(t("Alle Spiele haben schon Cover und Metadaten"));
      return;
    }
    app.toast(t("Lade Cover und Metadaten für {n} Spiele …", { n: missing.length }));
    for (const g of missing) {
      try {
        app.upsert(await api.refreshMetadata(g.id));
      } catch (e) {
        app.error(e);
      }
    }
    app.toast(t("Fertig"));
  }

  let reloading = $state(false);

  async function reloadAllArt() {
    if (
      !confirm(
        t("Cover und Titelbilder aller Spiele neu laden? Offizielle Store-Bilder haben Vorrang. Selbst gewählte Bilder werden dabei ersetzt, bleiben aber unter „Frühere Bilder“ erhalten."),
      )
    )
      return;
    reloading = true;
    app.toast(t("Lade Bilder für {n} Spiele neu …", { n: app.games.length }));
    let failed = 0;
    for (const g of app.games) {
      try {
        app.upsert(await api.reloadArt(g.id));
      } catch {
        failed++;
      }
    }
    reloading = false;
    app.toast(failed ? t("Fertig, {n} Spiele ohne neue Bilder", { n: failed }) : t("Fertig"));
  }

  async function checkNow() {
    checking = true;
    try {
      check = await api.checkUpdate(channel);
    } catch (e) {
      check = null;
      app.error(t("Update-Prüfung fehlgeschlagen: {error}", { error: errorText(e) }));
    } finally {
      checking = false;
    }
  }

  async function install() {
    installing = true;
    try {
      // On Windows the installer closes the app and starts the new version.
      await api.installUpdate();
    } catch (e) {
      app.error(t("Update fehlgeschlagen: {error}", { error: errorText(e) }));
      installing = false;
    }
  }

  function changeChannel(c: UpdateChannel) {
    channel = c;
    setUpdateChannel(c);
    check = null;
  }

  async function restoreAll() {
    if (!confirm(t("Wirklich ALLE Verknüpfungen zurück auf den Desktop legen? Desktop-Spiele verschwinden dabei aus der Bibliothek. Importierst du sie wieder, sind Spielzeit, Bookmarks und Plätze auf Boards wieder da."))) return;
    restoring = true;
    app.progress = null;
    // Otherwise the next start would tidy the launcher shortcuts away again.
    tidy = false;
    setTidyDesktopShortcuts(false);
    try {
      const r = await api.restoreAll();
      await app.load();
      app.toast(t("{n} Verknüpfungen zurück auf den Desktop gelegt", { n: r.restored }));
      if (r.failed.length) app.toast(t("{n} fehlgeschlagen: {error}", { n: r.failed.length, error: errorText(r.failed[0].error) }), "error");
    } catch (e) {
      app.error(e);
    } finally {
      restoring = false;
    }
  }
  let syncLaunchers = $state(syncLaunchersOnStart());
  let tidy = $state(tidyDesktopShortcuts());
  let autoArt = $state(autoUpdateArt());
  let aura = $state(boardAuraOn());

  let closeToTray = $state(readPref("closeToTray") !== "false");
  let suggestions = $state(readPref("suggestions") !== "false");
  let autostart = $state(false);
  let verbose = $state(false);

  onMount(async () => {
    try {
      autostart = await api.getAutostart();
      verbose = await api.isLogVerbose();
    } catch (e) {
      app.error(e);
    }
  });

  async function changeAutostart() {
    try {
      await api.setAutostart(autostart);
    } catch (e) {
      autostart = !autostart;
      app.error(e);
    }
  }

  /** The settings may have changed with a restored backup. */
  function reread() {
    channel = updateChannel();
    autoCheck = autoCheckUpdates();
    syncLaunchers = syncLaunchersOnStart();
    tidy = tidyDesktopShortcuts();
    autoArt = autoUpdateArt();
    aura = boardAuraOn();
    closeToTray = readPref("closeToTray") !== "false";
    suggestions = readPref("suggestions") !== "false";
    daily.forget();
    appearance.reload();
  }
  let tidying = $state(false);

  async function changeTidy() {
    setTidyDesktopShortcuts(tidy);
    if (!tidy) return;
    tidying = true;
    const n = await tidyDesktop(true);
    tidying = false;
    app.toast(n ? t("{n} Desktop-Verknüpfungen weggeräumt. Positionen sind gemerkt.", { n }) : t("Keine passenden Desktop-Verknüpfungen gefunden."));
  }
</script>

<main class="scroll">
  <h1>{t("Einstellungen")}</h1>

  <section class="panel">
    <h2>{t("Sprache")}</h2>
    <div class="channels" role="radiogroup" aria-label={t("Sprache")}>
      <button class="chip" class:active={i18n.lang === "de"} role="radio" aria-checked={i18n.lang === "de"} onclick={() => setLang("de")}>Deutsch</button>
      <button class="chip" class:active={i18n.lang === "en"} role="radio" aria-checked={i18n.lang === "en"} onclick={() => setLang("en")}>English</button>
    </div>
  </section>

  <Appearance />

  <section class="panel">
    <h2>{t("Fenster und Start")}</h2>
    <label class="check">
      <input type="checkbox" bind:checked={closeToTray} onchange={() => writePref("closeToTray", String(closeToTray))} />
      <span>{t("Beim Schließen im Tray weiterlaufen")}</span>
    </label>
    <p class="muted small">{t("Nur solange der Launcher läuft, zählt er deine Spielzeit. Ganz beenden kannst du ihn über das Symbol neben der Uhr.")}</p>
    <label class="check">
      <input type="checkbox" bind:checked={autostart} onchange={changeAutostart} />
      <span>{t("Mit Windows starten, ohne Fenster im Tray")}</span>
    </label>
  </section>

  <form class="panel" onsubmit={save}>
    <h2>{t("Cover und Metadaten")}</h2>
    <p class="muted">
      {t("Ohne Key gibt es die offiziellen Store-Bilder: von Steam, von Epic (aus dem installierten Epic Launcher) und für Spiele anderer Launcher, die es auch auf Steam gibt. Für den Rest liefert IGDB die offizielle Box-Art samt Genre, Entwickler und Erscheinungsjahr, SteamGridDB springt ein, wo sonst nichts gefunden wird. Die Keys werden in der Windows-Anmeldeinformationsverwaltung gespeichert.")}
    </p>
    {#if settings}
      <KeyInput label={t("SteamGridDB API-Key")} stored={settings.keys.steamgriddb} bind:value={sgdb} placeholder={t("Key von {site}", { site: "steamgriddb.com/profile/preferences/api" })} />
      <div class="two">
        <KeyInput label={t("IGDB Client-ID (Twitch)")} stored={settings.keys.igdbClientId} bind:value={igdbId} placeholder={t("aus {site}", { site: "dev.twitch.tv/console" })} />
        <KeyInput label={t("IGDB Client-Secret")} stored={settings.keys.igdbClientSecret} bind:value={igdbSecret} />
      </div>
    {/if}
    {#if checks?.steamgriddb || checks?.igdb}
      <ul class="checks" role="status">
        {#each [["SteamGridDB", checks.steamgriddb], ["IGDB", checks.igdb]] as const as [service, check] (service)}
          {#if check}<li class:bad={check !== "valid"}>{service}: {checkText(check)}</li>{/if}
        {/each}
      </ul>
    {/if}
    <label class="check">
      <input type="checkbox" bind:checked={autoArt} onchange={() => setAutoUpdateArt(autoArt)} />
      <span>{t("Neue Cover aus den Stores automatisch übernehmen")}</span>
    </label>
    <p class="muted small">
      {t("Prüft jedes Spiel einmal am Tag. Selbst gewählte Bilder bleiben, ersetzte findest du in der Bildauswahl des Spiels.")}
    </p>
    <div class="row">
      <button class="btn primary" type="submit" disabled={saving}>{saving ? t("Speichert …") : t("Speichern")}</button>
      <button class="btn" type="button" onclick={refetchMissing}><Icon name="refresh" size={16} />{t("Fehlende Cover und Infos laden")}</button>
      <button class="btn" type="button" onclick={reloadAllArt} disabled={reloading}><Icon name="image" size={16} />{reloading ? t("Lädt …") : t("Alle Cover neu laden")}</button>
    </div>
  </form>

  <section class="panel">
    <h2>{t("Updates")}</h2>
    <p class="muted">
      {t("„Stabil“ bekommt nur fertige Versionen. „Dev“ bekommt zusätzlich jeden Entwicklungsstand, kann aber Fehler haben. Updates sind signiert, die App installiert nur Pakete von uns.")}
    </p>
    <div class="channels" role="radiogroup" aria-label={t("Update-Kanal")}>
      <button class="chip" class:active={channel === "stable"} role="radio" aria-checked={channel === "stable"} onclick={() => changeChannel("stable")}>{t("Stabil")}</button>
      <button class="chip" class:active={channel === "dev"} role="radio" aria-checked={channel === "dev"} onclick={() => changeChannel("dev")}>Dev</button>
    </div>
    <label class="check">
      <input type="checkbox" bind:checked={autoCheck} onchange={() => setAutoCheckUpdates(autoCheck)} />
      <span>{t("Beim Start nach Updates suchen")}</span>
    </label>
    <div class="row">
      <button class="btn" onclick={checkNow} disabled={checking || installing}><Icon name="refresh" size={16} />{checking ? t("Sucht …") : t("Jetzt nach Updates suchen")}</button>
      {#if check?.update}
        <button class="btn primary" onclick={install} disabled={installing}>{installing ? t("Wird installiert …") : t("Version {version} installieren", { version: check.update.version })}</button>
      {/if}
    </div>
    {#if check && !check.enabled}
      <p class="muted">{t("Diese Version wurde ohne Update-Schlüssel gebaut (z. B. lokal). Updates sind hier ausgeschaltet.")}</p>
    {:else if check && !check.update}
      <p class="muted">{t("Du bist auf dem neuesten Stand")}{settings ? ` (${settings.version})` : ""}.</p>
    {:else if check?.update?.notes}
      <p class="notes">{check.update.notes}</p>
    {/if}
  </section>

  <section class="panel">
    <h2>{t("Vorschläge")}</h2>
    <label class="check">
      <input type="checkbox" bind:checked={suggestions} onchange={() => writePref("suggestions", suggestions ? null : "false")} />
      <span>{t("Oben auf „Alle Spiele“ Spiele vorschlagen")}</span>
    </label>
    <p class="muted small">{t("Ausgeschaltet steht dort nur das zuletzt gespielte Spiel.")}</p>
  </section>

  <section class="panel">
    <h2>{t("Boards")}</h2>
    <label class="check">
      <input type="checkbox" bind:checked={aura} onchange={() => setBoardAura(aura)} />
      <span>{t("Felder in den Farben ihrer Cover einfärben")}</span>
    </label>
  </section>

  <section class="panel">
    <h2>{t("Launcher")}</h2>
    <p class="muted">
      {t("Liest installierte Spiele aus Steam, Epic, Ubisoft Connect, EA App, Battle.net und Riot. Deinstallierte Spiele bleiben mit Spielzeit in der Bibliothek und werden als „Nicht installiert“ markiert.")}
    </p>
    <label class="check">
      <input type="checkbox" bind:checked={syncLaunchers} onchange={() => setSyncLaunchersOnStart(syncLaunchers)} />
      <span>{t("Beim Start nach neuen und deinstallierten Spielen suchen")}</span>
    </label>
    <label class="check">
      <input type="checkbox" bind:checked={tidy} onchange={changeTidy} disabled={tidying} />
      <span>{t("Desktop-Verknüpfungen importierter Spiele entfernen")}</span>
    </label>
    <p class="muted small">
      {t("Verknüpfungen von Spielen aus den Launchern wandern wie beim Desktop-Import in den App-Ordner, inklusive Position. „Alle zurück auf den Desktop“ legt sie wieder an ihren alten Platz.")}
    </p>
    <div class="row">
      <button class="btn" onclick={() => (app.screen = { kind: "import", from: "launchers" })}><Icon name="layers" size={16} />{t("Spiele aus Launchern einlesen")}</button>
    </div>
  </section>

  <GameFolders />

  <Backups onrestored={reread} />

  <section class="panel">
    <h2>{t("Speicherort")}</h2>
    {#if settings}
      <dl>
        <dt>{t("Datenordner")}</dt>
        <dd>{settings.dataDir}</dd>
        <dt>{t("Verschobene Verknüpfungen")}</dt>
        <dd>{settings.shortcutsDir}</dd>
        <dt>{t("Desktop")}</dt>
        <dd>{settings.desktopDirs.join(", ")}</dd>
      </dl>
    {/if}
    <div class="row">
      <button class="btn" onclick={() => api.openDataFolder().catch((e) => app.error(e))}><Icon name="folder" size={16} />{t("Ordner öffnen")}</button>
      <button class="btn" onclick={() => api.openLogs().catch((e) => app.error(e))}><Icon name="list" size={16} />{t("Logs öffnen")}</button>
    </div>
    <label class="check">
      <input type="checkbox" bind:checked={verbose} onchange={() => api.setLogVerbose(verbose).catch((e) => app.error(e))} />
      <span>{t("Ausführliches Log bis zum nächsten Start")}</span>
    </label>
    <p class="muted small">{t("Das Log hilft bei der Fehlersuche. Es bleibt auf diesem PC, wird höchstens 3 MB groß und enthält keine Keys.")}</p>
  </section>

  <section class="panel">
    <h2>{t("Alles rückgängig machen")}</h2>
    <p class="muted">{t("Legt alle importierten Verknüpfungen zurück auf den Desktop und nimmt die Spiele aus der Bibliothek, bis du sie wieder importierst. Spiele aus den Launchern bleiben in der Bibliothek, nur ihre Verknüpfungen kommen zurück.")}</p>
    <div class="row">
      <button class="btn danger" onclick={restoreAll} disabled={restoring}><Icon name="undo" size={16} />{restoring ? (app.progress ? t("{done} von {total} zurückgelegt …", { ...app.progress }) : t("Wird zurückgelegt …")) : t("Alle zurück auf den Desktop")}</button>
    </div>
  </section>

  {#if settings}
    <p class="about muted">PRVDS Game Launcher · {t("Version {version}", { version: settings.version })}</p>
  {/if}
</main>

<style>
  main {
    flex: 1;
    height: 100vh;
    padding: 40px clamp(24px, 5vw, 120px) 64px;
    display: flex;
    flex-direction: column;
    gap: 28px;
    max-width: 1100px;
  }
  h1 {
    font-size: 36px;
  }
  .panel {
    padding: 28px 32px;
    border-radius: 20px;
    background: var(--surface);
    border: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  .panel h2 {
    font-size: 21px;
    font-weight: 600;
  }
  p {
    margin: 0;
    line-height: 1.55;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 14px;
    color: var(--text-2);
  }
  .two {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
    gap: 18px;
  }
  .row {
    display: flex;
    gap: 12px;
    flex-wrap: wrap;
  }
  dl {
    margin: 0;
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 10px 24px;
    font-size: 14px;
  }
  .channels {
    display: flex;
    gap: 8px;
  }
  .small {
    font-size: 13px;
    margin: -4px 0 0 30px;
  }
  .check {
    flex-direction: row;
    align-items: center;
    gap: 10px;
    color: var(--text);
  }
  .checks {
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 14px;
    line-height: 1.6;
  }
  .checks .bad {
    color: var(--danger);
  }
  .notes {
    white-space: pre-line;
    font-size: 14px;
    color: var(--text-2);
  }
  .about {
    font-size: 13px;
    padding: 0 4px;
  }
  dt {
    color: var(--text-muted);
  }
  dd {
    margin: 0;
    font-family: ui-monospace, monospace;
    overflow-wrap: anywhere;
  }
</style>
