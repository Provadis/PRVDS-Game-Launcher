<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "$lib/api";
  import { formatDateTime } from "$lib/format";
  import { reloadLang, t } from "$lib/i18n.svelte";
  import { loadPrefs } from "$lib/prefs";
  import { app } from "$lib/state.svelte";
  import type { BackupInfo, ShortcutDifferences } from "$lib/types";
  import BackupList from "./BackupList.svelte";
  import Icon from "./Icon.svelte";

  let { onrestored }: { onrestored: () => void } = $props();

  let backups = $state<BackupInfo[]>([]);
  let saving = $state(false);
  let restoring = $state(false);
  let differences = $state<ShortcutDifferences | null>(null);

  async function load() {
    try {
      backups = await api.listBackups();
    } catch (e) {
      app.error(e);
    }
  }

  async function backUp() {
    saving = true;
    try {
      await api.createBackup();
      app.toast(t("Sicherung angelegt"));
    } catch (e) {
      app.error(e);
    } finally {
      saving = false;
    }
    await load();
  }

  async function restore(b: BackupInfo) {
    const date = formatDateTime(b.createdAt);
    if (!confirm(t("Bibliothek auf den Stand vom {date} zurücksetzen? Der jetzige Stand wird vorher gesichert.", { date }))) return;
    restoring = true;
    try {
      const d = await api.restoreBackup(b.name);
      differences = d.missing.length || d.unused.length ? d : null;
      await loadPrefs();
      reloadLang();
      app.loadLayout();
      app.selectSource({ kind: "all" });
      app.back = { kind: "library" };
      app.screen = { kind: "settings" };
      await app.load();
      onrestored();
      app.toast(t("Sicherung vom {date} wiederhergestellt", { date }));
    } catch (e) {
      app.error(e);
    } finally {
      restoring = false;
    }
    await load();
  }

  onMount(load);
</script>

<section class="panel">
  <h2>{t("Sicherungen")}</h2>
  <p class="muted">
    {t("Sichert Spiele, Boards, Sammlungen, Tags, Bookmarks, Spielzeiten und Einstellungen automatisch: einmal am Tag, wenn sich etwas geändert hat, und vor Updates, die die Datenbank umbauen. Cover und eigene Hintergründe sind nicht dabei.")}
    {t("Die Sicherungen liegen auf demselben Laufwerk wie die Bibliothek und schützen deshalb nicht vor einem Defekt des Laufwerks.")}
  </p>
  {#if differences}
    <div class="note" role="status">
      <strong>{t("Seit der Sicherung wurden Verknüpfungen verschoben")}</strong>
      {#if differences.missing.length}
        <p>{t("Diese Spiele stehen in der Bibliothek, ihre Verknüpfung liegt aber nicht mehr im App-Ordner:")} {differences.missing.join(", ")}</p>
      {/if}
      {#if differences.unused.length}
        <p>{t("Diese Verknüpfungen liegen im App-Ordner, gehören aber zu keinem Spiel in der Bibliothek:")} {differences.unused.join(", ")}</p>
      {/if}
      <button class="btn" onclick={() => (differences = null)}>{t("Verstanden")}</button>
    </div>
  {/if}
  {#if backups.length}
    <BackupList {backups} busy={saving || restoring} onrestore={restore} />
  {:else}
    <p class="muted">{t("Noch keine Sicherung vorhanden.")}</p>
  {/if}
  <div class="row">
    <button class="btn" onclick={backUp} disabled={saving || restoring}>
      <Icon name="download" size={16} />{saving ? t("Sichert …") : restoring ? t("Stellt wieder her …") : t("Jetzt sichern")}
    </button>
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
  .note {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
    padding: 16px 18px;
    border-radius: 12px;
    border: 1px solid var(--star);
    font-size: 14px;
  }
</style>
