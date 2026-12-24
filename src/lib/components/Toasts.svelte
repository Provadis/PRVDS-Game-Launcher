<script lang="ts">
  import { t } from "#lib/i18n.svelte.ts";
  import { app } from "#lib/state.svelte.ts";
  import { selection } from "#lib/selection.svelte.ts";
  import Icon from "./Icon.svelte";
</script>

<div class="toasts" class:raised={selection.active} role="status" aria-live="polite">
  {#each app.toasts as toast (toast.id)}
    <div class="toast" class:error={toast.kind === "error"}>
      <span>{toast.text}</span>
      {#if toast.action}
        <button
          class="btn"
          onclick={() => {
            toast.action?.run();
            app.dismiss(toast.id);
          }}>{toast.action.label}</button>
      {/if}
      <button class="close" onclick={() => app.dismiss(toast.id)} aria-label={t("Schließen")}><Icon name="close" size={16} /></button>
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    right: 24px;
    bottom: 24px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    z-index: 100;
    max-width: 480px;
  }
  /* Above the bar for marked games. */
  .raised {
    bottom: 108px;
  }
  .toast {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 14px 14px 14px 18px;
    border-radius: 12px;
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.45);
    font-size: 14px;
  }
  .toast.error {
    border-color: color-mix(in srgb, var(--danger) 45%, var(--surface-2));
    border-left: 4px solid var(--danger);
  }
  .toast span {
    flex: 1;
  }
  .close {
    border: 0;
    background: none;
    color: var(--text-muted);
    padding: 4px;
    display: flex;
  }
</style>
