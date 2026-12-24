<script lang="ts">
  import { t } from "#lib/i18n.svelte.ts";
  import { app } from "#lib/state.svelte.ts";
  import { formatBytes, formatPlaytime, relativeDay } from "#lib/format.ts";
  import { platformLabel, type Game } from "#lib/types.ts";
  import Cover from "./Cover.svelte";
  import { dragGames, selection } from "#lib/selection.svelte.ts";
  import SelectBox from "./SelectBox.svelte";
  import StatusIcon from "./StatusIcon.svelte";

  let { games }: { games: Game[] } = $props();
</script>

<table class:selecting={selection.active}>
  <thead>
    <tr>
      <th class="c-name" colspan="2">{t("Name")}</th>
      <th>{t("Plattform")}</th>
      <th class="c-genre">{t("Genre")}</th>
      <th class="num">{t("Spielzeit")}</th>
      <th>{t("Zuletzt gespielt")}</th>
      <th class="num">{t("Starts")}</th>
      <th class="num">{t("Größe")}</th>
      <th><span class="sr-only">{t("Aktion")}</span></th>
    </tr>
  </thead>
  <tbody>
    {#each games as g (g.id)}
      <tr
        class="selectable"
        class:selected={selection.ids.has(g.id)}
        draggable="true"
        ondragstart={(e) => dragGames(e, g)}
        onclick={(e) => selection.click(e, g.id)}>
        <td class="thumb"><Cover game={g} showBadge={false} radius={6} /><span class="select"><SelectBox game={g} /></span></td>
        <td class="c-name">
          <button class="link" aria-pressed={selection.active ? selection.ids.has(g.id) : undefined} onclick={(e) => { e.stopPropagation(); selection.click(e, g.id); }}>
            {#if g.favorite}<span class="fav" aria-label={t("Favorit")}>★</span>{/if}{g.name}
          </button>
          <StatusIcon status={g.status} />
          {#if !g.installed}<span class="tags">{t("Nicht installiert")}</span>{:else if g.tags.length}<span class="tags">{g.tags.join(" · ")}</span>{/if}
        </td>
        <td>{platformLabel(g.platform)}</td>
        <td class="muted c-genre">{g.genre ?? "–"}</td>
        <td class="num">{formatPlaytime(g.playtimeSecs)}</td>
        <td class:running={app.running.includes(g.id)}>{app.running.includes(g.id) ? t("Läuft gerade") : relativeDay(g.lastPlayed)}</td>
        <td class="num">{g.playCount}</td>
        <td class="num" class:muted={g.sizeBytes === null}>{g.sizeBytes === null ? "–" : formatBytes(g.sizeBytes)}</td>
        <td class="act">
          <button class="btn primary" onclick={(e) => { e.stopPropagation(); app.launch(g.id); }} disabled={selection.active}>{t("Spielen")}</button>
        </td>
      </tr>
    {/each}
  </tbody>
</table>

<style>
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 14px;
  }
  th {
    text-align: left;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.8px;
    text-transform: uppercase;
    color: var(--text-muted);
    padding: 0 12px 10px;
    border-bottom: 1px solid var(--border);
  }
  td {
    padding: 8px 12px;
    border-bottom: 1px solid var(--border);
    white-space: nowrap;
  }
  tbody tr {
    cursor: pointer;
  }
  tbody tr:hover {
    background: var(--surface);
  }
  .selecting {
    user-select: none;
  }
  tr.selected,
  tr.selected:hover {
    background: color-mix(in srgb, var(--accent) 16%, transparent);
  }
  .select {
    position: absolute;
    left: 19px;
    top: 50%;
    transform: translateY(-50%);
  }
  .thumb {
    position: relative;
    width: 52px;
    padding-right: 0;
  }
  .thumb :global(.cover) {
    width: 40px;
    box-shadow: none;
  }
  .thumb :global(.title) {
    display: none;
  }
  .c-name {
    width: 40%;
    white-space: normal;
  }
  .link {
    border: 0;
    background: none;
    padding: 0;
    font-weight: 600;
    font-size: 15px;
    text-align: left;
  }
  .tags {
    display: block;
    font-size: 12px;
    color: var(--text-muted);
    margin-top: 2px;
  }
  .fav {
    color: var(--star);
    margin-right: 6px;
  }
  .num {
    text-align: right;
  }
  .running {
    color: var(--accent);
    font-weight: 600;
  }
  .act {
    text-align: right;
  }
  .act .btn {
    padding: 7px 14px;
  }
  /* Small windows: the genre makes room, or "play" would be cut off. */
  @media (max-width: 1250px) {
    .c-genre {
      display: none;
    }
  }
</style>
