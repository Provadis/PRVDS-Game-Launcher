<script lang="ts">
  import { STATUSES, statusLabel, type Status } from "#lib/types.ts";
  import Icon from "./Icon.svelte";

  let { status, size = 13 }: { status: Status; size?: number } = $props();
  let icon = $derived(STATUSES.find((s) => s.id === status)?.icon);
</script>

{#if icon}
  <span class="status {status}" role="img" aria-label={statusLabel(status)} title={statusLabel(status)}><Icon name={icon} {size} stroke={2.6} /></span>
{/if}

<style>
  .status {
    display: inline-grid;
    place-items: center;
    width: 24px;
    height: 24px;
    flex-shrink: 0;
    border-radius: 8px;
    background: rgba(10, 11, 14, 0.78);
    color: var(--text);
  }
  .playing {
    color: var(--accent);
  }
  .finished {
    color: var(--success);
  }
  .dropped {
    color: var(--text-muted);
  }
</style>
