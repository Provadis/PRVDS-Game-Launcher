<script lang="ts">
  // Shown instead of the app when the library can't be opened.
  import { onMount } from "svelte";
  import { api } from "#lib/api.ts";
  import { formatDateTime } from "#lib/format.ts";
  import { errorText, type Message } from "#lib/errors.ts";
  import { t } from "#lib/i18n.svelte.ts";
  import { app } from "#lib/state.svelte.ts";
  import type { BackupInfo } from "#lib/types.ts";
  import BackupList from "./BackupList.svelte";
  import Icon from "./Icon.svelte";

  let { problem, onopen }: { problem: Message; onopen: () => void } = $props();

  let backups = $state<BackupInfo[]>([]);
  let busy = $state(false);

  onMount(async () => {
    try {
      backups = await api.listBackups();
    } catch (e) {
      app.error(e);
    }
  });

  async function run(action: () => Promise<unknown>, done?: string) {
    busy = true;
    try {
      await action();
      if (done) app.toast(done);
      onopen();
    } catch (e) {
      app.error(e);
    } finally {
      busy = false;
    }
  }

  function restore(b: BackupInfo) {
    run(() => api.restoreBackup(b.name), t("Sicherung vom {date} wiederhergestellt", { date: formatDateTime(b.createdAt) }));
  }

  function startEmpty() {
    if (confirm(t("Mit einer leeren Bibliothek starten? Die bisherige Datei bleibt im Datenordner erhalten.")))
      run(() => api.reopenLibrary(true));
  }
</script>

<main class="scroll">
  <div class="box">
    <h1>{t("Die Bibliothek lässt sich nicht öffnen")}</h1>
    <p>{t("Deine Daten sind nicht gelöscht. Du kannst es noch einmal versuchen oder eine Sicherung wiederherstellen. Die bisherige Datei bleibt dabei im Datenordner erhalten.")}</p>
    <p class="error">{errorText(problem)}</p>
    <h2>{t("Sicherungen")}</h2>
    {#if backups.length}
      <BackupList {backups} {busy} onrestore={restore} />
    {:else}
      <p class="muted">{t("Es gibt keine Sicherung, die sich wiederherstellen lässt.")}</p>
    {/if}
    <div class="row">
      <button class="btn primary" onclick={() => run(() => api.reopenLibrary(false))} disabled={busy}><Icon name="refresh" size={16} />{t("Erneut versuchen")}</button>
      <button class="btn" onclick={() => api.openDataFolder().catch((e) => app.error(e))}><Icon name="folder" size={16} />{t("Ordner öffnen")}</button>
      <button class="btn danger" onclick={startEmpty} disabled={busy}>{t("Mit leerer Bibliothek starten")}</button>
    </div>
  </div>
</main>

<style>
  main {
    height: 100vh;
    display: flex;
    padding: 48px 24px;
  }
  .box {
    margin: auto;
    width: min(760px, 100%);
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  h1 {
    font-size: 32px;
  }
  h2 {
    font-size: 19px;
  }
  p {
    margin: 0;
    line-height: 1.55;
  }
  .error {
    padding: 12px 16px;
    border-radius: 12px;
    border: 1px solid var(--border-strong);
    background: var(--surface);
    color: var(--danger);
    font-size: 14px;
    overflow-wrap: anywhere;
  }
  .row {
    display: flex;
    gap: 12px;
    flex-wrap: wrap;
  }
</style>
