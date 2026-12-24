<script lang="ts">
  // Edits all marked games together.
  import { t } from "#lib/i18n.svelte.ts";
  import { selection } from "#lib/selection.svelte.ts";
  import { app } from "#lib/state.svelte.ts";
  import { STATUSES, type BulkAction, type Status } from "#lib/types.ts";
  import Icon from "./Icon.svelte";

  type Menu = "tag" | "collection" | "status";
  let menu = $state<Menu | null>(null);
  let tag = $state("");
  let bar: HTMLElement;

  let games = $derived(selection.games);
  let none = $derived(games.length === 0 || selection.busy);
  let allFavorite = $derived(games.length > 0 && games.every((g) => g.favorite));
  let allHidden = $derived(games.length > 0 && games.every((g) => g.hidden));
  let usedTags = $derived([...new Set(games.flatMap((g) => g.tags))].sort((a, b) => a.localeCompare(b)));
  let otherTags = $derived(app.tags.filter((x) => !games.every((g) => g.tags.includes(x))));

  function edit(action: BulkAction, done: (n: number) => string) {
    menu = null;
    selection.edit(games, action, done);
  }

  function addTag(name: string) {
    name = name.trim();
    if (!name) return;
    tag = "";
    edit({ type: "addTag", tag: name }, (n) => t("Tag „{tag}“ bei {n} Spielen hinzugefügt", { tag: name, n }));
  }

  function removeTag(name: string) {
    edit({ type: "removeTag", tag: name }, (n) => t("Tag „{tag}“ bei {n} Spielen entfernt", { tag: name, n }));
  }

  const inAll = (id: number) => games.every((g) => g.collections.includes(id));

  function toggleCollection(collectionId: number, name: string) {
    if (inAll(collectionId)) edit({ type: "removeFromCollection", collectionId }, (n) => t("{n} Spiele aus „{name}“ entfernt", { n, name }));
    else edit({ type: "addToCollection", collectionId }, (n) => t("{n} Spiele zu „{name}“ hinzugefügt", { n, name }));
  }

  function setStatus(status: Status, name: string) {
    edit({ type: "status", status }, (n) => t("Status von {n} Spielen: {name}", { n, name }));
  }

  function toggleFavorite() {
    const on = !allFavorite;
    edit({ type: "favorite", on }, (n) => (on ? t("{n} Spiele sind jetzt Favoriten", { n }) : t("{n} Spiele sind keine Favoriten mehr", { n })));
  }

  function toggleHidden() {
    const on = !allHidden;
    edit({ type: "hidden", on }, (n) => (on ? t("{n} Spiele versteckt", { n }) : t("{n} Spiele wieder sichtbar", { n })));
  }

  function onKey(e: KeyboardEvent) {
    // First Escape closes the menu, the next one clears the selection.
    if (e.key === "Escape" && menu) {
      e.preventDefault();
      menu = null;
    }
  }
</script>

<svelte:window onkeydowncapture={onKey} onclick={(e) => menu && !bar.contains(e.target as Node) && (menu = null)} />

