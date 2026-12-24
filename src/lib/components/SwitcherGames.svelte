<script lang="ts">
  // The games of a switcher on a board, to take single ones out.
  import { t } from "#lib/i18n.svelte.ts";
  import { FLOWS, sizesFor, type Flow, type Game, type TileSize } from "#lib/types.ts";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";

  let {
    games,
    flow,
    size,
    onflow,
    onsize,
    ontake,
    onsplit,
    onclose,
  }: {
    games: Game[];
    flow: Flow;
    size: TileSize;
    onflow: (flow: Flow) => void;
    onsize: (size: TileSize) => void;
    ontake: (game: Game) => void;
    onsplit: () => void;
    onclose: () => void;
  } = $props();

  let popup: HTMLElement;

  function onPointer(e: PointerEvent) {
    // The button that opened it closes it itself.
    const el = e.target as HTMLElement;
    if (!popup.contains(el) && !el.closest("[aria-expanded=true]")) onclose();
  }
</script>

<svelte:window
  onpointerdown={onPointer}
  onkeydowncapture={(e) => {
    // Escape would leave the edit mode otherwise.
    if (e.key === "Escape") {
      e.stopPropagation();
      onclose();
    }
  }} />

<div class="popup" role="dialog" aria-label={t("Spiele im Switcher")} bind:this={popup}>
  <h3>{t("Darstellung")}</h3>
  <div class="flows" role="radiogroup" aria-label={t("Darstellung")}>
    {#each FLOWS as f (f.id)}
      <button role="radio" aria-checked={flow === f.id} class:on={flow === f.id} onclick={() => onflow(f.id)}><Icon name={f.icon} size={20} />{t(f.label)}</button>
    {/each}
  </div>
  <h3>{t("Größe")}</h3>
  <div class="flows" role="radiogroup" aria-label={t("Größe")}>
    {#each sizesFor(flow) as s (s.id)}
      <button role="radio" aria-checked={size === s.id} class:on={size === s.id} onclick={() => onsize(s.id)}><Icon name={s.icon} size={20} />{t(s.label)}</button>
    {/each}
  </div>
  {#if flow !== "single"}
    <p>{t("Oder das Band an seiner Ecke auf jede Länge ziehen.")}</p>
  {/if}
  <h3>{t("Spiele im Switcher")}</h3>
  <ul class="scroll">
    {#each games as g (g.id)}
      <li>
        <span class="mini"><Cover game={g} showBadge={false} radius={4} title={false} /></span>
        <span class="name" title={g.name}>{g.name}</span>
        <button onclick={() => ontake(g)} aria-label={t("{name} aus dem Switcher herausnehmen", { name: g.name })} title={t("Herausnehmen, bleibt im Feld")}><Icon name="close" size={14} /></button>
      </li>
    {/each}
  </ul>
  <p>{t("Weitere Spiele aus der Liste rechts auf den Switcher ziehen.")}</p>
  <button class="btn" onclick={onsplit}>{t("Switcher auflösen")}</button>
</div>

<style>
  .popup {
    position: absolute;
    top: 44px;
    right: 8px;
    z-index: 6;
    width: 300px;
    padding: 14px;
    border-radius: 14px;
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    box-shadow: 0 16px 40px rgb(0 0 0 / 0.55);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  h3 {
    margin: 0;
    font-size: 15px;
  }
  .flows {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 6px;
  }
  .flows button {
    padding: 9px 4px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background: none;
    font-size: 12px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
  }
  .flows button:hover {
    background: var(--surface-3);
  }
  .flows button.on {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 200px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 14px;
  }
  .mini {
    width: 26px;
    flex-shrink: 0;
  }
  .mini :global(.cover) {
    box-shadow: none;
  }
  .name {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  li button {
    width: 26px;
    height: 26px;
    padding: 0;
    border: 0;
    border-radius: 8px;
    background: none;
    color: var(--text-muted);
    display: grid;
    place-items: center;
  }
  li button:hover {
    background: var(--surface-3);
    color: var(--text);
  }
  p {
    margin: 0;
    font-size: 13px;
    color: var(--text-muted);
  }
</style>
