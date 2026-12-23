import { api } from "./api";

/**
 * The interface's settings. They live in the library database, so backups
 * include them. localStorage holds a copy that can be read at once, before
 * the backend answers.
 */
const KEYS = [
  "lang",
  "layout",
  "homeBoard",
  "boardAura",
  "syncLaunchers",
  "tidyDesktop",
  "autoUpdateArt",
  "updateChannel",
  "autoCheckUpdates",
  "closeToTray",
  "trayExplained",
  "suggestions",
  "theme",
  "accent",
  "coverAccent",
] as const;

export type PrefKey = (typeof KEYS)[number];

export function readPref(key: PrefKey): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function writeLocal(key: PrefKey, value: string | null) {
  try {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch {
    // Storage unavailable: the database still has it.
  }
}

/** Null goes back to the default. */
export function writePref(key: PrefKey, value: string | null) {
  if (readPref(key) === value) return;
  writeLocal(key, value);
  // A setting that can't be stored lasts for this session only.
  api.setPref(key, value).catch(() => {});
}

/**
 * Takes over the settings stored in the database. Settings only known here
 * (from versions that did not store them there) are added to it.
 */
export async function loadPrefs() {
  const stored = await api.getPrefs();
  for (const key of KEYS) {
    const local = readPref(key);
    if (key in stored) {
      if (stored[key] !== local) writeLocal(key, stored[key]);
    } else if (local !== null) {
      await api.setPref(key, local);
    }
  }
}
