<script lang="ts">
  import { t } from "#lib/i18n.svelte.ts";
  import { app } from "#lib/state.svelte.ts";
  import { formatPlaytime, relativeDay } from "#lib/format.ts";
  import type { Game } from "#lib/types.ts";
  import Cover from "./Cover.svelte";
  import { dragGames, selection } from "#lib/selection.svelte.ts";
  import SelectBox from "./SelectBox.svelte";
  import Tilt from "./Tilt.svelte";
  import StatusIcon from "./StatusIcon.svelte";

  let { games, size = 200 }: { games: Game[]; size?: number } = $props();

  function meta(g: Game) {
    if (app.running.includes(g.id)) return t("Läuft gerade");
    if (!g.installed) return t("Nicht installiert");
    if (!g.lastPlayed) return t("Noch nicht gespielt");
    return `${formatPlaytime(g.playtimeSecs)} · ${relativeDay(g.lastPlayed)}`;
  }
</script>

<ul class="grid" class:selecting={selection.active} style="--size: {size}px">
  {#each games as g (g.id)}
    <li
      class="card selectable"
      class:selected={selection.ids.has(g.id)}
      class:uninstalled={!g.installed}
      draggable="true"
      ondragstart={(e) => dragGames(e, g)}>
      <Tilt off={selection.active} degrees={7} zoom={1.03}>
        <button
          class="cover-btn"
          onclick={(e) => selection.click(e, g.id)}
          aria-pressed={selection.active ? selection.ids.has(g.id) : undefined}
          aria-label={selection.active ? t("{name} auswählen", { name: g.name }) : t("{name} öffnen", { name: g.name })}>
          <Cover game={g} />
          <span class="status"><StatusIcon status={g.status} /></span>
        </button>
        {#snippet overlay()}
          <span class="select"><SelectBox game={g} /></span>
          <button class="play" onclick={() => app.launch(g.id)} aria-label={t("{name} spielen", { name: g.name })} title={t("Spielen")}>
            <svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="currentColor"><path d="M7 4v16l13-8z" /></svg>
          </button>
        {/snippet}
      </Tilt>
      <div class="info">
        <span class="name" title={g.name}>
          {#if g.favorite}<span class="fav" aria-label={t("Favorit")}>★</span>{/if}{g.name}
        </span>
        <span class="meta" class:running={app.running.includes(g.id)}>{meta(g)}</span>
      </div>
    </li>
  {/each}
</ul>

<style>
  .grid {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(var(--size), 1fr));
    gap: 32px 24px;
  }
  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }
  .status {
    position: absolute;
    top: calc(var(--size) * 0.07);
    right: calc(var(--size) * 0.07);
  }
  .cover-btn {
    position: relative;
    padding: 0;
    border: 0;
    background: none;
    border-radius: 14px;
    display: block;
    width: 100%;
  }
  /* The leaning cover lies over its neighbours. */
  .card:hover,
  .card:has(:focus-visible) {
    z-index: 1;
  }
  .play {
    position: absolute;
    right: 12px;
    bottom: 12px;
    width: 48px;
    height: 48px;
    border-radius: 999px;
    border: 0;
    background: var(--accent);
    color: var(--on-accent);
    display: grid;
    place-items: center;
    opacity: 0;
    transform: translateY(6px);
    transition: opacity 0.18s, transform 0.18s;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.45);
  }
  .card:hover .play,
  .play:focus-visible {
    opacity: 1;
    transform: none;
  }
  .select {
    position: absolute;
    left: 12px;
    bottom: 12px;
  }
  .selecting {
    user-select: none;
  }
  .selecting .play {
    display: none;
  }
  .selected .cover-btn {
    outline: 3px solid var(--accent);
    outline-offset: 3px;
  }
  .info {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 0 2px;
    min-width: 0;
  }
  .name {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .fav {
    color: var(--star);
    margin-right: 6px;
  }
  .meta {
    font-size: 13px;
    color: var(--text-muted);
  }
  .uninstalled .cover-btn {
    opacity: 0.45;
    filter: grayscale(0.8);
  }
  .meta.running {
    color: var(--accent);
    font-weight: 600;
  }
</style>
