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
