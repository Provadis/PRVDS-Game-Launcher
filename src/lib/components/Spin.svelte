<script lang="ts">
  // "What should I play today?": covers rush past and stop at one game.
  import { onMount, tick } from "svelte";
  import { prefersReducedMotion } from "svelte/motion";
  import { api } from "#lib/api.ts";
  import { t } from "#lib/i18n.svelte.ts";
  import { app } from "#lib/state.svelte.ts";
  import { emptyQuery, type Game } from "#lib/types.ts";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";

  let { onclose }: { onclose: () => void } = $props();

  const LENGTH = 36;
  /** Where it stops; some more follow so the strip does not end there. */
  const STOP = LENGTH - 5;
  const STEP = 166;
  const TIME = 4200;

  /** "all", "new" (unplayed), "g<genre>" or "c<collection id>". */
  let from = $state("all");
  let strip = $state<{ key: string; game: Game }[]>([]);
  let rolling = $state(false);
  let moved = $state(false);
  let winner = $state<Game | null>(null);
  let empty = $state(false);
  let dialog: HTMLElement;
  let round = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;

  let genres = $derived.by(() => {
    const seen = new Map<string, string>();
    for (const g of app.games)
      if (g.installed && !g.hidden)
        for (const x of (g.genre ?? "").split(",")) if (x.trim()) seen.set(x.trim().toLowerCase(), x.trim());
    return [...seen.values()].sort((a, b) => a.localeCompare(b));
  });

  async function pool(): Promise<Game[]> {
    const q = emptyQuery();
    if (from === "new") q.played = "neverPlayed";
    else if (from[0] === "g") q.genre = from.slice(1);
    else if (from[0] === "c") q.collection = Number(from.slice(1));
    const ids = await api.queryGames(q);
    return ids.flatMap((id) => app.byId.get(id) ?? []).filter((g) => g.installed);
  }

  const any = <T,>(list: T[]) => list[Math.floor(Math.random() * list.length)];

  async function spin() {
    const mine = ++round;
    clearTimeout(timer);
    const before = winner?.id;
    let games: Game[];
    try {
      games = await pool();
    } catch (e) {
      app.error(e);
      return;
    }
    if (mine !== round) return;
    winner = null;
    empty = games.length === 0;
    rolling = moved = false;
    strip = [];
    if (empty) return;
    // "Again" should not end at the same game.
    const others = games.filter((g) => g.id !== before);
    const pick = any(others.length ? others : games);
    const list: Game[] = [];
    for (let i = 0; i < LENGTH; i++) {
      const next = games.filter((g) => g !== list[i - 1] && (i !== STOP - 1 || g !== pick));
      list.push(i === STOP ? pick : any(next.length ? next : games));
    }
    strip = list.map((game, i) => ({ key: `${mine}-${i}`, game }));
    if (prefersReducedMotion.current || games.length === 1) {
      moved = true;
      winner = pick;
      return;
    }
    await tick();
    // The strip has to be drawn at its start once, or it would not move.
    dialog.getBoundingClientRect();
    rolling = moved = true;
    timer = setTimeout(() => {
      rolling = false;
      winner = pick;
    }, TIME);
  }

  onMount(() => {
    dialog.focus();
    spin();
    return () => {
      round++;
      clearTimeout(timer);
    };
  });

  function play(g: Game) {
    onclose();
    app.launch(g.id);
  }
</script>

<svelte:window onkeydown={(e) => { if (e.key === "Escape") { e.preventDefault(); onclose(); } }} />

<div class="backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="spin-title" tabindex="-1" bind:this={dialog}>
    <header>
      <h2 id="spin-title">{t("Was spiele ich heute?")}</h2>
      <label>
        <span class="muted">{t("Auswahl")}</span>
        <select bind:value={from} onchange={spin}>
          <option value="all">{t("Alle installierten Spiele")}</option>
          <option value="new">{t("Nur ungespielte")}</option>
          {#if genres.length}
            <optgroup label={t("Genres")}>
              {#each genres as g (g)}<option value={`g${g}`}>{g}</option>{/each}
            </optgroup>
          {/if}
          {#if app.collections.length}
            <optgroup label={t("Sammlungen")}>
              {#each app.collections as c (c.id)}<option value={`c${c.id}`}>{c.name}</option>{/each}
            </optgroup>
          {/if}
        </select>
      </label>
      <button class="btn icon" onclick={onclose} aria-label={t("Schließen")}><Icon name="close" size={18} /></button>
    </header>

    <div class="window" class:done={winner}>
      {#if empty}
        <p class="muted">{t("Kein installiertes Spiel passt dazu.")}</p>
      {:else}
        <div class="strip" class:rolling style:--time="{TIME}ms" style:transform="translateX({moved ? -STOP * STEP : 0}px)" aria-hidden="true">
          {#each strip as s, i (s.key)}
            <span class="item" class:winner={winner && i === STOP}><Cover game={s.game} showBadge={false} /></span>
          {/each}
        </div>
      {/if}
    </div>

    <div class="result" role="status">
      {#if winner}
        <h3>{winner.name}</h3>
        <div class="row">
          <button class="btn big" onclick={spin}><Icon name="dice" />{t("Noch mal")}</button>
          <button class="btn big" onclick={() => { onclose(); app.openGame(winner!.id); }}>{t("Details")}</button>
          <button class="btn big primary" onclick={() => play(winner!)}>
            <svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="currentColor"><path d="M7 4v16l13-8z" /></svg>{t("Spielen")}
          </button>
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 60;
    background: rgba(5, 6, 8, 0.78);
    display: grid;
    place-items: center;
    padding: 24px;
  }
  .dialog {
    width: min(900px, 100%);
    padding: 28px 0;
    border-radius: 22px;
    background: var(--bg-raised);
    border: 1px solid var(--border-strong);
    box-shadow: 0 30px 80px rgba(0, 0, 0, 0.6);
    display: flex;
    flex-direction: column;
    gap: 24px;
    outline: none;
  }
  header {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 0 28px;
  }
  h2 {
    flex: 1;
    font-size: 24px;
  }
  label {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 14px;
  }
  select {
    max-width: 260px;
    padding: 9px 12px;
    border-radius: 10px;
    border: 1px solid var(--border-strong);
    background: var(--surface-2);
    color: var(--text);
  }
  .window {
    position: relative;
    height: 270px;
    overflow: hidden;
    display: grid;
    align-items: center;
    mask-image: linear-gradient(90deg, transparent, #000 18%, #000 82%, transparent);
  }
  .window p {
    margin: 0;
    text-align: center;
  }
  .strip {
    position: absolute;
    /* The first cover starts in the middle. */
    left: calc(50% - 75px);
    display: flex;
    gap: 16px;
  }
  .rolling {
    transition: transform var(--time) cubic-bezier(0.12, 0.6, 0.08, 1);
    will-change: transform;
  }
  .item {
    width: 150px;
    flex-shrink: 0;
    transition:
      opacity 0.35s,
      scale 0.35s;
  }
  .done .item {
    opacity: 0.28;
  }
  .done .item.winner {
    opacity: 1;
    scale: 1.1;
  }
  .result {
    min-height: 116px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 18px;
    padding: 0 28px;
    text-align: center;
  }
  h3 {
    font-family: var(--font-display);
    font-size: 30px;
    margin: 0;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 12px;
  }
  @media (prefers-reduced-motion: reduce) {
    .item {
      transition: none;
    }
  }
</style>
