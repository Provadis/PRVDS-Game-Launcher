<script lang="ts">
  import { t } from "#lib/i18n.svelte.ts";
  import { formatBytes, formatDateTime } from "#lib/format.ts";
  import type { BackupInfo } from "#lib/types.ts";
  import Icon from "./Icon.svelte";

  let { backups, busy, onrestore }: { backups: BackupInfo[]; busy: boolean; onrestore: (b: BackupInfo) => void } = $props();

  const SHORT = 5;
  let all = $state(false);

  function reason(b: BackupInfo): string {
    switch (b.reason) {
      case "daily":
        return t("Tägliche Sicherung");
      case "upgrade":
        return t("Vor einem Update");
      case "manual":
        return t("Von Hand");
      case "restore":
        return t("Vor dem Wiederherstellen");
    }
  }
</script>

<ul>
  {#each all ? backups : backups.slice(0, SHORT) as b (b.name)}
    {@const date = formatDateTime(b.createdAt)}
    <li>
      <span class="date">{date}</span>
      <span class="muted">{reason(b)} · {formatBytes(b.bytes)}</span>
      <button class="btn" onclick={() => onrestore(b)} disabled={busy} aria-label={t("Sicherung vom {date} wiederherstellen", { date })}>
        <Icon name="undo" size={16} />{t("Wiederherstellen")}
      </button>
    </li>
  {/each}
</ul>
{#if !all && backups.length > SHORT}
  <button class="btn more" onclick={() => (all = true)}>{t("Alle anzeigen ({n})", { n: backups.length })}</button>
{/if}

<style>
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
    flex-wrap: wrap;
    gap: 6px 16px;
    padding: 10px 10px 10px 16px;
    border-radius: 12px;
    border: 1px solid var(--border);
    font-size: 14px;
  }
  .date {
    font-weight: 600;
    min-width: 190px;
  }
  .muted {
    flex: 1;
  }
  .more {
    align-self: flex-start;
  }
</style>
