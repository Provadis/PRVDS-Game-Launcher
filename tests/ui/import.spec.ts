import { calls, emit, expect, game, test } from "./app";

const found = (id: string, name: string, more: object) => ({
  id,
  existingId: null,
  game: {
    platform: "steam",
    storePlatform: null,
    platformId: id.split(":")[1],
    name,
    installDir: `C:\\Games\\${name}`,
    launch: { kind: "url", url: "steam://rungameid/1" },
    processExe: null,
    exes: [],
    ...more,
  },
});

test("launcher games are imported by id, with the user's corrections", async ({ page, start }) => {
  const exes = ["C:\\Games\\Foo\\foo.exe", "C:\\Games\\Foo\\bar.exe"];
  await start({
    games: [game(1, "Hades II")],
    answers: {
      scan_launchers: {
        games: [
          found("steam:1", "Valheim", {}),
          found("other:dir:foo", "Foo", { platform: "other", exes, launch: { kind: "exe", path: exes[0], args: "" } }),
        ],
        unreachable: [],
      },
      import_launcher_games: [game(2, "Valheim"), game(3, "Foo")],
    },
  });
  await page.getByRole("button", { name: "Einstellungen" }).click();
  await page.getByRole("button", { name: "Spiele aus Launchern einlesen" }).click();
  await page.getByLabel("Dienst").selectOption("ea");
  await page.getByLabel("Startet mit").selectOption("bar.exe");
  await page.getByRole("button", { name: "2 übernehmen" }).click();
  await expect(page.getByText("2 Spiele übernommen")).toBeVisible();
  expect(await calls(page, "import_launcher_games")).toEqual([
    {
      picks: [
        { id: "steam:1", platform: "steam", exe: null },
        { id: "other:dir:foo", platform: "ea", exe: exes[1] },
      ],
    },
  ]);
});

test("putting everything back shows how far it is", async ({ page, start }) => {
  page.on("dialog", (d) => d.accept());
  await start({
    games: [game(1, "Hades II")],
    answers: { restore_all: "() => new Promise((done) => (window.finish = () => done({ restored: 1, failed: [] })))" },
  });
  await page.getByRole("button", { name: "Einstellungen" }).click();
  await page.getByRole("button", { name: "Alle zurück auf den Desktop" }).click();
  await emit(page, "shortcut-progress", { done: 3, total: 9 });
  await expect(page.getByRole("button", { name: "3 von 9 zurückgelegt …" })).toBeDisabled();
  await page.evaluate(() => (window as any).finish());
  await expect(page.getByRole("button", { name: "Alle zurück auf den Desktop" })).toBeEnabled();
});

test("a dropped image goes to the backend as bytes", async ({ page, start }) => {
  await start({ games: [game(1, "Hades II")], answers: { set_cover_from_bytes: game(1, "Hades II") } });
  await page.getByRole("button", { name: "Hades II öffnen" }).click();
  await page.evaluate(() => {
    const data = new DataTransfer();
    data.items.add(new File([new Uint8Array([1, 2, 3])], "a.png"));
    window.dispatchEvent(new DragEvent("drop", { dataTransfer: data }));
  });
  await expect(page.getByText("Cover übernommen")).toBeVisible();
  const bytes = await page.evaluate(() => {
    const [, body] = (window as any).calls.find((c: any) => c[0] === "set_cover_from_bytes");
    return body instanceof Uint8Array && Array.from(body);
  });
  expect(bytes).toEqual([1, 2, 3]);
});
