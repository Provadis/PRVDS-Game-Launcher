import { emit, expect, game, test } from "./app";

const message = (text: string, params: Record<string, string> = {}) => ({ text, params });

test("errors are in the language of the interface", async ({ page, start }) => {
  await start({
    lang: "en",
    games: [game(1, "Valheim")],
    errors: { launch_game: message("Programm nicht gefunden: {path}", { path: "D:\\valheim.exe" }) },
  });
  await page.getByRole("button", { name: "Play Valheim" }).first().click();
  await expect(page.getByText("Program not found: D:\\valheim.exe")).toBeVisible();
  await emit(page, "bookmark-failed", { name: "Wiki", error: message("Öffnen fehlgeschlagen") });
  await expect(page.getByText(/Wiki.*Opening failed/)).toBeVisible();
});

test("so is the reason why the library can't be opened", async ({ page, start }) => {
  // The stored settings can't be read then either, only the browser's copy.
  await page.addInitScript(() => localStorage.setItem("lang", "en"));
  await start({ answers: { startup_problem: message("Datenbank beschädigt: {error}", { error: "page 7" }) } });
  await expect(page.locator("p.error")).toHaveText("Database damaged: page 7");
});
