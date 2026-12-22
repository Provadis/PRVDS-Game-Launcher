import { t } from "./i18n.svelte";

export type Platform = "steam" | "epic" | "ubisoft" | "ea" | "battlenet" | "riot" | "other";

export const PLATFORMS: { id: Platform; label: string }[] = [
  { id: "steam", label: "Steam" },
  { id: "epic", label: "Epic" },
  { id: "ubisoft", label: "Ubisoft" },
  { id: "ea", label: "EA" },
  { id: "battlenet", label: "Battle.net" },
  { id: "riot", label: "Riot" },
  { id: "other", label: "Sonstige" },
];

export function platformLabel(p: Platform): string {
  return t(PLATFORMS.find((x) => x.id === p)?.label ?? p);
}

export type GameSource = "desktop" | "connector" | "folder";

export type BookmarkKind = "link" | "program";

export interface BookmarkInput {
  name: string;
  kind: BookmarkKind;
  /** Web address or path of the program. */
  target: string;
  args: string | null;
  /** Opened when the game starts with bookmarks. */
  enabled: boolean;
}

export interface Bookmark extends BookmarkInput {
  id: number;
}

/** A launch that opens bookmarks first. */
export interface LaunchProgress {
  gameId: number;
  /** Null while the bookmarks are still opening. */
  startsInMs: number | null;
}

export interface Game {
  id: number;
  name: string;
  platform: Platform;
  platformId: string | null;
  shortcutPath: string;
  originalPath: string | null;
  journalId: string | null;
  launchTarget: string | null;
  launchArgs: string | null;
  /** "desktop": imported shortcut, "connector": read from a launcher, "folder": found in an own folder. */
  source: GameSource;
  /** False once a launcher sync no longer finds the game. */
  installed: boolean;
  installDir: string | null;
  processExe: string | null;
  coverPath: string | null;
  heroPath: string | null;
  addedAt: number;
  lastPlayed: number | null;
  playCount: number;
  playtimeSecs: number;
  favorite: boolean;
  hidden: boolean;
  genre: string | null;
  releaseYear: number | null;
  developer: string | null;
  summary: string | null;
  tags: string[];
  collections: number[];
  bookmarks: Bookmark[];
  /** Whether a normal start opens the bookmarks first. */
  launchWithBookmarks: boolean;
}

export type GamePatch = Partial<{
  name: string;
  favorite: boolean;
  hidden: boolean;
  /** Corrected by the user; later scans leave it alone. */
  platform: Platform;
  /** Program to start, for games without a shortcut. */
  launchExe: string;
  installDir: string | null;
  processExe: string | null;
  launchWithBookmarks: boolean;
}>;

export interface Collection {
  id: number;
  name: string;
  gameCount: number;
}

export interface Session {
  id: number;
  gameId: number;
  startedAt: number;
  endedAt: number;
  durationSecs: number;
}

export type SortField =
  | "name"
  | "platform"
  | "addedAt"
  | "lastPlayed"
  | "playtime"
  | "playCount"
  | "releaseYear"
  | "genre";

export const SORT_FIELDS: { id: SortField; label: string; defaultDesc: boolean }[] = [
  { id: "name", label: "Name", defaultDesc: false },
  { id: "lastPlayed", label: "Zuletzt gespielt", defaultDesc: true },
  { id: "playtime", label: "Spielzeit", defaultDesc: true },
  { id: "addedAt", label: "Hinzugefügt", defaultDesc: true },
  { id: "playCount", label: "Anzahl Starts", defaultDesc: true },
  { id: "releaseYear", label: "Erscheinungsjahr", defaultDesc: true },
  { id: "platform", label: "Plattform", defaultDesc: false },
  { id: "genre", label: "Genre", defaultDesc: false },
];

export type PlayedFilter = "any" | "played" | "neverPlayed";

export interface GameQuery {
  search: string;
  platforms: Platform[];
  tags: string[];
  genre: string | null;
  collection: number | null;
  favoritesOnly: boolean;
  includeHidden: boolean;
  played: PlayedFilter;
  notPlayedForDays: number | null;
  playedWithinDays: number | null;
  sort: SortField;
  descending: boolean;
}

export function emptyQuery(): GameQuery {
  return {
    search: "",
    platforms: [],
    tags: [],
    genre: null,
    collection: null,
    favoritesOnly: false,
    includeHidden: false,
    played: "any",
    notPlayedForDays: null,
    playedWithinDays: null,
    sort: "name",
    descending: false,
  };
}

