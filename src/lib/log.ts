import { api } from "./api";
import { isMessage } from "./errors";
import { fill } from "./i18n.svelte";

/** Writes an error of the interface to the log file, where it is limited. */
export function logError(e: unknown) {
  api.logUi("error", logText(e)).catch(() => {});
}

/** In German like the rest of the log, and with everything there is to know. */
function logText(e: unknown): string {
  if (isMessage(e)) return fill(e.text, e.params) + (e.detail ? ` (${e.detail})` : "");
  return e instanceof Error ? (e.stack ?? `${e.name}: ${e.message}`) : String(e);
}