{#snippet opener(kind: Menu, icon: string, label: string)}
  <button class="btn" class:open={menu === kind} disabled={none} aria-expanded={menu === kind} onclick={() => (menu = menu === kind ? null : kind)}>
    <Icon name={icon} size={16} />{label}
  </button>
{/snippet}

<div class="bar" role="toolbar" aria-label={t("Ausgewählte Spiele bearbeiten")} bind:this={bar}>
  <span class="count" role="status">{games.length === 1 ? t("1 ausgewählt") : t("{n} ausgewählt", { n: games.length })}</span>
  <button class="btn" onclick={() => selection.all()} disabled={games.length === app.visible.length}>{t("Alle auswählen")}</button>
  <span class="line"></span>
  <div class="wrap">
    {@render opener("tag", "tag", t("Tags"))}
    {#if menu === "tag"}
      <div class="menu wide">
        <form onsubmit={(e) => { e.preventDefault(); addTag(tag); }}>
          
          <input class="input" placeholder={t("Neuer Tag")} aria-label={t("Neuer Tag")} bind:value={tag} {@attach (el) => el.focus()} />
          <button class="btn primary icon" type="submit" disabled={!tag.trim()} aria-label={t("Tag hinzufügen")}><Icon name="plus" size={16} /></button>
        </form>
        {#if otherTags.length}
          <span class="label">{t("Tag hinzufügen")}</span>
          <div class="chips">
            {#each otherTags as x (x)}<button class="chip" onclick={() => addTag(x)}><Icon name="plus" size={12} />{x}</button>{/each}
          </div>
        {/if}
        {#if usedTags.length}
          <span class="label">{t("Tags entfernen")}</span>
          <div class="chips">
            {#each usedTags as x (x)}<button class="chip" onclick={() => removeTag(x)}><Icon name="close" size={12} />{x}</button>{/each}
          </div>
        {/if}
      </div>
    {/if}
  </div>
  <div class="wrap">
    {@render opener("collection", "folder", t("Sammlung"))}
    {#if menu === "collection"}
      <div class="menu">
        {#each app.collections as c (c.id)}
          <button class="item" onclick={() => toggleCollection(c.id, c.name)}>
            <span class="tick">{#if inAll(c.id)}<Icon name="check" size={15} stroke={2.6} />{/if}</span>{c.name}
          </button>
        {:else}
          <span class="label">{t("Noch keine Sammlungen")}</span>
        {/each}
      </div>
    {/if}
  </div>
  <div class="wrap">
    {@render opener("status", "bookmark", t("Status"))}
    {#if menu === "status"}
      <div class="menu">
        {#each STATUSES as s (s.id)}
          <button class="item" onclick={() => setStatus(s.id, t(s.label))}>
            <span class="tick">{#if s.icon}<Icon name={s.icon} size={15} stroke={2.4} />{/if}</span>{t(s.label)}
          </button>
        {/each}
      </div>
    {/if}
  </div>
  <button class="btn" disabled={none} onclick={toggleFavorite}><Icon name="star" size={16} fill={allFavorite} />{allFavorite ? t("Kein Favorit") : t("Favorit")}</button>
  <button class="btn" disabled={none} onclick={toggleHidden}><Icon name={allHidden ? "eye" : "eyeOff"} size={16} />{allHidden ? t("Wieder anzeigen") : t("Verstecken")}</button>
  <button class="btn icon" onclick={() => selection.clear()} aria-label={t("Auswahl aufheben")} title={t("Auswahl aufheben")}><Icon name="close" size={16} /></button>
</div>

<style>
  .bar {
    position: fixed;
    left: calc(50% + 130px);
    bottom: 24px;
    transform: translateX(-50%);
    z-index: 40;
    width: max-content;
    max-width: calc(100vw - 260px - 32px);
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    align-items: center;
    gap: 8px;
    padding: 12px 14px;
    border-radius: 18px;
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    box-shadow: 0 18px 50px rgba(0, 0, 0, 0.55);
  }
  .count {
    padding: 0 10px;
    font-weight: 600;
    white-space: nowrap;
  }
  .line {
    width: 1px;
    align-self: stretch;
    background: var(--border-strong);
  }
  .btn {
    padding: 9px 13px;
  }
  .btn.icon {
    padding: 9px;
  }
  .btn:not(.primary):hover,
  .btn.open {
    background: var(--surface-3);
  }
  .wrap {
    position: relative;
  }
  .menu {
    position: absolute;
    left: 0;
    bottom: calc(100% + 18px);
    min-width: 220px;
    max-height: 50vh;
    overflow-y: auto;
    padding: 8px;
    border-radius: 14px;
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    box-shadow: 0 16px 40px rgba(0, 0, 0, 0.5);
    display: flex;
    flex-direction: column;
  }
  .menu.wide {
    width: 320px;
    padding: 14px;
    gap: 10px;
  }
  form {
    display: flex;
    gap: 8px;
  }
  .label {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-muted);
    padding: 4px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 9px 10px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    text-align: left;
    font-size: 14px;
  }
  .item:hover {
    background: var(--surface-3);
  }
  .tick {
    width: 18px;
    display: flex;
    color: var(--accent);
  }
</style>
