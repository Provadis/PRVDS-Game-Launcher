<script lang="ts">
  import { t } from "#lib/i18n.svelte.ts";
  import { formatBytes, formatDateTime } from "#lib/format.ts";
  import type { BackupInfo } from "#lib/types.ts";
  import Icon from "./Icon.svelte";

  let { backups, busy, onrestore }: { backups: BackupInfo[]; busy: boolean; onrestore: (b: BackupInfo) => void } = $props();

  /** Whose older backups are shown. */
  let open = $state<BackupInfo["reason"] | null>(null);

  const kinds = $derived(
    [
      { reason: "daily" as const, label: t("Tägliche Sicherung") },
      { reason: "manual" as const, label: t("Von Hand") },
      { reason: "upgrade" as const, label: t("Vor einem Update") },
      { reason: "restore" as const, label: t("Vor dem Wiederherstellen") },
    ]
      .map((k) => ({ ...k, list: backups.filter((b) => b.reason === k.reason) }))
      // Only of interest once something was restored.
      .filter((k) => k.reason !== "restore" || k.list.length),
  );
</script>

{#snippet restore(b: BackupInfo)}
  <button class="btn" onclick={() => onrestore(b)} disabled={busy} aria-label={t("Sicherung vom {date} wiederherstellen", { date: formatDateTime(b.createdAt) })}>
    <Icon name="undo" size={16} />{t("Wiederherstellen")}
  </button>
{/snippet}

<ul>
  {#each kinds as { reason, label, list: [latest, ...older] } (reason)}
    <li>
      <div class="line">
        <div class="what">
          <strong>{label}</strong>
          <span class="muted">{latest ? t("Zuletzt am {date} · {size}", { date: formatDateTime(latest.createdAt), size: formatBytes(latest.bytes) }) : t("Noch keine")}</span>
        </div>
        {#if older.length}
          <button class="link" aria-expanded={open === reason} onclick={() => (open = open === reason ? null : reason)} aria-label={t("{kind}: ältere anzeigen", { kind: label })}>
            {t("Ältere ({n})", { n: older.length })}
          </button>
        {/if}
        {#if latest}{@render restore(latest)}{/if}
      </div>
      {#if open === reason && older.length}
        <ul class="older">
          {#each older as b (b.name)}
            <li class="line">
              <span class="what muted">{formatDateTime(b.createdAt)} · {formatBytes(b.bytes)}</span>
              {@render restore(b)}
            </li>
          {/each}
        </ul>
      {/if}
    </li>
  {/each}
</ul>

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 10px;
    font-size: 14px;
  }
  ul:not(.older) > li {
    padding: 12px 10px 12px 16px;
    border-radius: 12px;
    border: 1px solid var(--border);
  }
  .line {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 16px;
  }
  .what {
    flex: 1;
    min-width: 200px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .link {
    padding: 6px;
    border: 0;
    background: none;
    color: var(--text-muted);
    font: inherit;
    text-decoration: underline;
    cursor: pointer;
  }
  .older {
    margin-top: 12px;
    padding-top: 12px;
    border-top: 1px solid var(--border);
  }
</style>
