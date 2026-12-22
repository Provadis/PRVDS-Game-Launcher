import { api } from "./api";

const HOUR = 3_600_000;

/** Whether covers follow the stores (default on). */
export function autoUpdateArt(): boolean {
  try {
    return localStorage.getItem("autoUpdateArt") !== "false";
  } catch {
    return true;
  }
}

export function setAutoUpdateArt(on: boolean) {
  try {
    localStorage.setItem("autoUpdateArt", String(on));
  } catch {
    // Storage unavailable: the choice lasts for this session only.
  }
}

/** Looks for new covers in the background, if turned on. */
function checkArt() {
  // A failed check must not disturb anyone; the next one follows in an hour.
  if (autoUpdateArt()) api.checkArt().catch(() => {});
}

/**
 * Starts the background check: once the app has settled after the start, then
 * hourly. The backend skips games it already checked within the last day.
 * Returns a function that stops it.
 */
export function watchArt(): () => void {
  const first = setTimeout(checkArt, 20_000);
  const hourly = setInterval(checkArt, HOUR);
  return () => {
    clearTimeout(first);
    clearInterval(hourly);
  };
}
