<script lang="ts">
  // Lets a cover lean towards the pointer, with a light that follows it.
  // Only transforms and opacity change, at most once per frame.
  import type { Snippet } from "svelte";
  import { prefersReducedMotion } from "svelte/motion";

  let {
    children,
    overlay,
    degrees = 10,
    zoom = 1.06,
    radius = 14,
    off = false,
  }: {
    children: Snippet;
    /** Lies on top and stays put, so a button does not move away. */
    overlay?: Snippet;
    degrees?: number;
    zoom?: number;
    radius?: number;
    off?: boolean;
  } = $props();

  let still = $derived(off || prefersReducedMotion.current);
  let root: HTMLElement;
  let active = $state(false);
  let frame = 0;
  let pointer = { x: 0, y: 0 };

  function move(e: PointerEvent) {
    if (still || e.pointerType === "touch") return;
    pointer = { x: e.clientX, y: e.clientY };
    active = true;
    frame ||= requestAnimationFrame(() => {
      frame = 0;
      // The frame does not lean itself, so this does not wobble.
      const r = root.getBoundingClientRect();
      const x = Math.min(1, Math.max(0, (pointer.x - r.left) / r.width)) - 0.5;
      const y = Math.min(1, Math.max(0, (pointer.y - r.top) / r.height)) - 0.5;
      root.style.setProperty("--rx", `${(-y * 2 * degrees).toFixed(2)}deg`);
      root.style.setProperty("--ry", `${(x * 2 * degrees).toFixed(2)}deg`);
      root.style.setProperty("--lx", `${(x * 50).toFixed(1)}%`);
      root.style.setProperty("--ly", `${(y * 50).toFixed(1)}%`);
    });
  }

  function leave() {
    cancelAnimationFrame(frame);
    frame = 0;
    active = false;
  }

  // The cover may go while it still leans, e.g. when it opens a game.
  $effect(() => () => cancelAnimationFrame(frame));
</script>

<div class="tilt" class:active={active && !still} class:still role="presentation" bind:this={root} style="--zoom: {zoom}; --radius: {radius}px" onpointermove={move} onpointerleave={leave}>
  <div class="lean">
    <span class="shadow"></span>
    {@render children()}
    <span class="clip"><span class="light"></span></span>
  </div>
  {@render overlay?.()}
</div>

<style>
  .tilt {
    position: relative;
    height: 100%;
    perspective: 700px;
  }
  .lean {
    position: relative;
    height: 100%;
    border-radius: var(--radius);
    transition: transform 0.45s cubic-bezier(0.2, 0.8, 0.3, 1);
  }
  .active .lean {
    transform: rotateX(var(--rx, 0deg)) rotateY(var(--ry, 0deg)) scale(var(--zoom));
    /* Short, so it follows the pointer without jumping on entry. */
    transition-duration: 0.12s;
    transition-timing-function: ease-out;
  }
  /* With the keyboard: larger, but level. */
  .tilt:not(.still):not(.active):has(:global(:focus-visible)) .lean {
    transform: scale(var(--zoom));
  }
  .shadow,
  .clip {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    pointer-events: none;
  }
  .shadow {
    box-shadow: 0 22px 44px rgb(0 0 0 / 0.6);
    opacity: 0;
    transition: opacity 0.3s;
  }
  .clip {
    overflow: hidden;
  }
  .light {
    position: absolute;
    inset: -50%;
    background: radial-gradient(closest-side, rgb(255 255 255 / 0.32), rgb(255 255 255 / 0.08) 45%, transparent 70%);
    opacity: 0;
    transition: opacity 0.3s;
  }
  .active .shadow {
    opacity: 1;
  }
  .active .light {
    opacity: 1;
    transform: translate(var(--lx, 0), var(--ly, 0));
  }
</style>
