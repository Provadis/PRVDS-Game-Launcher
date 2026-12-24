// Writes down what the interface sends for every command. The backend checks
// in src-tauri/tests/contract.rs that it understands each of these calls.
// After a change on purpose: npm test -- --update
import { expect, test, vi } from "vitest";
import { api } from "#lib/api.ts";
import { emptyQuery, type Board, type BoardSlot, type BulkStep, type GamePatch, type GameQuery } from "#lib/types.ts";

const sent = vi.hoisted(() => ({ calls: [] as [string, unknown][] }));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args: unknown = {}) => void sent.calls.push([cmd, args]),
}));

const query: GameQuery = {
  search: "ori",
  platforms: ["steam", "epic", "ubisoft", "ea", "battlenet", "riot", "other"],
  tags: ["Koop"],
  genre: "Plattformer",
  collection: 3,
  favoritesOnly: true,
  includeHidden: true,
  played: "neverPlayed",
  statuses: ["none", "planned", "playing", "finished", "dropped"],
  notPlayedForDays: 30,
  playedWithinDays: 7,
  sort: "playtime",
  descending: true,
};

const patch: GamePatch = {
  name: "Ori",
  platform: "epic",
  launchExe: "C:\\Spiele\\Ori\\ori.exe",
  favorite: true,
  hidden: false,
  installDir: "C:\\Spiele\\Ori",
  processExe: "ori.exe",
  launchWithBookmarks: true,
  status: "playing",
  notes: "Zeile 1\nZeile 2",
};

const steps: BulkStep[] = [
  { ids: [1, 2], action: { type: "addTag", tag: "Koop" } },
  { ids: [1], action: { type: "removeTag", tag: "Koop" } },
  { ids: [1], action: { type: "addToCollection", collectionId: 3 } },
  { ids: [1], action: { type: "removeFromCollection", collectionId: 3 } },
  { ids: [1], action: { type: "favorite", on: true } },
  { ids: [1], action: { type: "hidden", on: false } },
  { ids: [1], action: { type: "status", status: "finished" } },
];

const slots: BoardSlot[] = [
  { col: 0, row: 0, gameId: 1 },
  { col: 1, row: 0, gameId: 2, size: "big", others: [3, 4], flow: "horizontal" },
  { col: 3, row: 0, gameId: 5, size: "custom", cols: 4, rows: 2, others: [6], flow: "vertical" },
];

const board: Board = {
  id: 1,
  name: "Abend",
  followGame: true,
  background: { kind: "preset", value: "aurora", align: "center", dim: 40 },
  fields: [
    { id: "f0", title: "Links", x: 1, y: 2, dx: 3, dy: 4, cols: 8, rows: 2, height: 500, slots, style: "border", borderColor: "#aabbcc" },
    { id: "f1", title: "", x: 0, y: 30, cols: 4, rows: 1, slots: [], collectionId: 3, status: null },
    { id: "f2", title: "Offen", x: 0, y: 60, cols: 4, rows: 1, slots: [], collectionId: null, status: "planned", style: "glass" },
  ],
};

type Api = typeof api;
/** The arguments to try, for each function one or more times. */
type Samples = { [K in keyof Api]: Parameters<Api[K]>[] };

