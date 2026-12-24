<script lang="ts">
  import { formatDuration } from "#lib/format.ts";
  import "../app.css";
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { app } from "#lib/state.svelte.ts";
  import type { Game, LaunchProgress, TrackerEvent } from "#lib/types.ts";
  import Sidebar from "#lib/components/Sidebar.svelte";
  import Library from "#lib/components/Library.svelte";
  import GameDetail from "#lib/components/GameDetail.svelte";
  import ImportWizard from "#lib/components/ImportWizard.svelte";
  import LauncherImport from "#lib/components/LauncherImport.svelte";
  import BoardView from "#lib/components/BoardView.svelte";
  import Settings from "#lib/components/Settings.svelte";
  import Storage from "#lib/components/Storage.svelte";
  import Recovery from "#lib/components/Recovery.svelte";
  import TrayDialog from "#lib/components/TrayDialog.svelte";
  import Orphans from "#lib/components/Orphans.svelte";
  import Toasts from "#lib/components/Toasts.svelte";
  import LaunchCountdown from "#lib/components/LaunchCountdown.svelte";
  import QuickLaunch from "#lib/components/QuickLaunch.svelte";
  import { logError } from "#lib/log.ts";
  import { watchArt } from "#lib/artwork.ts";
  import { checkOnStart } from "#lib/updates.ts";
  import { syncOnStart } from "#lib/launchers.ts";
  import { api } from "#lib/api.ts";
  import { errorText, type Message } from "#lib/errors.ts";
  import { reloadLang, t } from "#lib/i18n.svelte.ts";
  import { loadPrefs, writePref } from "#lib/prefs.ts";
  import { appearance } from "#lib/theme.svelte.ts";
  import { openHome } from "#lib/home.ts";

  /** Why the library can't be opened; the app only offers a way out then. */
  let problem = $state<Message | null>(null);
  let ready = $state(false);
  /** The first time the window is closed. */
  let explainTray = $state(false);
  let stopArt = () => {};

  async function startApp() {
    problem = null;
    try {
      await loadPrefs();
      reloadLang();
      appearance.reload();
      app.loadLayout();
      await app.load();
      ready = true;
      openHome();
      await checkJournal();
      app.orphans = await api.orphanedShortcuts();
    } catch (e) {
      app.error(e);
    }
    setTimeout(checkOnStart, 3000);
    stopArt = watchArt();
    await syncOnStart();
  }

  /** Says what happened if the import journal was damaged. */
  async function checkJournal() {
    const notice = await api.journalNotice();
    if (notice === "restoredCopy")
      app.note(t("Das Import-Protokoll war beschädigt und wurde aus der letzten Kopie wiederhergestellt. Deine Verknüpfungen sind noch da."));
    else if (notice === "lost")
      app.note(
        t("Das Import-Protokoll war beschädigt und wurde aus der Bibliothek neu aufgebaut. Gemerkte Icon-Positionen sind verloren, deine Verknüpfungen sind noch da."),
        "error",
      );
    else if (notice === "unreadable")
      app.note(
        t("Das Import-Protokoll lässt sich nicht lesen. Importieren und Zurücklegen funktionieren deshalb gerade nicht. Einzelheiten stehen im Log."),
        "error",
      );
  }

  onMount(() => {
    api.startupProblem().then(
      (p) => {
        if (p === null) startApp();
        else problem = p;
      },
      (e) => app.error(e),
    );
    const unlisten = [
      listen<Game>("game-updated", (e) => app.upsert(e.payload)),
      listen<LaunchProgress | null>("launch-progress", (e) => app.setLaunchProgress(e.payload)),
      listen<{ name: string; error: Message }>("bookmark-failed", (e) =>
        app.toast(t("„{name}“ konnte nicht geöffnet werden: {error}", { name: e.payload.name, error: errorText(e.payload.error) }), "error"),
      ),
      listen<{ done: number; total: number }>("shortcut-progress", (e) => (app.progress = e.payload)),
      listen("explain-tray", () => (explainTray = true)),
      listen<TrackerEvent>("tracker", (e) => {
        const ev = e.payload;
        const name = app.byId.get(ev.gameId)?.name ?? t("Spiel");
        if (ev.type === "progress") return;
        if (ev.type === "started") {
          if (!app.running.includes(ev.gameId)) app.running.push(ev.gameId);
        } else {
          app.running = app.running.filter((id) => id !== ev.gameId);
          if (ev.type === "ended") {
            const mins = Math.max(1, Math.round(ev.durationSecs / 60));
            app.toast(t("{name}: {time} gespielt", { name, time: formatDuration(mins * 60) }));
          } else {
            app.toast(t("{name}: Spielzeit konnte nicht gemessen werden. Trag in den Spieldetails die Exe ein.", { name }), "error", {
              label: t("Öffnen"),
              run: () => (app.openGame(ev.gameId)),
            });
          }
        }
      }),
    ];
    return () => {
      stopArt();
      unlisten.forEach((p) => p.then((f) => f()));
    };
  });

  $effect(() => {
    api.setTrayTexts(t("Öffnen"), t("Beenden")).catch(() => {});
  });

  // Not before the stored settings are in, or the defaults would replace them.
  $effect(() => {
    const json = JSON.stringify(app.layout);
    if (ready) writePref("layout", json);
  });

  // Re-run the query whenever filters, the source or the library change.
  $effect(() => {
    JSON.stringify(app.query);
    void app.source;
    void app.games;
    if (problem !== null) return;
    const t = setTimeout(() => app.refreshVisible(), 60);
    return () => clearTimeout(t);
  });
</script>

<!-- Files dropped into the window must not open as a page. Only a game's
     detail page takes them (as cover); everywhere else the drop is refused. -->
<svelte:window
  onerror={(e) => logError(e instanceof ErrorEvent ? (e.error ?? e.message) : e)}
  onunhandledrejection={(e) => logError(e.reason)}
  onkeydown={(e) => {
    // Ctrl+K (or Cmd+K) opens the quick launch search from anywhere.
    if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "k") {
      e.preventDefault();
      app.quickOpen = !app.quickOpen;
    }
  }}
  ondragover={(e) => {
    if (!e.dataTransfer?.types.includes("Files")) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = app.screen.kind === "detail" ? "copy" : "none";
  }}
  ondrop={(e) => {
    if (e.dataTransfer?.types.includes("Files")) e.preventDefault();
  }}
/>

<div class="app">
  {#if problem !== null}
    <Recovery {problem} onopen={startApp} />
  {:else if app.screen.kind === "import"}
    {#if app.screen.from === "launchers"}
      <LauncherImport />
    {:else}
      <ImportWizard />
    {/if}
  {:else}
    <Sidebar />
    {#if app.screen.kind === "detail"}
      {#key app.screen.id}
        <GameDetail id={app.screen.id} />
      {/key}
    {:else if app.screen.kind === "board"}
      <BoardView id={app.screen.id} />
    {:else if app.screen.kind === "settings"}
      <Settings />
    {:else if app.screen.kind === "storage"}
      <Storage />
    {:else}
      <Library />
    {/if}
  {/if}
</div>
<Toasts />
{#if app.launching}<LaunchCountdown {...app.launching} />{/if}
{#if explainTray}<TrayDialog onclose={() => (explainTray = false)} />{/if}
{#if app.orphans.length}<Orphans />{/if}
{#if app.quickOpen}<QuickLaunch />{/if}

<style>
  .app {
    display: flex;
    height: 100vh;
  }
  .app > :global(:only-child) {
    flex: 1;
  }
</style>
