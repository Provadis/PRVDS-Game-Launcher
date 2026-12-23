import { api } from "./api";

/** Writes an error of the interface to the log file, where it is limited. */
export function logError(e: unknown) {
  const text = e instanceof Error ? (e.stack ?? `${e.name}: ${e.message}`) : String(e);
  api.logUi("error", text).catch(() => {});
}
