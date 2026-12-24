import { calls, expect, game, test } from "./app";

const settings = (steamgriddb: boolean) => ({
  version: "1.0.0",
  keys: { steamgriddb, igdbClientId: false, igdbClientSecret: false },
  dataDir: "C:\\Data",
  shortcutsDir: "C:\\Data\\Shortcuts",
  desktopDirs: [],
});

test("a rejected key is reported when saving", async ({ page, start }) => {
  await start({
    games: [game(1, "Hades II")],
    answers: { save_keys: { steamgriddb: "invalid", igdb: "unreachable" } },
  });
  await page.getByRole("button", { name: "Einstellungen" }).click();
  await page.getByLabel("SteamGridDB API-Key").fill(" abc ");
  await page.getByLabel("IGDB Client-ID (Twitch)").fill("id");
  await page.getByRole("button", { name: "Speichern", exact: true }).click();
  await expect(page.getByText("SteamGridDB: Key ungültig")).toBeVisible();
  await expect(page.getByText("IGDB: Dienst nicht erreichbar")).toBeVisible();
  expect(await calls(page, "save_keys")).toEqual([
    { keys: { steamgriddb: "abc", igdbClientId: "id", igdbClientSecret: null } },
  ]);
});

test("a stored key is not shown and can be removed", async ({ page, start }) => {
  await start({ lang: "en", answers: { get_settings: settings(true), save_keys: { steamgriddb: null, igdb: null } } });
  await page.getByRole("button", { name: "Settings" }).click();
  const input = page.getByLabel("SteamGridDB API key", { exact: true });
  await expect(input).toHaveValue("");
  await expect(input).toHaveAttribute("placeholder", "Saved. Enter a new one to replace it.");
  await page.getByRole("button", { name: "Remove SteamGridDB API key" }).click();
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByText("API keys saved")).toBeVisible();
  expect((await calls(page, "save_keys"))[0].keys.steamgriddb).toBe("");
});

test("backups are shown by kind, older ones on request", async ({ page, start }) => {
  const backup = (reason: string, createdAt: number) => ({ name: `${reason}-${createdAt}`, reason, createdAt, bytes: 2048 });
  const list = [backup("daily", 400_000), backup("manual", 300_000), backup("daily", 200_000), backup("daily", 100_000)];
  await start({ answers: { list_backups: list } });
  await page.getByRole("button", { name: "Einstellungen" }).click();
  const restore = page.getByRole("button", { name: /^Sicherung vom .* wiederherstellen$/ });
  await expect(restore).toHaveCount(2);
  await expect(page.getByText("Vor einem Update", { exact: true })).toBeVisible();
  await expect(page.getByText("Noch keine", { exact: true })).toBeVisible();
  await expect(page.getByText("Vor dem Wiederherstellen")).toBeHidden();

  await page.getByRole("button", { name: "Tägliche Sicherung: ältere anzeigen" }).click();
  await expect(restore).toHaveCount(4);
  await restore.first().scrollIntoViewIfNeeded();
  await page.screenshot({ path: "test-results/backups.png" });
});
