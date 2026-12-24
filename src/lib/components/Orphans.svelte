<script lang="ts">
  // Offers a way back for shortcuts in the app folder that belong to no game.
  import { api } from "#lib/api.ts";
  import { errorText, type Message } from "#lib/errors.ts";
  import { t } from "#lib/i18n.svelte.ts";
  import { app } from "#lib/state.svelte.ts";
  import type { Orphan } from "#lib/types.ts";
  import Icon from "./Icon.svelte";

  let busy = $state(false);

  function close() {
    if (!busy) app.orphans = [];
  }

  async function run(list: Orphan[], action: (ids: string[]) => Promise<{ done: string; failed: { error: Message }[] }>) {
    busy = true;
    try {
      const { done, failed } = await action(list.map((o) => o.id));
      if (failed.length < list.length) app.toast(done);
      if (failed.length) app.toast(t("{n} fehlgeschlagen: {error}", { n: failed.length, error: errorText(failed[0].error) }), "error");
      app.orphans = await api.orphanedShortcuts();
    } catch (e) {
      app.error(e);
    } finally {
      busy = false;
    }
  }

  const adopt = (list: Orphan[]) =>
    run(list, async (ids) => {
      const r = await api.adoptShortcuts(ids);
      for (const g of r.imported) app.upsert(g);
      const done =
        r.imported.length === 1
          ? t("„{name}“ wieder in die Bibliothek aufgenommen", { name: r.imported[0].name })
          : t("{n} Spiele wieder in die Bibliothek aufgenommen", { n: r.imported.length });
      return { done, failed: r.failed };
    });

  const giveBack = (list: Orphan[]) =>
    run(list, async (ids) => {
      const r = await api.returnShortcuts(ids);
      return { done: t("{n} Verknüpfungen zurück auf den Desktop gelegt", { n: r.restored }), failed: r.failed };
    });
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && close()} />

<div class="backdrop" role="presentation">
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="orphans-title">
    <h2 id="orphans-title">{t("Verknüpfungen ohne Spiel gefunden")}</h2>
    <p>{t("Diese Verknüpfungen liegen im App-Ordner, gehören aber zu keinem Spiel in der Bibliothek. Du kannst sie wieder aufnehmen oder zurück auf den Desktop legen.")}</p>
    <ul class="scroll">
      {#each app.orphans as o (o.id)}
        <li>
          <span class="name" title={o.originalPath}>{o.name}</span>
          <button class="btn" disabled={busy} onclick={() => adopt([o])} aria-label={t("{name}: In die Bibliothek", { name: o.name })}>{t("In die Bibliothek")}</button>
          <button class="btn" disabled={busy} onclick={() => giveBack([o])} aria-label={t("{name}: Auf den Desktop", { name: o.name })}>{t("Auf den Desktop")}</button>
        </li>
      {/each}
    </ul>
    <div class="row">
      <button class="btn" disabled={busy} onclick={close}>{t("Später")}</button>
      <span class="spacer"></span>
      <button class="btn" disabled={busy} onclick={() => giveBack(app.orphans)}><Icon name="undo" size={16} />{t("Alle auf den Desktop")}</button>
      <button class="btn primary" disabled={busy} onclick={() => adopt(app.orphans)}>{t("Alle wieder aufnehmen")}</button>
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
    width: min(680px, 100%);
    max-height: 80vh;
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
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
  }
  li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 8px 8px 16px;
    border-radius: 12px;
    border: 1px solid var(--border);
    font-size: 14px;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }
  .spacer {
    flex: 1;
  }
</style>
