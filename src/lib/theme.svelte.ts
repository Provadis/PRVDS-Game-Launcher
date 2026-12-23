import { auraOf, hslToRgb, rgbToHsl, vivid, type Rgb } from "./aura";
import { readPref, writePref } from "./prefs";
import type { Game } from "./types";

export type ThemeId = "standard" | "tiefsee" | "wald" | "violett" | "glut" | "schwarz";

export interface Theme {
  id: ThemeId;
  /** German text, the key for `t`. */
  label: string;
  bg: string;
  bgRaised: string;
  surface: string;
  surface2: string;
  surface3: string;
  border: string;
  borderStrong: string;
  accent: string;
}

/** The standard theme repeats what `app.css` starts with. */
export const THEMES: Theme[] = [
  { id: "standard", label: "Standard", bg: "#0e0f12", bgRaised: "#121318", surface: "#16181d", surface2: "#1c1f26", surface3: "#262a33", border: "#22252c", borderStrong: "#2c3038", accent: "#8fa8ff" },
  { id: "tiefsee", label: "Tiefsee", bg: "#071318", bgRaised: "#0a181e", surface: "#0e1e26", surface2: "#132731", surface3: "#1b3441", border: "#182e39", borderStrong: "#223b48", accent: "#4fd0e3" },
  { id: "wald", label: "Wald", bg: "#0a120e", bgRaised: "#0d1712", surface: "#121e18", surface2: "#17271f", surface3: "#203429", border: "#1c2e25", borderStrong: "#273b30", accent: "#86d99a" },
  { id: "violett", label: "Violett", bg: "#110b1a", bgRaised: "#160f21", surface: "#1b1429", surface2: "#231a35", surface3: "#302446", border: "#2a203d", borderStrong: "#382b50", accent: "#c79bff" },
  { id: "glut", label: "Glut", bg: "#140c0a", bgRaised: "#1a100d", surface: "#211512", surface2: "#2a1c17", surface3: "#392720", border: "#32221c", borderStrong: "#422e26", accent: "#ff9d5c" },
  { id: "schwarz", label: "Schwarz", bg: "#000000", bgRaised: "#060607", surface: "#0c0c0e", surface2: "#141417", surface3: "#1f1f24", border: "#1c1c20", borderStrong: "#2a2a30", accent: "#d3d8e4" },
];

export function hexToRgb(hex: string): Rgb | null {
  const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex);
  return m && (m.slice(1).map((x) => parseInt(x, 16)) as Rgb);
}
const toHex = (rgb: Rgb) => `#${rgb.map((v) => Math.round(v).toString(16).padStart(2, "0")).join("")}`;

function luminance(rgb: Rgb): number {
  const [r, g, b] = rgb.map((v) => {
    const c = v / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** Contrast of two colours as in WCAG, 1 to 21. */
export function contrast(a: Rgb, b: Rgb): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** Lowest contrast for text. */
const READABLE = 4.5;
/** Above this a colour looks like the plain text next to it. */
const PALEST = 0.86;

/** The same hue, light enough to be text on the theme's lightest surface
 * and not so pale that it no longer stands out. */
export function fitAccent(rgb: Rgb, theme: Theme): Rgb {
  const on = hexToRgb(theme.surface3)!;
  const [h, s, l] = rgbToHsl(...rgb);
  if (l > PALEST) return hslToRgb(h, s, PALEST).map(Math.round) as Rgb;
  let fitted = rgb;
  for (let light = l; contrast(fitted, on) < READABLE + 0.05 && light < 1; ) {
    light += 0.01;
    fitted = hslToRgb(h, s, Math.min(light, 1)).map(Math.round) as Rgb;
  }
  return fitted;
}

/** Accent, its hover shade and the text colour on it. */
export function accentVars(rgb: Rgb, theme: Theme): Record<string, string> {
  const accent = fitAccent(rgb, theme);
  const dark = hexToRgb(theme.bg)!;
  const white: Rgb = [255, 255, 255];
  const onAccent = contrast(accent, dark) >= contrast(accent, white) ? dark : white;
  const towards = onAccent === dark ? 255 : 0;
  const hover = accent.map((v) => v + (towards - v) * 0.22) as Rgb;
  return { "--accent": toHex(accent), "--accent-hover": toHex(hover), "--on-accent": toHex(onAccent) };
}

const css = (vars: Record<string, string>) =>
  Object.entries(vars)
    .map(([k, v]) => `${k}: ${v}`)
    .join("; ");

/** Ready-made for `app.html`, which applies it before anything is drawn. */
const CSS_KEY = "themeCss";

class Appearance {
  id = $state<ThemeId>("standard");
  /** The user's own accent colour, or null for the theme's. */
  own = $state<string | null>(null);
  /** Whether the accent follows the game that is shown. */
  fromCover = $state(false);

  theme = $derived(THEMES.find((t) => t.id === this.id) ?? THEMES[0]);
  accent = $derived(this.own ?? this.theme.accent);

  constructor() {
    this.reload();
  }

  /** Reads the settings again, for example after a restored backup. */
  reload() {
    const id = readPref("theme");
    this.id = THEMES.find((t) => t.id === id)?.id ?? "standard";
    const own = readPref("accent");
    this.own = own && hexToRgb(own) ? own : null;
    this.fromCover = readPref("coverAccent") === "true";
    this.apply();
  }

  /** A theme brings its own accent colour. */
  pick(id: ThemeId) {
    this.id = id;
    this.own = null;
    this.save();
  }

  /** Shows an accent colour without storing it, while it is being picked. */
  tryAccent(hex: string) {
    if (!hexToRgb(hex)) return;
    this.own = hex;
    this.apply();
  }

  save() {
    writePref("theme", this.id === "standard" ? null : this.id);
    writePref("accent", this.own);
    writePref("coverAccent", this.fromCover ? "true" : null);
    this.apply();
  }

  reset() {
    this.id = "standard";
    this.own = null;
    this.fromCover = false;
    this.save();
  }

  private apply() {
    const t = this.theme;
    const text = css({
      "--bg": t.bg,
      "--bg-raised": t.bgRaised,
      "--surface": t.surface,
      "--surface-2": t.surface2,
      "--surface-3": t.surface3,
      "--border": t.border,
      "--border-strong": t.borderStrong,
      ...accentVars(hexToRgb(this.accent)!, t),
    });
    document.documentElement.style.cssText = text;
    try {
      localStorage.setItem(CSS_KEY, text);
    } catch {
      // Storage unavailable: the theme then shows a moment later.
    }
  }

  /** The style for an area that shows `game`, once its colour is known. */
  async styleFor(game: Game): Promise<string> {
    return css(accentVars(vivid(await auraOf(game)), this.theme));
  }
}

export const appearance = new Appearance();

/** Style for the area that shows a game: its cover's colour as accent, if
 * that is turned on. Call it while a component is set up. */
export function coverAccent(game: () => Game | undefined): { readonly style: string } {
  let style = $state("");
  $effect(() => {
    const g = game();
    if (!g || !appearance.fromCover) {
      style = "";
      return;
    }
    let stale = false;
    appearance.styleFor(g).then((s) => {
      if (!stale) style = s;
    });
    return () => (stale = true);
  });
  return {
    get style() {
      return style;
    },
  };
}
