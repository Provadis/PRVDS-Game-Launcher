import type { Page } from "@playwright/test";
import type { Board } from "../../src/lib/types";
import { calls, expect, test } from "./app";
import { field, open, slots, withFields } from "./boards";

const save = async (page: Page): Promise<Board> => {
  await page.getByRole("button", { name: "Fertig" }).click();
  await expect(page.getByRole("button", { name: "Bearbeiten" })).toBeVisible();
  return (await calls(page, "save_board")).at(-1).board;
};

const region = (page: Page, name: string) => page.getByRole("region", { name, exact: true });

async function pull(page: Page, from: ReturnType<Page["locator"]>, dx: number, dy: number) {
  const box = (await from.boundingBox())!;
  const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx / 2, y + dy / 2);
  await page.mouse.move(x + dx, y + dy);
  await page.mouse.up();
}

const handle = (page: Page, name: string) => region(page, name).getByRole("button", { name: "Feld verschieben oder auswählen" });
const two = () => [field("f0", "Links", { slots: slots(1, 2) }), field("f1", "Rechts", { x: 14, slots: slots(3) })];

test("a board shows its games and opens and starts them", async ({ page, start }) => {
  await start(withFields(...two()));
  await open(page, false);
  await expect(page.getByText("2 Felder · 3 Plätze belegt")).toBeVisible();
  await region(page, "Links").getByRole("button", { name: "Abzu spielen" }).click();
  expect(await calls(page, "launch_game")).toEqual([{ id: 1, withBookmarks: null }]);
  await region(page, "Links").getByRole("button", { name: "Bastion öffnen" }).click();
  await expect(page.getByRole("heading", { name: "Bastion" })).toBeVisible();
});

test("fields move and resize, but never onto each other", async ({ page, start }) => {
  await start(withFields(...two()));
  await open(page);
  await pull(page, handle(page, "Links"), 0, 480);
  await pull(page, region(page, "Rechts").getByRole("button", { name: "Feldgröße ändern" }), 146, 212);
  // Back onto the other one: it returns to where it was.
  await pull(page, handle(page, "Links"), 340, -480);
  const [a, b] = (await save(page)).fields;
  expect([a.x, a.y, b.cols, b.rows]).toEqual([0, 20, 3, 2]);
});

test("actions can be undone", async ({ page, start }) => {
  await start(withFields(...two()));
  await open(page);
  page.on("dialog", (d) => d.accept());
  await region(page, "Links").getByRole("button", { name: "Feld entfernen" }).click();
  await page.getByRole("button", { name: "Feld hinzufügen", exact: true }).click();
  await expect(region(page, "Neues Feld")).toBeVisible();
  await page.keyboard.press("Control+z");
  await expect(region(page, "Neues Feld")).toBeHidden();
  await page.getByRole("button", { name: "Rückgängig" }).click();
  await expect(region(page, "Links")).toBeVisible();
  await expect(page.getByRole("button", { name: "Rückgängig" })).toBeDisabled();
  expect((await save(page)).fields).toEqual(two());
});

test("fields are aligned together", async ({ page, start }) => {
  await start(withFields(field("f0", "Links"), field("f1", "Rechts", { x: 14, y: 3 })));
  await open(page);
  await handle(page, "Links").click();
  await handle(page, "Rechts").click();
  await expect(page.getByText("2 Felder ausgewählt")).toBeVisible();
  // On top of each other: not offered.
  await expect(page.getByRole("button", { name: "Links ausrichten" })).toBeDisabled();
  await page.getByRole("button", { name: "Oben ausrichten" }).click();
  expect((await save(page)).fields.map((f) => f.y)).toEqual([0, 0]);
});

test("games are dragged into slots, swapped and taken out", async ({ page, start }) => {
  await start(withFields(...two()));
  await open(page);
  const [left, right] = [region(page, "Links"), region(page, "Rechts")];
  const pool = page.getByRole("complementary", { name: "Spiele" });
  await pool.getByTitle("Dredge").dragTo(right.getByRole("listitem").nth(1));
  await left.getByRole("listitem").nth(0).dragTo(right.getByRole("listitem").nth(0));
  await left.getByRole("listitem").nth(1).dragTo(pool);
  await expect(left.getByRole("button", { name: "Celeste auswählen" })).toBeVisible();
  const [a, b] = (await save(page)).fields;
  expect(a.slots.map((s) => s.gameId)).toEqual([3]);
  expect(b.slots.map((s) => [s.gameId, s.col]).sort()).toEqual([[1, 0], [4, 1]]);
});

test("a tile gets another size, and the field grows with it", async ({ page, start }) => {
  await start(withFields(field("f0", "Links", { slots: slots(1, 2) }), field("f1", "Unten", { y: 13 })));
  await open(page);
  await region(page, "Links").getByRole("group", { name: "Größe von Abzu" }).getByRole("button", { name: "Groß" }).click();
  const [a, b] = (await save(page)).fields;
  expect(a.slots.find((s) => s.gameId === 1)?.size).toBe("big");
  expect(a.cols * a.rows).toBeGreaterThanOrEqual(5);
  // The field below made room.
  expect(b.y).toBeGreaterThan(13);
});

test("games become a switcher, a band and single games again", async ({ page, start }) => {
  await start(withFields(field("f0", "Links", { cols: 4, slots: slots(1, 2, 3) })));
  await open(page);
  const left = region(page, "Links");
  for (const name of ["Abzu", "Bastion", "Celeste"]) await left.getByRole("button", { name: `${name} auswählen` }).click();
  await page.getByRole("button", { name: "Zu Switcher zusammenfassen" }).click();
  await page.getByRole("radio", { name: "Band horizontal" }).click();
  // Closes the list, which lies over the corner to pull.
  await left.getByRole("button", { name: "Spiele im Switcher" }).click();
  await pull(page, left.getByRole("button", { name: "Länge des Bands ändern" }), -146, 0);
  const [band] = (await save(page)).fields[0].slots;
  expect(band).toMatchObject({ gameId: 1, others: [2, 3], flow: "horizontal", size: "custom", cols: 2, rows: 1 });

  await page.getByRole("button", { name: "Bearbeiten" }).click();
  await left.getByRole("button", { name: "Auflösen" }).click();
  const after = (await save(page)).fields[0].slots;
  expect(after.map((s) => s.gameId).sort()).toEqual([1, 2, 3]);
  expect(after.every((s) => !s.others?.length)).toBe(true);
});

test("a field fills itself from a collection", async ({ page, start }) => {
  await start(withFields());
  await open(page);
  await page.getByLabel("Feld hinzufügen, das sich selbst füllt").selectOption({ label: "Koop" });
  const [f] = (await save(page)).fields;
  expect(f).toMatchObject({ title: "Koop", collectionId: 1, cols: 3, slots: [] });
  await expect(region(page, "Koop").getByText("3 Spiele")).toBeVisible();
});
