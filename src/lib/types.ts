import type { Message } from "./errors";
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

export type Status = "none" | "planned" | "playing" | "finished" | "dropped";

export const STATUSES: { id: Status; label: string; icon: string }[] = [
  { id: "none", label: "Kein Status", icon: "" },
  { id: "planned", label: "Will ich spielen", icon: "bookmark" },
  { id: "playing", label: "Spiele ich gerade", icon: "gamepad" },
  { id: "finished", label: "Durchgespielt", icon: "check" },
  { id: "dropped", label: "Abgebrochen", icon: "close" },
];

export function statusLabel(s: Status): string {
  return t(STATUSES.find((x) => x.id === s)?.label ?? s);
}

export type GameSource = "desktop" | "connector";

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
  /** What it was detected as, if the user picked another service. */
  storePlatform: Platform | null;
  platformId: string | null;
  shortcutPath: string;
  originalPath: string | null;
  journalId: string | null;
  launchTarget: string | null;
  launchArgs: string | null;
  /** "desktop": imported shortcut, "connector": read from a launcher. */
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
  status: Status;
  notes: string;
  /** Space on disk; null if unknown. */
  sizeBytes: number | null;
}

export type GamePatch = Partial<{
  name: string;
  platform: Platform;
  /** Another exe to start, for games without a shortcut. */
  launchExe: string;
  favorite: boolean;
  hidden: boolean;
  installDir: string | null;
  processExe: string | null;
  launchWithBookmarks: boolean;
  status: Status;
  notes: string;
}>;

export type SuggestionReason = { type: "planned" | "neverPlayed" | "longAgo" | "new" } | { type: "genre"; genre: string };

export interface Suggestion {
  gameId: number;
  reason: SuggestionReason;
}

export interface Drive {
  /** Where it is mounted, e.g. "C:\\". */
  name: string;
  total: number;
  free: number;
  /** Space of the games on it. */
  games: number;
}

export interface StorageReport {
  drives: Drive[];
  /** Games whose size is still to be determined. */
  pending: number;
}

export type BulkAction =
  | { type: "addTag" | "removeTag"; tag: string }
  | { type: "addToCollection" | "removeFromCollection"; collectionId: number }
  | { type: "favorite" | "hidden"; on: boolean }
  | { type: "status"; status: Status };

/** One change to some games. */
export interface BulkStep {
  ids: number[];
  action: BulkAction;
}

export interface BulkResult {
  games: Game[];
  /** Steps that bring back the state before; empty if nothing changed. */
  undo: BulkStep[];
}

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
  | "genre"
  | "size";

export const SORT_FIELDS: { id: SortField; label: string; defaultDesc: boolean }[] = [
  { id: "name", label: "Name", defaultDesc: false },
  { id: "lastPlayed", label: "Zuletzt gespielt", defaultDesc: true },
  { id: "playtime", label: "Spielzeit", defaultDesc: true },
  { id: "addedAt", label: "Hinzugefügt", defaultDesc: true },
  { id: "playCount", label: "Anzahl Starts", defaultDesc: true },
  { id: "releaseYear", label: "Erscheinungsjahr", defaultDesc: true },
  { id: "platform", label: "Plattform", defaultDesc: false },
  { id: "genre", label: "Genre", defaultDesc: false },
  { id: "size", label: "Größe", defaultDesc: true },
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
  /** Empty = whatever the status. */
  statuses: Status[];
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
    statuses: [],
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
  failed: { path: string; error: Message }[];
  /** Games whose shortcut stayed on the (public) desktop: no rights to delete it. */
  keptOnDesktop: string[];
}

export type ArtKind = "cover" | "hero";

export interface ArtOption {
  url: string;
  thumb: string;
  source: string;
}

/** An image a game has or had. */
export interface ArtVersion {
  id: number;
  path: string;
  /** Name of the service, "own" for the user's images, null if unknown. */
  source: string | null;
  /** Picked by the user, so it is not replaced automatically. */
  chosen: boolean;
  /** When another image took its place; null for the current one. */
  replacedAt: number | null;
}

export interface ArtHistory {
  current: ArtVersion | null;
  /** Last replaced first. */
  previous: ArtVersion[];
}

export interface ArtworkKeys {
  steamgriddb: string | null;
  igdbClientId: string | null;
  igdbClientSecret: string | null;
}

/** Which of them are stored. */
export type KeysSet = Record<keyof ArtworkKeys, boolean>;

export type KeyCheck = "valid" | "invalid" | "incomplete" | "unreachable";

/** What each service says about its key; null without one. */
export interface KeyChecks {
  steamgriddb: KeyCheck | null;
  igdb: KeyCheck | null;
}

export interface Settings {
  version: string;
  keys: KeysSet;
  dataDir: string;
  shortcutsDir: string;
  desktopDirs: string[];
}

export interface BackupInfo {
  /** File name, which identifies the backup. */
  name: string;
  createdAt: number;
  reason: "daily" | "upgrade" | "manual" | "restore";
  bytes: number;
}

/** Where library and shortcuts folder disagree after restoring a backup. */
export interface ShortcutDifferences {
  /** Names of games whose shortcut is no longer in the folder. */
  missing: string[];
  /** Shortcuts in the folder that belong to no game. */
  unused: Orphan[];
}