const samples: Samples = {
  scanDesktop: [[]],
  importShortcuts: [[["C:\\Users\\Ali\\Desktop\\Ori.lnk"]]],
  orphanedShortcuts: [[]],
  adoptShortcuts: [[["j1"]]],
  returnShortcuts: [[["j1"]]],
  scanLaunchers: [[], [["steam", "battlenet"]]],
  importLauncherGames: [[[{ id: "steam:1", platform: null, exe: null }, { id: "other:x", platform: "ea", exe: "C:\\x.exe" }]]],
  listGameFolders: [[]],
  addGameFolders: [[["D:\\Spiele"]]],
  removeGameFolder: [[1]],
  setFolderPlatform: [[1, null], [1, "steam"]],
  saveFolderChoice: [["D:\\Spiele\\Ori", null, null], ["D:\\Spiele\\Ori", "epic", "D:\\Spiele\\Ori\\ori.exe"]],
  syncLaunchers: [[]],
  listGames: [[]],
  queryGames: [[emptyQuery()], [query]],
  getGame: [[1]],
  updateGame: [[1, patch], [1, { installDir: null, processExe: null }], [1, {}]],
  bulkEdit: [[steps]],
  suggestions: [[4_294_967_295]],
  storageReport: [[]],
  recheckSizes: [[]],
  openInstallDir: [[1]],
  openStore: [[1]],
  launchGame: [[1], [1, true]],
  cancelLaunch: [[]],
  saveBookmark: [
    [1, null, { name: "Wiki", kind: "link", target: "https://example.com", args: null, enabled: true }],
    [1, 2, { name: "Karte", kind: "program", target: "C:\\karte.exe", args: "--voll", enabled: false }],
  ],
  deleteBookmark: [[1, 2]],
  openBookmark: [[1, 2]],
  runningGames: [[]],
  sessions: [[1]],
  tidyDesktop: [[]],
  canPutBack: [[1]],
  removeGame: [[1], [1, true]],
  undoImport: [[1]],
  restoreAll: [[]],
  listTags: [[]],
  addTag: [[1, "Koop"]],
  removeTag: [[1, "Koop"]],
  listCollections: [[]],
  createCollection: [["Koop"]],
  renameCollection: [[3, "Solo"]],
  deleteCollection: [[3]],
  setInCollection: [[3, 1, true]],
  listViews: [[]],
  saveView: [
    [null, "Offen", { query, layout: { mode: "list", coverSize: 180 } }],
    [1, "Alle", { query: emptyQuery(), layout: { mode: "grid", coverSize: 200 } }],
  ],
  deleteView: [[1]],
  listBoards: [[]],
  createBoard: [["Abend"]],
  saveBoard: [[board], [{ id: 2, name: "Leer", fields: [], background: null, followGame: false }]],
  deleteBoard: [[1]],
  importBackground: [["C:\\Bilder\\wald.jpg"]],
  artOptions: [[1, "cover"], [1, "hero"]],
  artHistory: [[1, "cover"]],
  restoreArt: [[1, 7]],
  setArtAuto: [[1, "hero", true]],
  checkArt: [[]],
  setArtFromUrl: [[1, "cover", "https://example.com/a.jpg", "steamgriddb"]],
  setArtFromFile: [[1, "cover", "C:\\Bilder\\ori.png"]],
  reloadArt: [[1]],
  setCoverFromBytes: [[1, new Uint8Array([1, 2])]],
  refreshMetadata: [[1]],
  getSettings: [[]],
  saveKeys: [[{ steamgriddb: "abc", igdbClientId: "", igdbClientSecret: null }]],
  checkUpdate: [["stable"], ["dev"]],
  installUpdate: [[]],
  getPrefs: [[]],
  setPref: [["lang", "en"], ["lang", null]],
  listBackups: [[]],
  createBackup: [[]],
  restoreBackup: [["library-2026-01-01.db"]],
  startupProblem: [[]],
  journalNotice: [[]],
  reopenLibrary: [[true]],
  hideWindow: [[]],
  quitApp: [[]],
  setTrayTexts: [["Öffnen", "Beenden"]],
  getAutostart: [[]],
  setAutostart: [[true]],
  logUi: [["error", "Text"], ["debug", "Text"]],
  isLogVerbose: [[]],
  setLogVerbose: [[true]],
  openLogs: [[]],
  openDataFolder: [[]],
};

test("what every command is called with", async () => {
  for (const [name, tries] of Object.entries(samples))
    for (const args of tries) (api[name as keyof Api] as (...args: unknown[]) => unknown)(...args);
  const commands: Record<string, unknown[]> = {};
  for (const [cmd, args] of sent.calls)
    // The image itself travels as bytes instead of JSON.
    (commands[cmd] ??= []).push(args instanceof Uint8Array ? [...args] : args);
  await expect(JSON.stringify(commands, null, 2) + "\n").toMatchFileSnapshot("../contract/commands.json");
});
