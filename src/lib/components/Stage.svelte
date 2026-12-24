<script lang="ts">
  // The stage above the library: the game played last, then suggestions that
  // take turns.
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { fade, fly } from "svelte/transition";
  import { prefersReducedMotion } from "svelte/motion";
  import { attention } from "#lib/attention.svelte.ts";
  import { formatPlaytime, placeholderColors, relativeDay } from "#lib/format.ts";
  import { t } from "#lib/i18n.svelte.ts";
  import { readPref } from "#lib/prefs.ts";
  import { app } from "#lib/state.svelte.ts";
  import { reasonLabel, suggestions } from "#lib/suggestions.svelte.ts";
  import { coverAccent } from "#lib/theme.svelte.ts";
  import { platformLabel, type Game } from "#lib/types.ts";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";
  import Spin from "./Spin.svelte";

  const accent = coverAccent(() => slide?.game);

  const STAY = 8000;

  let { continueGame }: { continueGame: Game | null } = $props();

  type Slide = { game: Game; eyebrow: string; meta: string };

  const enabled = readPref("suggestions") !== "false";
  let still = $derived(prefersReducedMotion.current);
  let hovered = $state(false);
  let focused = $state(false);
  let spinning = $state(false);

  function meta(g: Game): string {
    const parts = g.lastPlayed ? [relativeDay(g.lastPlayed)] : [];
    if (g.playtimeSecs > 0) parts.push(t("{time} gespielt", { time: formatPlaytime(g.playtimeSecs) }));
    else if (g.genre) parts.push(g.genre);
    return [...parts, platformLabel(g.platform)].join(" · ");
  }

  let slides = $derived.by(() => {
    const out: Slide[] = [];
    if (continueGame) out.push({ game: continueGame, eyebrow: t("Weiterspielen"), meta: meta(continueGame) });
    if (!enabled) return out;
    for (const s of suggestions.list) {
      const game = app.byId.get(s.gameId);
      if (!game || game.hidden || !game.installed || game.id === continueGame?.id) continue;
      out.push({ game, eyebrow: reasonLabel(s.reason, game) || t("Vorschlag"), meta: meta(game) });
    }
    return out;
  });

  /** By game, so a change of the list does not swap what is shown. */
  let shownId = $state<number | null>(null);
  let index = $derived(Math.max(0, slides.findIndex((s) => s.game.id === shownId)));
  let slide = $derived(slides[index] as Slide | undefined);
  /** The slide the user asked for last, while its picture loads. */
  let wanted = 0;

  const picture = (g: Game) => {
    const path = g.heroPath ?? g.coverPath;
    return path ? convertFileSrc(path) : null;
  };

  /** Shows a slide once its picture is there, so nothing flashes. */
  async function show(i: number) {
    const next = slides[(i + slides.length) % slides.length];
    if (!next) return;
    const mine = ++wanted;
    const src = picture(next.game);
    if (src) {
      const img = new Image();
      img.src = src;
      await Promise.race([img.decode().catch(() => {}), new Promise((r) => setTimeout(r, 1500))]);
    }
    if (mine === wanted) shownId = next.game.id;
  }

  onMount(() => {
    if (enabled) suggestions.load();
  });

  let playing = $derived(attention.here && app.running.length === 0 && !app.launching && !app.quickOpen && !spinning);

  $effect(() => {
    if (!playing || still || hovered || focused || slides.length < 2) return;
    const now = index;
    const timer = setTimeout(() => {
      show(now + 1);
      // The window may have been open overnight.
      if (now + 1 >= slides.length) suggestions.load();
    }, STAY);
    return () => clearTimeout(timer);
  });

  async function renew() {
    await suggestions.renew();
    show(continueGame ? 1 : 0);
  }

  const time = (ms: number) => (still ? 0 : ms);
</script>

