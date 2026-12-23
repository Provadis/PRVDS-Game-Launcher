<script lang="ts">
  // How full the drives are and which games take the space.
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { api } from "$lib/api";
  import { formatBytes } from "$lib/format";
  import { t } from "$lib/i18n.svelte";
  import { app } from "$lib/state.svelte";
  import { platformLabel, type Drive, type Game } from "$lib/types";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";

  const DAY = 86_400;

  let drives = $state<Drive[]>([]);
  let pending = $state(0);

  let installed = $derived(app.games.filter((g) => g.installed));
  let known = $derived(installed.filter((g) => g.sizeBytes !== null).sort((a, b) => b.sizeBytes! - a.sizeBytes!));
  let unknown = $derived(installed.filter((g) => g.sizeBytes === null).sort((a, b) => a.name.localeCompare(b.name)));
  let largest = $derived(known[0]?.sizeBytes || 1);

  async function load() {
    try {
      const r = await api.storageReport();
      drives = r.drives;
      pending = r.pending;
    } catch (e) {
      app.error(e);
    }
  }

  onMount(() => {
    load();
    // The drives follow at most once a second while sizes come in.
    let timer: ReturnType<typeof setTimeout> | undefined;
    const stop = listen<number>("sizes-pending", (e) => {
      pending = e.payload;
      timer ??= setTimeout(() => {
        timer = undefined;
        load();
      }, 1000);
    });
    return () => {
      clearTimeout(timer);
      stop.then((f) => f());
    };
  });

  async function recheck() {
    try {
      pending = await api.recheckSizes();
    } catch (e) {
      app.error(e);
    }
  }

  function unplayed(g: Game): string {
    if (!g.lastPlayed) return g.playtimeSecs > 0 ? "" : t("noch nie gespielt");
    const days = Math.floor((Date.now() / 1000 - g.lastPlayed) / DAY);
    if (days < 14) return "";
    if (days < 31) return t("seit {n} Tagen nicht gespielt", { n: days });
    if (days < 60) return t("seit 1 Monat nicht gespielt");
    if (days < 365) return t("seit {n} Monaten nicht gespielt", { n: Math.floor(days / 30) });
    return days < 730 ? t("seit 1 Jahr nicht gespielt") : t("seit {n} Jahren nicht gespielt", { n: Math.floor(days / 365) });
  }

  const old = (g: Game) => !g.lastPlayed || Date.now() / 1000 - g.lastPlayed > 90 * DAY;
  const percent = (n: number, of: number) => `${Math.min(100, (n / of) * 100)}%`;
  const run = (p: Promise<void>) => p.catch((e) => app.error(e));

  function storeLabel(g: Game) {
    const store = g.storePlatform ?? g.platform;
    return store === "other" ? t("Apps in Windows öffnen") : t("In {name} öffnen", { name: platformLabel(store) });
  }
</script>

