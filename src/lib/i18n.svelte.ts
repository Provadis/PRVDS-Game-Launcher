import { en } from "./i18n-en";
import { readPref, writePref } from "./prefs";

export type Lang = "de" | "en";

function initial(): Lang {
  const saved = readPref("lang");
  if (saved === "de" || saved === "en") return saved;
  return typeof navigator !== "undefined" && !navigator.language.toLowerCase().startsWith("de") ? "en" : "de";
}

class I18n {
  lang = $state<Lang>(initial());
}

export const i18n = new I18n();
if (typeof document !== "undefined") document.documentElement.lang = i18n.lang;

export function setLang(lang: Lang) {
  i18n.lang = lang;
  document.documentElement.lang = lang;
  writePref("lang", lang);
}

/** Applies the stored language again, after the settings were loaded. */
export function reloadLang() {
  i18n.lang = initial();
  document.documentElement.lang = i18n.lang;
}

/**
 * Translates a UI text. The German text is the key, so a missing English
 * entry still shows German rather than a code. `{name}` placeholders are
 * filled from `params`.
 */
export function t(de: string, params?: Record<string, string | number>): string {
  return fill(i18n.lang === "en" ? (en[de] ?? de) : de, params);
}

/** Puts the values into a text. */
export const fill = (text: string, params: Record<string, string | number> = {}) =>
  text.replace(/\{(\w+)\}/g, (m, k: string) => (k in params ? String(params[k]) : m));

/** Locale for number and date formatting. */
export const locale = () => (i18n.lang === "en" ? "en-GB" : "de-DE");
