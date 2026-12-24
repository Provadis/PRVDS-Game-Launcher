import { calls, expect, game, test } from "./app";

const orphans = ["Hades II", "Valheim"].map((name, i) => ({ id: `o${i}`, name, originalPath: `C:\\Desktop\\${name}.url` }));

test("shortcuts without a game can be taken back or put on the desktop", async ({ page, start }) => {
  await start({
    answers: {
      orphaned_shortcuts: `(a, s) => (s.first ??= (s.orphans = ${JSON.stringify(orphans)}), s.orphans)`,
      adopt_shortcuts: `({ ids }, s) => {
        s.orphans = s.orphans.filter((o) => !ids.includes(o.id));
        return { imported: [${JSON.stringify(game(7, "Hades II"))}], failed: [], keptOnDesktop: [] };
      }`,
      return_shortcuts: `({ ids }, s) => ((s.orphans = []), { restored: ids.length, failed: [] })`,
    },
  });
  const dialog = page.getByRole("dialog", { name: "Verknüpfungen ohne Spiel gefunden" });
  await expect(dialog.getByRole("listitem")).toHaveCount(2);
  await page.screenshot({ path: "test-results/orphans.png" });
  await dialog.getByRole("button", { name: "Hades II: In die Bibliothek" }).click();
  await expect(dialog.getByRole("listitem")).toHaveText([/Valheim/]);
  // The game may be back on its boards.
  expect(await calls(page, "list_boards")).toHaveLength(2);
  await dialog.getByRole("button", { name: "Alle auf den Desktop" }).click();
  await expect(dialog).toBeHidden();
  expect(await calls(page, "return_shortcuts")).toEqual([{ ids: ["o1"] }]);
  await expect(page.getByText("Hades II").first()).toBeVisible();
});

test("a game whose shortcut is lost is removed after asking", async ({ page, start }) => {
  await start({ games: [game(1, "Valheim"), game(2, "Hades II")], answers: { can_put_back: false } });
  await page.getByRole("button", { name: "Hades II öffnen" }).first().click();
  await page.getByRole("button", { name: "Mehr Optionen" }).click();
  page.once("dialog", (d) => {
    expect(d.message()).toContain("fehlt im App-Ordner");
    d.accept();
  });
  await page.getByRole("menuitem", { name: /Zurück auf den Desktop|Entfernen/ }).click();
  await expect(page.getByText("„Hades II“ entfernt")).toBeVisible();
  expect(await calls(page, "remove_game")).toEqual([{ id: 2, withoutShortcut: true }]);
});

test("says that a damaged journal was repaired", async ({ page, start }) => {
  await start({ answers: { journal_notice: "restoredCopy" } });
  await expect(page.getByText("aus der letzten Kopie wiederhergestellt")).toBeVisible();
});
