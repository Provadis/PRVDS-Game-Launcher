<!-- The games to drag onto a board; dropping one here takes it off. -->
<script lang="ts">
  import { t } from "#lib/i18n.svelte.ts";
  import { app } from "#lib/state.svelte.ts";
  import { SLOT_MIME, type BoardDrag } from "#lib/board/drag.svelte.ts";
  import Cover from "../Cover.svelte";

  let { drag }: { drag: BoardDrag } = $props();

  let search = $state("");
  let pool = $derived(
    app.games
      .filter((g) => !g.hidden && g.name.toLowerCase().includes(search.trim().toLowerCase()))
      .sort((a, b) => a.name.localeCompare(b.name)),
  );
</script>

<aside
  class="pool"
  aria-label={t("Spiele")}
  ondragover={(e) => e.dataTransfer?.types.includes(SLOT_MIME) && e.preventDefault()}
  ondrop={(e) => drag.dropOnPool(e)}>
  <h2>{t("Spiele")}</h2>
  <input class="input" type="search" placeholder={t("Suchen …")} bind:value={search} />
  <p class="muted small">{t("Ein Spiel darf in mehreren Feldern und Boards stehen. Zum Entfernen hierher zurückziehen.")}</p>
  <ul class="scroll">
    {#each pool as g (g.id)}
      <li draggable="true" ondragstart={(e) => drag.dragGame(e, g.id)}>
        <span class="mini"><Cover game={g} showBadge={false} radius={5} /></span>
        <span class="pname" title={g.name}>{g.name}</span>
      </li>
    {/each}
  </ul>
</aside>

<style>
  .pool {
    width: 320px;
    flex-shrink: 0;
    box-sizing: border-box;
    padding: 36px 20px 20px;
    border-left: 1px solid var(--border);
    background: var(--bg-raised);
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
  }
  .pool h2 {
    font-size: 20px;
  }
  .small {
    font-size: 13px;
    margin: 0;
  }
  .pool ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex: 1;
    min-height: 0;
  }
  .pool li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 6px 8px;
    border-radius: 10px;
    background: var(--surface);
    cursor: grab;
  }
  .pool li:hover {
    background: var(--surface-2);
  }
  .mini {
    width: 30px;
    flex-shrink: 0;
  }
  .mini :global(.cover) {
    box-shadow: none;
  }
  .mini :global(.title) {
    display: none;
  }
  .pname {
    font-size: 14px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