export type LayoutMode = "grid" | "list";

export interface Layout {
  mode: LayoutMode;
  coverSize: number;
}

export interface ViewDefinition {
  query: GameQuery;
  layout: Layout;
}

export interface SavedView {
  id: number;
  name: string;
  definition: ViewDefinition;
}

export type ShortcutKind = "lnk" | "url" | "exe";

export interface Candidate {
  path: string;
  fileName: string;
  title: string;
  kind: ShortcutKind;
  info: { target: string | null; arguments: string | null; workingDir: string | null; icon: string | null };
  platform: Platform;
  platformId: string | null;
  likelyGame: boolean;
}

export interface ImportReport {
  imported: Game[];
  failed: { path: string; error: string }[];
  /** Games whose shortcut stayed on the (public) desktop: no rights to delete it. */
  keptOnDesktop: string[];
}

export type ArtKind = "cover" | "hero";

export interface ArtOption {
  url: string;
  thumb: string;
  source: string;
}

export interface ArtworkKeys {
  steamgriddb: string | null;
  igdbClientId: string | null;
  igdbClientSecret: string | null;
}

export interface Settings {
  version: string;
  keys: ArtworkKeys;
  dataDir: string;
  shortcutsDir: string;
  desktopDirs: string[];
}

export type TrackerEvent =
  | { type: "started"; gameId: number; at: number; detected: boolean }
  | { type: "ended"; gameId: number; startedAt: number; endedAt: number }
  | { type: "notDetected"; gameId: number };

export type UpdateChannel = "stable" | "dev";

export interface UpdateInfo {
  version: string;
  currentVersion: string;
  notes: string | null;
  date: string | null;
}

export interface UpdateCheck {
  /** False for builds without an update key (local builds). */
  enabled: boolean;
  update: UpdateInfo | null;
}

export type Launch = { kind: "url"; url: string } | { kind: "exe"; path: string; args: string };

export interface InstalledGame {
  platform: Platform;
  /** Empty if unknown (games from own folders). */
  platformId: string;
  name: string;
  installDir: string | null;
  launch: Launch;
  processExe: string | null;
  fromFolder: boolean;
}

/** A correction for a game found in an own folder. */
export interface FolderChoice {
  platform: Platform | null;
  /** Program to start; null for the suggested way. */
  exe: string | null;
}

export interface FolderGame {
  /** As recognised, without corrections. */
  detected: InstalledGame;
  /** Programs that could be the game, best guess first. */
  exes: string[];
  folderPlatform: Platform | null;
  choice: FolderChoice;
}

/** A folder the user added in the settings. */
export interface GameFolder {
  id: number;
  path: string;
  /** Set by the user; null: recognised automatically. */
  platform: Platform | null;
  /** False if it can't be reached, e.g. on an unplugged drive. */
  available: boolean;
  detected: { platform: Platform; games: number }[];
}

export interface LauncherCandidate {
  game: InstalledGame;
  /** Library game it matches, if any. */
  existingId: number | null;
  /** Set for games from own folders. */
  folder: FolderGame | null;
}

export interface LauncherScan {
  games: LauncherCandidate[];
  /** Own folders that can't be reached right now. */
  offline: string[];
}

export interface SyncReport {
  newGames: number;
  uninstalled: Game[];
  reinstalled: Game[];
}

export interface BoardSlot {
  col: number;
  row: number;
  gameId: number;
}

export interface BoardField {
  id: string;
  title: string;
  /** Position in grid steps. */
  x: number;
  y: number;
  /** Size in cover slots. */
  cols: number;
  rows: number;
  slots: BoardSlot[];
  /** Set: the field shows this collection's games by itself (no slots). */
  collectionId?: number | null;
}

export interface Board {
  id: number;
  name: string;
  fields: BoardField[];
  background?: BoardBackground | null;
}

export type BackgroundPreset = "aurora" | "nebula" | "sunset" | "drift" | "synthwave" | "peaks" | "ocean";

export interface BoardBackground {
  /** "preset": value is a preset name; "image"/"video": value is a file path. */
  kind: "preset" | "image" | "video";
  value: string;
  align: "left" | "center" | "right";
  /** Darkening in percent (0–85). */
  dim: number;
}

export const MAX_FIELD_COLS = 60;
export const MAX_FIELD_ROWS = 8;
