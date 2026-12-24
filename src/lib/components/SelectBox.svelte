<script lang="ts">
  // For the mouse only: with the keyboard, the "select" button makes the
  // games themselves markable.
  import { t } from "#lib/i18n.svelte.ts";
  import { selection } from "#lib/selection.svelte.ts";
  import type { Game } from "#lib/types.ts";
  import Icon from "./Icon.svelte";

  let { game }: { game: Game } = $props();
  let on = $derived(selection.ids.has(game.id));
</script>

<button
  class="box"
  class:on
  class:show={selection.active}
  tabindex="-1"
  role="checkbox"
  aria-checked={on}
  aria-label={t("{name} auswählen", { name: game.name })}
  onclick={(e) => {
    e.stopPropagation();
    if (e.shiftKey) selection.range(game.id);
    else selection.toggle(game.id);
  }}>
  {#if on}<Icon name="check" size={15} stroke={3.2} />{/if}
</button>

<style>
  .box {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border-radius: 8px;
    border: 2px solid rgba(255, 255, 255, 0.75);
    background: rgba(10, 11, 14, 0.6);
    color: var(--on-accent);
    opacity: 0;
    transition: opacity 0.15s;
  }
  :global(.selectable:hover) .box,
  .box.show {
    opacity: 1;
  }
  .box.on {
    border-color: var(--accent);
    background: var(--accent);
  }
</style>
