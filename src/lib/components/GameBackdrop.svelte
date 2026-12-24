<script lang="ts">
  // Fades a game's background picture in over a board's own background.
  // Each picture is loaded first, then drawn once onto a small canvas,
  // blurred and darkened. So fading only changes the opacity, and nothing
  // large stays in memory.
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { auraOf, rgba } from "#lib/aura.ts";
  import type { Game } from "#lib/types.ts";

  let {
    game,
    shown = $bindable(false),
    covered = $bindable(false),
  }: {
    game: Game | null;
    /** Whether a picture is there or fading in. */
    shown?: boolean;
    /** Whether the board's own background is out of sight. */
    covered?: boolean;
  } = $props();

  const FADE = 550;
  const WIDTH = 640;

  let host: HTMLElement;

  async function paint(g: Game): Promise<HTMLCanvasElement | null> {
    const picture = g.heroPath ? await load(convertFileSrc(g.heroPath)) : null;
    const canvas = document.createElement("canvas");
    canvas.width = WIDTH;
    canvas.height = picture ? Math.max(1, Math.round((WIDTH * picture.naturalHeight) / picture.naturalWidth)) : 400;
    const { width: w, height: h } = canvas;
    const ctx = canvas.getContext("2d", { alpha: false });
    if (!ctx) return null;
    if (picture) {
      ctx.filter = "blur(4px)";
      // Larger than the canvas, so the blur has no dark rim.
      ctx.drawImage(picture, -w * 0.03, -h * 0.03, w * 1.06, h * 1.06);
      ctx.filter = "none";
      // Dark enough for white text on a white picture.
      ctx.fillStyle = "rgb(8 9 12 / 0.56)";
    } else {
      const colour = await auraOf(g);
      ctx.fillStyle = "#0b0d12";
      ctx.fillRect(0, 0, w, h);
      const glow = ctx.createRadialGradient(w * 0.75, h * 0.2, 0, w * 0.75, h * 0.2, w * 0.95);
      glow.addColorStop(0, rgba(colour, 0.75));
      glow.addColorStop(0.5, rgba(colour, 0.35));
      glow.addColorStop(1, rgba(colour, 0.08));
      ctx.fillStyle = glow;
    }
    ctx.fillRect(0, 0, w, h);
    return canvas;
  }

  async function load(src: string): Promise<HTMLImageElement | null> {
    const img = new Image();
    img.src = src;
    try {
      await img.decode();
      return img;
    } catch {
      // Deleted or broken file: the cover's colour takes over.
      return null;
    }
  }

  function show(canvas: HTMLCanvasElement) {
    if (!shown && getComputedStyle(host).opacity === "0") host.replaceChildren();
    const first = !host.firstChild;
    host.append(canvas);
    shown = true;
    // The first one fades in with the whole layer.
    if (first) return;
    const fade = canvas.animate([{ opacity: 0 }, { opacity: 1 }], { duration: FADE, easing: "ease-in-out" });
    fade.onfinish = () => {
      // Hidden below this one from now on.
      while (canvas.previousSibling) canvas.previousSibling.remove();
      settle();
    };
  }

  function settle() {
    if (getComputedStyle(host).opacity === "1") covered = shown;
    else if (!shown && !host.getAnimations().length) host.replaceChildren();
  }

  $effect(() => {
    if (!game) {
      shown = covered = false;
      return;
    }
    let stale = false;
    paint(game).then((canvas) => {
      if (!stale && canvas) show(canvas);
    });
    return () => (stale = true);
  });
</script>

<div class="host" class:shown aria-hidden="true" bind:this={host} ontransitionend={settle} style="--fade: {FADE}ms"></div>

<style>
  .host {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
    opacity: 0;
    transition: opacity var(--fade) ease-in-out;
  }
  .host.shown {
    opacity: 1;
  }
  .host :global(canvas) {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
