<script lang="ts">
  import { t } from "#lib/i18n.svelte.ts";
  import { app } from "#lib/state.svelte.ts";

  let { gameId, startsAt }: { gameId: number; startsAt: number | null } = $props();
  let now = $state(Date.now());
  let name = $derived(app.byId.get(gameId)?.name ?? t("Spiel"));
  let seconds = $derived(startsAt === null ? null : Math.max(0, Math.ceil((startsAt - now) / 1000)));

  $effect(() => {
    if (startsAt === null) return;
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), 100);
    return () => clearInterval(timer);
  });
</script>

<div class="countdown">
  <span class="number" aria-hidden="true">{seconds ?? "…"}</span>
  <div class="text">
    <!-- Announced once per phase, not every second. -->
    <strong role="status">{startsAt === null ? t("Bookmarks werden geöffnet") : t("{name} startet gleich", { name })}</strong>
    <span class="muted">{startsAt === null ? t("Danach startet {name}.", { name }) : t("Die Bookmarks sind offen.")}</span>
  </div>
  <button class="btn" onclick={() => app.cancelLaunch()}>{t("Abbrechen")}</button>
</div>

<style>
  .countdown {
    position: fixed;
    left: 50%;
    bottom: 32px;
    transform: translateX(-50%);
    z-index: 90;
    display: flex;
    align-items: center;
    gap: 18px;
    max-width: min(560px, calc(100vw - 48px));
    padding: 16px 20px;
    border-radius: 16px;
    background: var(--surface-2);
    border: 1px solid var(--accent);
    box-shadow: 0 16px 48px rgba(0, 0, 0, 0.55);
  }
  .number {
    min-width: 32px;
    text-align: center;
    font-family: var(--font-display);
    font-size: 34px;
    font-weight: 600;
    color: var(--accent);
  }
  .text {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 14px;
  }
  strong {
    font-size: 15px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
