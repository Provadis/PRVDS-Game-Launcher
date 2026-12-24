<script lang="ts">
  // Shown the first time the window is closed, before it goes to the tray.
  import { api } from "#lib/api.ts";
  import { t } from "#lib/i18n.svelte.ts";
  import { writePref } from "#lib/prefs.ts";
  import { app } from "#lib/state.svelte.ts";

  let { onclose }: { onclose: () => void } = $props();

  async function done(action: () => Promise<void>) {
    writePref("trayExplained", "true");
    onclose();
    try {
      await action();
    } catch (e) {
      app.error(e);
    }
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />

<div class="backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="tray-title">
    <h2 id="tray-title">{t("Der Launcher läuft weiter")}</h2>
    <p>{t("Wenn du das Fenster schließt, bleibt der Launcher neben der Uhr im Tray. So zählt er deine Spielzeit weiter. Ändern kannst du das in den Einstellungen.")}</p>
    <div class="row">
      <button class="btn" onclick={() => done(api.quitApp)}>{t("Ganz beenden")}</button>
      <!-- svelte-ignore a11y_autofocus -->
      <button class="btn primary" onclick={() => done(api.hideWindow)} autofocus>{t("Verstanden")}</button>
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 60;
    background: rgba(5, 6, 8, 0.7);
    display: grid;
    place-items: center;
    padding: 24px;
  }
  .dialog {
    width: min(480px, 100%);
    padding: 28px;
    border-radius: 20px;
    background: var(--bg-raised);
    border: 1px solid var(--border-strong);
    box-shadow: 0 30px 80px rgba(0, 0, 0, 0.6);
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  h2 {
    font-size: 22px;
  }
  p {
    margin: 0;
    line-height: 1.55;
    color: var(--text-2);
  }
  .row {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
  }
</style>