{#if slide}
  {@const game = slide.game}
  <section
    class="stage follows-cover"
    style={accent.style}
    class:paused={!playing}
    aria-label={slide.eyebrow}
    onmouseenter={() => (hovered = true)}
    onmouseleave={() => (hovered = false)}
    onfocusin={(e) => (focused = (e.target as HTMLElement).matches(":focus-visible"))}
    onfocusout={() => (focused = false)}>
    {#key game.id}
      {@const colors = placeholderColors(game.name)}
      <div class="picture" style="--a: {colors[0]}; --b: {colors[1]}" in:fade={{ duration: time(900) }} out:fade={{ duration: time(900), delay: time(300) }}>
        {#if game.heroPath}
          <img class:zoom={!still && slides.length > 1} src={convertFileSrc(game.heroPath)} alt="" />
        {:else if game.coverPath}
          <img class="blurred" src={convertFileSrc(game.coverPath)} alt="" />
          <span class="cover"><Cover {game} showBadge={false} /></span>
        {/if}
      </div>
    {/key}
    <div class="shade"></div>
    {#key game.id}
      <div class="content" out:fade={{ duration: time(200) }}>
        <div class="text">
          <span class="eyebrow" in:fly={{ y: 18, duration: time(500), delay: time(200) }}>{slide.eyebrow}</span>
          <h1 in:fly={{ y: 24, duration: time(550), delay: time(280) }}>{game.name}</h1>
          <span class="meta" in:fly={{ y: 18, duration: time(500), delay: time(380) }}>{slide.meta}</span>
        </div>
        <div class="actions" in:fly={{ y: 18, duration: time(500), delay: time(460) }}>
          <button class="btn big" onclick={() => app.openGame(game.id)}>{t("Details")}</button>
          <button class="btn big primary" onclick={() => app.launch(game.id)}>
            <svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="currentColor"><path d="M7 4v16l13-8z" /></svg>
            {t("Spielen")}
          </button>
        </div>
      </div>
    {/key}
    {#if enabled}
      <div class="controls">
        {#if slides.length > 1}
          <button class="round" onclick={() => show(index - 1)} aria-label={t("Vorheriger Vorschlag")}><Icon name="chevronLeft" size={18} /></button>
          <span class="dots">
            {#each slides as s, i (s.game.id)}
              <button class:on={i === index} aria-current={i === index} aria-label={s.game.name} title={s.game.name} onclick={() => show(i)}></button>
            {/each}
          </span>
          <button class="round" onclick={() => show(index + 1)} aria-label={t("Nächster Vorschlag")}><Icon name="chevronRight" size={18} /></button>
          <button class="round" onclick={renew} aria-label={t("Neue Vorschläge")} title={t("Neue Vorschläge")}><Icon name="refresh" size={16} /></button>
        {/if}
        <button class="pick" onclick={() => (spinning = true)}><Icon name="dice" size={17} />{t("Was spiele ich heute?")}</button>
      </div>
    {/if}
  </section>
{/if}

{#if spinning}<Spin onclose={() => (spinning = false)} />{/if}

<style>
  .stage {
    position: relative;
    flex-shrink: 0;
    height: clamp(250px, 30vh, 380px);
    border-radius: 20px;
    overflow: hidden;
    background: #0a0b0e;
    /* Changes in here never lay out the library below. */
    contain: strict;
  }
  .picture {
    position: absolute;
    inset: 0;
    overflow: hidden;
    background: linear-gradient(115deg, var(--a) 0%, var(--b) 70%);
  }
  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: center 30%;
  }
  .zoom {
    animation: zoom 10s ease-out both;
    will-change: transform;
  }
  .paused .zoom {
    animation-play-state: paused;
  }
  @keyframes zoom {
    to {
      transform: scale(1.07);
    }
  }
  .blurred {
    filter: blur(40px) saturate(1.2);
    transform: scale(1.25);
  }
  .cover {
    position: absolute;
    right: 38%;
    top: 50%;
    width: 150px;
    transform: translateY(-50%) rotate(4deg);
  }
  @media (max-width: 1350px) {
    .cover {
      display: none;
    }
  }
  .shade {
    position: absolute;
    inset: 0;
    background:
      linear-gradient(0deg, rgba(10, 11, 14, 0.45) 0%, rgba(10, 11, 14, 0) 50%),
      linear-gradient(90deg, rgba(10, 11, 14, 0.85) 0%, rgba(10, 11, 14, 0.35) 55%, rgba(10, 11, 14, 0.1) 100%);
  }
  .content {
    position: absolute;
    inset: auto 0 0;
    padding: 36px 48px;
    display: flex;
    align-items: flex-end;
    gap: 24px;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 12px;
    flex: 1;
    min-width: 0;
  }
  .eyebrow {
    font-size: 13px;
    font-weight: 600;
    letter-spacing: 1.4px;
    text-transform: uppercase;
    color: #f2d7b8;
  }
  h1 {
    font-size: clamp(32px, 3.4vw, 56px);
    line-height: 1.05;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }
  .meta {
    color: #ddd8d2;
  }
  .actions {
    display: flex;
    gap: 12px;
    flex-shrink: 0;
  }
  .actions .btn:not(.primary) {
    background: rgba(14, 15, 18, 0.55);
    border-color: rgba(255, 255, 255, 0.15);
  }
  .controls {
    position: absolute;
    top: 20px;
    right: 20px;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .round,
  .pick {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 36px;
    border: 1px solid rgba(255, 255, 255, 0.14);
    border-radius: 999px;
    background: rgba(14, 15, 18, 0.62);
    color: #fff;
  }
  .round {
    width: 36px;
    padding: 0;
  }
  .pick {
    padding: 0 16px;
    font-size: 14px;
    font-weight: 600;
  }
  .round:hover,
  .pick:hover {
    background: rgba(14, 15, 18, 0.85);
    border-color: rgba(255, 255, 255, 0.35);
  }
  .dots {
    display: flex;
  }
  .dots button {
    width: 20px;
    height: 36px;
    padding: 0;
    border: 0;
    background: none;
    display: grid;
    place-items: center;
  }
  .dots button::before {
    content: "";
    width: 8px;
    height: 8px;
    border-radius: 4px;
    background: rgba(255, 255, 255, 0.5);
    box-shadow: 0 0 3px rgba(0, 0, 0, 0.6);
    transition: width 0.25s;
  }
  .dots button.on::before {
    width: 16px;
    background: #fff;
  }
  @media (prefers-reduced-motion: reduce) {
    .dots button::before {
      transition: none;
    }
  }
</style>
