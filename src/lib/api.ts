import { invoke } from "@tauri-apps/api/core";
import type { Message } from "./errors";
import type {
  ArtHistory,
  ArtKind,
  ArtOption,
  ArtworkKeys,
  BackupInfo,
  Board,
  BookmarkInput,
  BulkResult,
  BulkStep,
  StorageReport,
  Suggestion,
  Candidate,
  Collection,
  FolderStatus,
  Game,
  GamePatch,
  GameQuery,
  ImportReport,
  KeyChecks,
  LauncherPick,
  LauncherScan,
  Orphan,
  Platform,
  RestoreReport,
  SavedView,
  Session,
  Settings,
  ShortcutDifferences,
  SyncReport,
  UpdateChannel,
  UpdateCheck,
  ViewDefinition,
} from "./types";

export const api = {
  scanDesktop: () => invoke<Candidate[]>("scan_desktop"),
  importShortcuts: (paths: string[]) => invoke<ImportReport>("import_shortcuts", { paths }),
  orphanedShortcuts: () => invoke<Orphan[]>("orphaned_shortcuts"),
  adoptShortcuts: (ids: string[]) => invoke<ImportReport>("adopt_shortcuts", { ids }),
  returnShortcuts: (ids: string[]) => invoke<RestoreReport>("return_shortcuts", { ids }),
  scanLaunchers: (platforms: Platform[] = []) => invoke<LauncherScan>("scan_launchers", { platforms }),
  importLauncherGames: (picks: LauncherPick[]) => invoke<Game[]>("import_launcher_games", { picks }),
  listGameFolders: () => invoke<FolderStatus[]>("list_game_folders"),
  addGameFolders: (paths: string[]) => invoke<void>("add_game_folders", { paths }),
  removeGameFolder: (id: number) => invoke<void>("remove_game_folder", { id }),
  /** Null = detect the service. Returns the library games that changed with it. */
  setFolderPlatform: (id: number, platform: Platform | null) => invoke<Game[]>("set_folder_platform", { id, platform }),
  /** Remembers a correction for a found game that is not imported yet. */
  saveFolderChoice: (game: string, platform: Platform | null, exe: string | null) =>
    invoke<void>("save_folder_choice", { game, platform, exe }),
  syncLaunchers: () => invoke<SyncReport>("sync_launchers"),
  listGames: () => invoke<Game[]>("list_games"),
  queryGames: (query: GameQuery) => invoke<number[]>("query_games", { query }),
  getGame: (id: number) => invoke<Game>("get_game", { id }),
  updateGame: (id: number, patch: GamePatch) => invoke<Game>("update_game", { id, patch }),
  bulkEdit: (steps: BulkStep[]) => invoke<BulkResult>("bulk_edit", { steps }),
  /** The same seed gives the same games. */
  suggestions: (seed: number) => invoke<Suggestion[]>("suggestions", { seed }),
  storageReport: () => invoke<StorageReport>("storage_report"),
  /** Determines all sizes again; how many games are left. */
  recheckSizes: () => invoke<number>("recheck_sizes"),
  openInstallDir: (id: number) => invoke<void>("open_install_dir", { id }),
  /** Opens the launcher the game can be uninstalled with. */
  openStore: (id: number) => invoke<void>("open_store", { id }),
  /** Null when the user cancelled. Without `withBookmarks` the game's default applies. */
  launchGame: (id: number, withBookmarks: boolean | null = null) =>
    invoke<Game | null>("launch_game", { id, withBookmarks }),
  cancelLaunch: () => invoke<boolean>("cancel_launch"),
  saveBookmark: (gameId: number, id: number | null, bookmark: BookmarkInput) =>
    invoke<Game>("save_bookmark", { gameId, id, bookmark }),
  deleteBookmark: (gameId: number, id: number) => invoke<Game>("delete_bookmark", { gameId, id }),
  openBookmark: (gameId: number, id: number) => invoke<void>("open_bookmark", { gameId, id }),
  runningGames: () => invoke<number[]>("running_games"),
  sessions: (id: number) => invoke<Session[]>("sessions", { id }),
  tidyDesktop: () => invoke<Game[]>("tidy_desktop"),
  /** False if the game's shortcut is lost; it can then only be removed without it. */
  canPutBack: (id: number) => invoke<boolean>("can_put_back", { id }),
  removeGame: (id: number, withoutShortcut = false) => invoke<void>("remove_game", { id, withoutShortcut }),
  undoImport: (id: number) => invoke<string>("undo_import", { id }),
  restoreAll: () => invoke<RestoreReport>("restore_all"),
  listTags: () => invoke<string[]>("list_tags"),
  addTag: (id: number, tag: string) => invoke<Game>("add_tag", { id, tag }),
  removeTag: (id: number, tag: string) => invoke<Game>("remove_tag", { id, tag }),
  listCollections: () => invoke<Collection[]>("list_collections"),
  createCollection: (name: string) => invoke<Collection>("create_collection", { name }),
  renameCollection: (id: number, name: string) => invoke<void>("rename_collection", { id, name }),
  deleteCollection: (id: number) => invoke<void>("delete_collection", { id }),
  setInCollection: (collectionId: number, gameId: number, member: boolean) =>
    invoke<Game>("set_in_collection", { collectionId, gameId, member }),
  listViews: () => invoke<SavedView[]>("list_views"),
  saveView: (id: number | null, name: string, definition: ViewDefinition) =>
    invoke<SavedView>("save_view", { id, name, definition }),
  deleteView: (id: number) => invoke<void>("delete_view", { id }),
  listBoards: () => invoke<Board[]>("list_boards"),
  createBoard: (name: string) => invoke<Board>("create_board", { name }),
  saveBoard: (board: Board) => invoke<Board>("save_board", { board }),
  deleteBoard: (id: number) => invoke<void>("delete_board", { id }),
  importBackground: (path: string) => invoke<string>("import_background", { path }),
  artOptions: (id: number, kind: ArtKind) => invoke<ArtOption[]>("art_options", { id, kind }),
  artHistory: (id: number, kind: ArtKind) => invoke<ArtHistory>("art_history", { id, kind }),
  restoreArt: (id: number, artId: number) => invoke<Game>("restore_art", { id, artId }),
  /** Whether the current image follows the store or stays as it is. */
  setArtAuto: (id: number, kind: ArtKind, auto: boolean) => invoke<void>("set_art_auto", { id, kind, auto }),
  /** Looks for new images of all games in the background. */
  checkArt: () => invoke<void>("check_art"),
  setArtFromUrl: (id: number, kind: ArtKind, url: string, source: string) =>
    invoke<Game>("set_art_from_url", { id, kind, url, source }),
  setArtFromFile: (id: number, kind: ArtKind, path: string) => invoke<Game>("set_art_from_file", { id, kind, path }),
  reloadArt: (id: number) => invoke<Game>("reload_art", { id }),
  setCoverFromBytes: (id: number, bytes: Uint8Array) =>
    invoke<Game>("set_cover_from_bytes", bytes, { headers: { id: String(id) } }),
  refreshMetadata: (id: number) => invoke<Game>("refresh_metadata", { id }),
  getSettings: () => invoke<Settings>("get_settings"),
  /** Null keeps a key, an empty text removes it. */
  saveKeys: (keys: ArtworkKeys) => invoke<KeyChecks>("save_keys", { keys }),
  checkUpdate: (channel: UpdateChannel) => invoke<UpdateCheck>("check_update", { channel }),
  installUpdate: () => invoke<void>("install_update"),
  getPrefs: () => invoke<Record<string, string>>("get_prefs"),
  setPref: (key: string, value: string | null) => invoke<void>("set_pref", { key, value }),
  listBackups: () => invoke<BackupInfo[]>("list_backups"),
  createBackup: () => invoke<BackupInfo>("create_backup"),
  restoreBackup: (name: string) => invoke<ShortcutDifferences>("restore_backup", { name }),
  /** Why the library could not be opened at the start, if so. */
  startupProblem: () => invoke<Message | null>("startup_problem"),
  /** Whether the import journal was damaged at the start. Answers only once. */
  journalNotice: () => invoke<"restoredCopy" | "lost" | "unreadable" | null>("journal_notice"),
  /** Tries again, or starts an empty library and keeps the unreadable file. */
  reopenLibrary: (fresh: boolean) => invoke<void>("reopen_library", { fresh }),
  hideWindow: () => invoke<void>("hide_window"),
  quitApp: () => invoke<void>("quit_app"),
  setTrayTexts: (open: string, quit: string) => invoke<void>("set_tray_texts", { open, quit }),
  getAutostart: () => invoke<boolean>("get_autostart"),
  setAutostart: (on: boolean) => invoke<void>("set_autostart", { on }),
  logUi: (level: "error" | "debug", message: string) => invoke<void>("log_ui", { level, message }),
  isLogVerbose: () => invoke<boolean>("is_log_verbose"),
  /** Lasts until the app is restarted. */
  setLogVerbose: (on: boolean) => invoke<void>("set_log_verbose", { on }),
  openLogs: () => invoke<void>("open_logs"),
  openDataFolder: () => invoke<void>("open_data_folder"),
};
