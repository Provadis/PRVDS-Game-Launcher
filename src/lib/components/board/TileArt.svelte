<!-- The cover of a game on a board, with its name and playtime over it. -->
<script lang="ts">
  import { formatPlaytime, playedLine } from "#lib/format.ts";
  import { t } from "#lib/i18n.svelte.ts";
  import type { Game, TileSize } from "#lib/types.ts";
  import Cover from "../Cover.svelte";

  let { game: g, size = "normal", caption = true }: { game: Game; size?: TileSize; caption?: boolean } = $props();

  let large = $derived(size !== "normal");

  const playtimeOf = (g: Game) =>
    g.playtimeSecs > 0 ? t("{time} gespielt", { time: formatPlaytime(g.playtimeSecs) }) : g.lastPlayed ? "" : t("Noch nie gespielt");
</script>

<Cover game={g} showBadge={false} radius={large ? 14 : 10} fill wide={size === "banner"} title={!large} />
{#if large || caption}
  <span class="caption {size}"><span class="cname">{g.name}</span><span class="cline">{!g.installed ? t("Nicht installiert") : large ? playedLine(g) : playtimeOf(g)}</span></span>
{/if}

<style>
  .caption {
    position: absolute;
    inset: auto 0 0;
    padding: 56px 20px 18px;
    border-radius: 0 0 14px 14px;
    background: linear-gradient(0deg, rgb(8 9 12 / 0.88) 0%, rgb(8 9 12 / 0.55) 55%, transparent 100%);
    display: flex;
    flex-direction: column;
    gap: 5px;
    text-align: left;
    color: #fff;
    pointer-events: none;
  }
  .cname {
    font-family: var(--font-display);
    font-size: 24px;
    font-weight: 600;
    line-height: 1.1;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }
  .cline {
    font-size: 13px;
    color: #e4e2df;
  }
  /* On small covers only while they are pointed at. */
  .caption.normal {
    padding: 44px 12px 12px;
    border-radius: 0 0 10px 10px;
    gap: 2px;
    opacity: 0;
    transition: opacity 0.2s;
  }
  .normal .cname {
    font-size: 15px;
  }
  .normal .cline {
    font-size: 12px;
  }
  :global(.game:not(.band):hover) .caption.normal,
  :global(.pane:hover) .caption.normal,
  :global(.open:focus-visible) .caption.normal {
    opacity: 1;
  }
  /* Room for the buttons below. */
  :global(.editing .several) .caption {
    padding-bottom: 46px;
  }
</style>
