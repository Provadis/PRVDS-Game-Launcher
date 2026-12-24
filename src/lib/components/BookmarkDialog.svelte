<script lang="ts">
  import { errorText } from "#lib/errors.ts";
  import { t } from "#lib/i18n.svelte.ts";
  import { untrack } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "#lib/api.ts";
  import { app } from "#lib/state.svelte.ts";
  import type { Bookmark, BookmarkKind, Game } from "#lib/types.ts";
  import Icon from "./Icon.svelte";

  let { game, bookmark, onclose }: { game: Game; bookmark: Bookmark | null; onclose: () => void } = $props();

  let kind = $state<BookmarkKind>(untrack(() => bookmark?.kind ?? "link"));
  let name = $state(untrack(() => bookmark?.name ?? ""));
  // One draft per kind, so switching back and forth loses nothing.
  let targets = $state(untrack(() => ({ link: "", program: "", ...(bookmark && { [bookmark.kind]: bookmark.target }) })));
  let args = $state(untrack(() => bookmark?.args ?? ""));
  let saving = $state(false);
  let error = $state("");

  async function browse() {
    const path = await open({
      multiple: false,
      filters: [
        { name: t("Programme"), extensions: ["exe", "lnk", "bat", "cmd"] },
        { name: t("Alle Dateien"), extensions: ["*"] },
      ],
    });
    if (typeof path === "string") targets.program = path;
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    saving = true;
    error = "";
    try {
      const input = { name, kind, target: targets[kind], args: kind === "program" ? args : null, enabled: bookmark?.enabled ?? true };
      app.upsert(await api.saveBookmark(game.id, bookmark?.id ?? null, input));
      onclose();
    } catch (err) {
      error = errorText(err);
    } finally {
      saving = false;
    }
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />

<div class="backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="bm-title">
    <form onsubmit={save}>
      <h2 id="bm-title">{bookmark ? t("Bookmark bearbeiten") : t("Bookmark hinzufügen")}</h2>
      <div class="kinds" role="group" aria-label={t("Art")}>
        <button type="button" class="chip" class:active={kind === "link"} aria-pressed={kind === "link"} onclick={() => (kind = "link")}><Icon name="link" size={14} />{t("Internet-Link")}</button>
        <button type="button" class="chip" class:active={kind === "program"} aria-pressed={kind === "program"} onclick={() => (kind = "program")}><Icon name="app" size={14} />{t("Programm")}</button>
      </div>
      {#if kind === "link"}
        <label>
          <span>{t("Adresse")}</span>
          <!-- svelte-ignore a11y_autofocus -->
          <input class="input" bind:value={targets.link} placeholder="https://" spellcheck="false" autofocus />
        </label>
      {:else}
        <label for="bm-program">{t("Programm")}</label>
        <div class="file">
          <input id="bm-program" class="input" bind:value={targets.program} placeholder={t("z. B. {example}", { example: "C:\\Tools\\Tool.exe" })} spellcheck="false" />
          <button class="btn" type="button" onclick={browse}><Icon name="folder" size={16} />{t("Auswählen")}</button>
        </div>
        <label>
          <span>{t("Argumente (optional)")}</span>
          <input class="input" bind:value={args} spellcheck="false" />
        </label>
      {/if}
      <label>
        <span>{t("Name (optional)")}</span>
        <input class="input" bind:value={name} />
      </label>
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <div class="row">
        <button class="btn" type="button" onclick={onclose}>{t("Abbrechen")}</button>
        <button class="btn primary" type="submit" disabled={saving || !targets[kind].trim()}>{t("Speichern")}</button>
      </div>
    </form>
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
    width: min(560px, 100%);
  }
  form {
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
  .kinds,
  .file {
    display: flex;
    gap: 10px;
  }
  .file {
    margin-top: -10px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 14px;
    color: var(--text-2);
  }
  .error {
    margin: 0;
    font-size: 14px;
    color: var(--danger);
  }
  .row {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
  }
</style>