<main class="scroll">
  <header>
    <h1>{t("Speicherplatz")}</h1>
    <span class="muted" role="status">
      {#if pending}{app.running.length ? t("Pausiert, solange ein Spiel läuft. Noch {n}.", { n: pending }) : t("Größen werden ermittelt, noch {n} …", { n: pending })}{/if}
    </span>
    <button class="btn" onclick={recheck} disabled={pending > 0}><Icon name="refresh" size={16} />{t("Neu ermitteln")}</button>
  </header>

  {#if drives.length}
    <div class="drives">
      {#each drives as d (d.name)}
        {@const used = d.total - d.free}
        {@const games = Math.min(d.games, used)}
        <section class="panel drive">
          <div class="line">
            <h2><Icon name="drive" />{d.name.replace(/\\$/, "")}</h2>
            <span class:warn={d.free / d.total < 0.1}>{t("{free} von {total} frei", { free: formatBytes(d.free), total: formatBytes(d.total) })}</span>
          </div>
          <div class="meter" aria-hidden="true">
            <span class="games" style:width={percent(games, d.total)}></span>
            <span class="other" style:width={percent(used - games, d.total)}></span>
          </div>
          <div class="legend">
            <span><i class="games"></i>{t("Spiele {size}", { size: formatBytes(games) })}</span>
            <span><i class="other"></i>{t("Anderes {size}", { size: formatBytes(used - games) })}</span>
          </div>
        </section>
      {/each}
    </div>
  {/if}

  {#snippet row(g: Game)}
    <li>
      <button class="game" onclick={() => app.openGame(g.id)}>
        <span class="cover"><Cover game={g} showBadge={false} radius={6} /></span>
        <span class="text">
          <span class="name">{g.name}</span>
          <span class="muted">
            {#if g.sizeBytes !== null}{formatBytes(g.sizeBytes)}{#if unplayed(g)}, <span class:old={old(g)}>{unplayed(g)}</span>{/if}{:else}{platformLabel(g.platform)}{/if}
          </span>
          {#if g.sizeBytes !== null}<span class="share" aria-hidden="true"><span style:width={percent(g.sizeBytes, largest)}></span></span>{/if}
        </span>
      </button>
      {#if g.sizeBytes !== null}
        <button class="btn" onclick={() => run(api.openInstallDir(g.id))}><Icon name="folder" size={16} />{t("Ordner öffnen")}</button>
      {/if}
      <button class="btn" title={t("Hier kannst du das Spiel deinstallieren. Der Launcher selbst löscht nichts.")} onclick={() => run(api.openStore(g.id))}>{storeLabel(g)}</button>
    </li>
  {/snippet}

  <section class="panel">
    <h2>{t("Spiele nach Größe")}</h2>
    {#if known.length}
      <ul>{#each known as g (g.id)}{@render row(g)}{/each}</ul>
    {:else}
      <p class="muted">{t("Noch keine Größen bekannt.")}</p>
    {/if}
    <p class="muted note">{t("Die Größen werden einmal pro Woche im Hintergrund ermittelt. Spielstände und Mods außerhalb des Spielordners zählen nicht mit.")}</p>
  </section>

  {#if unknown.length}
    <section class="panel">
      <h2>{t("Größe unbekannt")}</h2>
      {#if !pending}<p class="muted">{t("Der Spielordner ist nicht bekannt oder nicht erreichbar.")}</p>{/if}
      <ul>{#each unknown as g (g.id)}{@render row(g)}{/each}</ul>
    </section>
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
  }
  header {
    display: flex;
    align-items: center;
    gap: 20px;
    flex-wrap: wrap;
  }
  h1 {
    font-size: 36px;
  }
  header [role="status"] {
    margin-left: auto;
    font-size: 14px;
  }
  .drives {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(340px, 1fr));
    gap: 20px;
  }
  .panel {
    padding: 26px 30px;
    border-radius: 20px;
    background: var(--surface);
    border: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 20px;
    font-weight: 600;
  }
  .line {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    font-size: 14px;
  }
  .warn {
    color: var(--danger);
    font-weight: 600;
  }
  .meter {
    display: flex;
    gap: 2px;
    height: 14px;
    border-radius: 7px;
    overflow: hidden;
    background: var(--surface-3);
  }
  .meter .games,
  i.games {
    background: var(--accent);
  }
  .meter .other,
  i.other {
    background: var(--text-muted);
  }
  .legend {
    display: flex;
    gap: 20px;
    font-size: 13px;
    color: var(--text-2);
  }
  .legend span {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  i {
    width: 10px;
    height: 10px;
    border-radius: 3px;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 0;
    border-top: 1px solid var(--border);
    /* Long lists: rows out of sight cost nothing. */
    content-visibility: auto;
    contain-intrinsic-size: auto 80px;
  }
  li:first-child {
    border-top: 0;
  }
  .game {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 0;
    border: 0;
    background: none;
    text-align: left;
  }
  .cover {
    width: 40px;
    flex-shrink: 0;
  }
  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 14px;
  }
  .name {
    font-size: 15px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .game:hover .name {
    color: var(--accent);
  }
  .old {
    color: var(--star);
  }
  .share {
    max-width: 420px;
    height: 4px;
    border-radius: 2px;
    background: var(--surface-3);
    overflow: hidden;
  }
  .share span {
    display: block;
    height: 100%;
    background: var(--accent);
  }
  li .btn {
    padding: 8px 12px;
    font-size: 13px;
    white-space: nowrap;
  }
  p {
    margin: 0;
  }
  .note {
    font-size: 13px;
  }
</style>
