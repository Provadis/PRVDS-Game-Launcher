import { calls, emit, expect, game, test } from "./app";

const card = (name: string) => ({ name: `${name} öffnen` });

test("a hidden game leaves the list at once", async ({ page, start }) => {
  await start({ games: [game(1, "Valheim"), game(2, "Hades II")] });
  await page.getByRole("button", card("Hades II")).click();
  await page.getByRole("button", { name: "Mehr Optionen" }).click();
  await page.getByRole("menuitem", { name: "Verstecken" }).click();
  await page.getByRole("button", { name: "Bibliothek" }).click();
  await expect(page.getByRole("button", card("Valheim"))).toBeVisible();
  await expect(page.getByRole("button", card("Hades II"))).toHaveCount(0);
});

test("the list follows changes of a single game", async ({ page, start }) => {
  const games = [game(1, "Valheim", { favorite: true }), game(2, "Hades II", { favorite: true })];
  await start({ games });
  await page.getByRole("button", { name: /^Favoriten/ }).click();
  const names = page.locator(".grid .name");
  await expect(names).toHaveCount(2);
  const changed = { ...games[1], favorite: false };
  await page.evaluate((g) => ((window as any).backend.games[1] = g), changed);
  await emit(page, "game-updated", changed);
  await expect(names).toHaveText([/Valheim/]);
});

test("the install folder and exe can be emptied", async ({ page, start }) => {
  await start({ games: [game(1, "Valheim", { installDir: "D:\\Valheim", processExe: "valheim.exe" })] });
  await page.getByRole("button", card("Valheim")).first().click();
  for (const value of ["D:\\Valheim", "valheim.exe"]) {
    await page.locator(`form.panel input >> nth=${value.endsWith("exe") ? 1 : 0}`).fill("");
  }
  await page.locator("form.panel button[type=submit]").click();
  await expect(page.getByText("Gespeichert")).toBeVisible();
  expect(await calls(page, "update_game")).toEqual([{ id: 1, patch: { installDir: null, processExe: null } }]);
});