/** A shortcut in the app folder that belongs to no game. */
export interface Orphan {
  id: string;
  name: string;
  originalPath: string;
}

export interface RestoreReport {
  restored: number;
  failed: { path: string; error: Message }[];
}

export type TrackerEvent =
  | { type: "started"; gameId: number; at: number; detected: boolean; resumed: boolean; durationSecs: number }
  | { type: "progress"; gameId: number; seenAt: number; durationSecs: number }
  | { type: "ended"; gameId: number; startedAt: number; endedAt: number; durationSecs: number }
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
  /** What it was detected as, if `platform` was corrected. */
  storePlatform: Platform | null;
  platformId: string;
  name: string;
  installDir: string | null;
  launch: Launch;
  processExe: string | null;
  /** Exes to choose from; only filled for games found in a folder. */
  exes: string[];
}

/** A found game to import. Corrections only count for games from a folder. */
export interface LauncherPick {
  id: string;
  platform: Platform | null;
  exe: string | null;
}

export interface LauncherCandidate {
  id: string;
  game: InstalledGame;
  /** Library game it matches, if any. */
  existingId: number | null;
}

export interface LauncherScan {
  games: LauncherCandidate[];
  /** Game folders that can't be read right now. */
  unreachable: string[];
}

/** One of the user's own game folders. */
export interface FolderStatus {
  id: number;
  path: string;
  /** Service picked by the user; null = detected. */
  platform: Platform | null;
  reachable: boolean;
  detected: Platform[];
  games: number;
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
  /** Set for large tiles; `col` and `row` are their top left corner. */
  size?: TileSize;
  /** Not empty: the tile is a switcher that goes through `gameId` and then these. */
  others?: number[];
  /** How a switcher shows its games. */
  flow?: Flow;
  /** Slots a band with the size "custom" takes. */
  cols?: number;
  rows?: number;
}

/** One game after the other, or a band of covers running past. */
export type Flow = "single" | "horizontal" | "vertical";

export const FLOWS: { id: Flow; label: string; icon: string }[] = [
  { id: "single", label: "Wechselnd", icon: "layers" },
  { id: "horizontal", label: "Band horizontal", icon: "bandHorizontal" },
  { id: "vertical", label: "Band vertikal", icon: "bandVertical" },
];

export type TileSize = "normal" | "big" | "banner" | "strip" | "tower" | "custom";

/** The size of a tile, as in its slot. */
export type Format = Pick<BoardSlot, "size" | "cols" | "rows">;

/** Tile sizes in slots, and what they are for. The first one for a flow is
 * what a switcher gets if its size does not suit it. */
export const TILE_SIZES: { id: TileSize; label: string; icon: string; cols: number; rows: number; flows: Flow[] }[] = [
  { id: "normal", label: "Normal", icon: "tileNormal", cols: 1, rows: 1, flows: ["single"] },
  { id: "banner", label: "Banner", icon: "tileBanner", cols: 3, rows: 1, flows: ["single", "horizontal"] },
  { id: "strip", label: "Langes Band", icon: "tileStrip", cols: 5, rows: 1, flows: ["horizontal"] },
  { id: "tower", label: "Hochkant", icon: "tileTower", cols: 1, rows: 3, flows: ["vertical"] },
  { id: "big", label: "Groß", icon: "tileBig", cols: 2, rows: 2, flows: ["single", "horizontal", "vertical"] },
];

/** The size a band gets when pulled to this many slots. */
export function bandFormat(flow: Flow, cols: number, rows: number): Format {
  const known = sizesFor(flow).find((s) => s.cols === cols && s.rows === rows);
  return known ? { size: known.id } : { size: "custom", cols, rows };
}

export const sizesFor = (flow: Flow = "single") => TILE_SIZES.filter((s) => s.flows.includes(flow));

export interface BoardField {
  id: string;
  title: string;
  /** Position in grid steps. */
  x: number;
  y: number;
  /** Px beyond that grid step, for places between two steps. */
  dx?: number;
  dy?: number;
  /** Size in cover slots. */
  cols: number;
  rows: number;
  /** Height in px, if it is more than the rows need. */
  height?: number | null;
  slots: BoardSlot[];
  /** Set: the field shows this collection's games by itself (no slots). */
  collectionId?: number | null;
  /** Set: the field shows all games with this status by itself. */
  status?: Status | null;
  style?: FieldStyle;
  /** "#rrggbb" for the style "border"; null takes it from the covers. */
  borderColor?: string | null;
}

export type FieldStyle = "standard" | "glass" | "bare" | "border";

export const FIELD_STYLES: { id: FieldStyle; label: string }[] = [
  { id: "standard", label: "Standard" },
  { id: "glass", label: "Milchglas" },
  { id: "bare", label: "Ohne Kasten" },
  { id: "border", label: "Farbiger Rand" },
];

export interface Board {
  id: number;
  name: string;
  fields: BoardField[];
  background?: BoardBackground | null;
  /** Whether the background shows the picture of the game under the pointer. */
  followGame: boolean;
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
