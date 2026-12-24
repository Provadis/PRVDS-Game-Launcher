import { t } from "./i18n.svelte";

/** What the backend has to say, mostly errors. The German text is the key for
 * the translation, as for all texts; `params` are filled in. */
export interface Message {
  text: string;
  params: Record<string, string>;
  /** What the system said, in whatever language, for the log. */
  detail?: string;
}

export const isMessage = (e: unknown): e is Message => typeof e === "object" && e !== null && "text" in e && "params" in e;

/** An error as the user gets to see it. */
export function errorText(e: unknown): string {
  if (isMessage(e)) return t(e.text, e.params);
  return e instanceof Error ? e.message : String(e);
}
