import { api } from "./api";
import { app } from "./state.svelte";
import { readPref, writePref } from "./prefs";
import type { UpdateChannel } from "./types";
import { t } from "./i18n.svelte";

export function updateChannel(): UpdateChannel {
  return readPref("updateChannel") === "dev" ? "dev" : "stable";
}

export function setUpdateChannel(c: UpdateChannel) {
  writePref("updateChannel", c);
}

export function autoCheckUpdates(): boolean {
  return readPref("autoCheckUpdates") !== "false";
}

export function setAutoCheckUpdates(on: boolean) {
  writePref("autoCheckUpdates", String(on));
}

/** Quiet check at start-up: only speaks up when there is something new. */
export async function checkOnStart() {
  if (!autoCheckUpdates()) return;
  try {
    const r = await api.checkUpdate(updateChannel());
    if (r.update) {
      app.toast(t("Update auf Version {v} verfügbar", { v: r.update.version }), "info", {
        label: t("Ansehen"),
        run: () => (app.screen = { kind: "settings" }),
      });
    }
  } catch {
    // Offline or no release yet: try again next start.
  }
}
