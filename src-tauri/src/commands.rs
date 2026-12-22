//! Tauri commands called from the frontend.

use std::path::{Path, PathBuf};

use std::collections::HashMap;
use std::time::Duration;

use launcher_core::artwork::{ArtKind, ArtOption, ArtworkKeys};
use launcher_core::boards::Board;
use launcher_core::bookmarks::{
    self, Bookmark, BookmarkInput, BookmarkKind, LAUNCH_DELAY, LaunchSteps, run_launch,
};
use launcher_core::connectors::{self, CONNECTOR_PLATFORMS, InstalledGame, Scan};
use launcher_core::desktop_icons::{self, IconPosition};
use launcher_core::folders::{self, Choice, FolderGame, FolderScan, GameFolder};
use launcher_core::importer::EntryState;
use launcher_core::library::Library;
use launcher_core::locate::locate;
use launcher_core::model::{Collection, Game, GamePatch, GameSource, NewGame, Platform, Session};
use launcher_core::playtime::{Matcher, SystemProcesses};
use launcher_core::query::{GameQuery, SavedView, ViewDefinition};
use launcher_core::scanner::{self, Candidate};
use launcher_core::util::{now, path_key};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::AppState;

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Runs blocking work (network, disk) off the main thread.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> CmdResult<T> + Send + 'static,
) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(err)?
}

// ---- import -----------------------------------------------------------------

#[tauri::command]
pub fn scan_desktop(state: State<AppState>) -> Vec<Candidate> {
    desktop_candidates(&state)
}

fn desktop_candidates(state: &AppState) -> Vec<Candidate> {
    // Shortcuts we could only copy (public desktop) are still there: hide them.
    let kept: Vec<String> = state
        .importer
        .entries()
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.original_kept && e.state == EntryState::Moved)
        .map(|e| e.original_path.to_lowercase())
        .collect();
    scanner::scan_dirs(&scanner::desktop_dirs())
        .into_iter()
        .filter(|c| !c.title.to_lowercase().contains("prvds game launcher"))
        .filter(|c| !kept.contains(&c.path.to_lowercase()))
        .collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportFailure {
    path: String,
    error: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    imported: Vec<Game>,
    failed: Vec<ImportFailure>,
    /// Names of games whose shortcut had to stay on the desktop (no rights
    /// to delete it there, typically the public desktop).
    kept_on_desktop: Vec<String>,
}

#[tauri::command]
pub fn import_shortcuts(
    app: AppHandle,
    state: State<AppState>,
    paths: Vec<String>,
) -> ImportReport {
    let mut imported = Vec::new();
    let mut failed = Vec::new();
    let mut kept_on_desktop = Vec::new();
    // Remember where the icons sat, so "back to desktop" can put them there again.
    let positions = desktop_icons::read_positions();
    for path in paths {
        let pos = desktop_position(&positions, Path::new(&path));
        match import_one(&state, Path::new(&path), pos) {
            Ok((game, kept)) => {
                if kept {
                    kept_on_desktop.push(game.name.clone());
                }
                imported.push(game);
            }
            Err(error) => failed.push(ImportFailure { path, error }),
        }
    }
    let ids: Vec<i64> = imported.iter().map(|g| g.id).collect();
    std::thread::spawn(move || enrich_games(app, ids));
    ImportReport {
        imported,
        failed,
        kept_on_desktop,
    }
}

/// The icon position of `path`, if the file lies directly on the desktop.
fn desktop_position(
    positions: &HashMap<String, IconPosition>,
    path: &Path,
) -> Option<IconPosition> {
    let on_desktop = path
        .parent()
        .is_some_and(|dir| scanner::desktop_dirs().iter().any(|d| d == dir));
    let name = path.file_name()?.to_string_lossy();
    on_desktop
        .then(|| positions.get(&desktop_icons::key(&name)).copied())
        .flatten()
}

/// Imports one shortcut. The flag says whether the original had to stay.
fn import_one(state: &AppState, path: &Path, pos: Option<IconPosition>) -> CmdResult<(Game, bool)> {
    let candidate = scanner::inspect(path).ok_or("Keine Verknüpfung")?;
    let entry = state.importer.move_in_at(path, pos).map_err(err)?;
    let install = locate(
        candidate.platform,
        candidate.platform_id.as_deref(),
        candidate
            .info
            .target
            .as_deref()
            .filter(|_| candidate.kind != scanner::ShortcutKind::Url),
        &candidate.title,
    );
    let new = NewGame {
        name: candidate.title,
        platform: Some(candidate.platform),
        platform_id: candidate.platform_id,
        shortcut_path: entry.stored_path.clone(),
        original_path: Some(entry.original_path.clone()),
        journal_id: Some(entry.id.clone()),
        launch_target: candidate.info.target,
        install_dir: install.install_dir,
        process_exe: install.process_exe,
        ..Default::default()
    };
    let lib = state.lib.lock().unwrap();
    match lib.add_game(&new) {
        Ok(g) => Ok((g, entry.original_kept)),
        Err(e) => {
            // Keep desktop and library consistent: put the shortcut back.
            let _ = state.importer.restore(&entry.id);
            Err(err(e))
        }
    }
}

// ---- launchers (connectors) ---------------------------------------------------

/// Moves desktop shortcuts of launcher games off the desktop, the same safe
/// way as a desktop import (journal, icon position), so "back to desktop"
/// can restore them. Returns the games that got a shortcut tidied away.
#[tauri::command]
pub async fn tidy_desktop(app: AppHandle) -> CmdResult<Vec<Game>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let games: Vec<Game> = state
            .lib
            .lock()
            .unwrap()
            .games()
            .map_err(err)?
            .into_iter()
            .filter(|g| g.source != GameSource::Desktop && g.journal_id.is_none())
            .collect();
        if games.is_empty() {
            return Ok(Vec::new());
        }
        let positions = desktop_icons::read_positions();
        let mut done = Vec::new();
        let mut used = std::collections::HashSet::new();
        for c in desktop_candidates(&state) {
            let Some(game) = games
                .iter()
                .find(|g| !used.contains(&g.id) && connectors::shortcut_matches(&c, g))
            else {
                continue;
            };
            let path = Path::new(&c.path);
            let Ok(entry) = state
                .importer
                .move_in_at(path, desktop_position(&positions, path))
            else {
                continue;
            };
            let lib = state.lib.lock().unwrap();
            if lib
                .set_desktop_shortcut(game.id, Some(&entry.id), Some(&entry.original_path))
                .is_err()
            {
                let _ = state.importer.restore(&entry.id);
                continue;
            }
            used.insert(game.id);
            if let Ok(g) = lib.game(game.id) {
                done.push(g);
            }
        }
        Ok(done)
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherCandidate {
    game: InstalledGame,
    /// The library game it matches, if any.
    existing_id: Option<i64>,
    /// For games from the user's folders: what can be corrected.
    folder: Option<FolderGame>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherScan {
    games: Vec<LauncherCandidate>,
    /// The user's folders that can't be reached right now.
    offline: Vec<String>,
}

/// Everything installed: what the launchers report and what lies in the
/// user's folders. Takes a while, so never call it with the library locked.
fn scan_installed(state: &AppState) -> CmdResult<(Scan, Vec<FolderScan>)> {
    let (folders, choices) = {
        let lib = state.lib.lock().unwrap();
        (
            lib.game_folders().map_err(err)?,
            lib.folder_choices().map_err(err)?,
        )
    };
    let mut scan = connectors::scan(&CONNECTOR_PLATFORMS);
    let folders = folders::scan_folders(&folders, &choices);
    folders::merge(&mut scan, &folders);
    Ok((scan, folders))
}

/// All installed games, for the import screen.
#[tauri::command]
pub async fn scan_launchers(app: AppHandle) -> CmdResult<LauncherScan> {
    blocking(move || {
        let state = app.state::<AppState>();
        let (scan, folders) = scan_installed(&state)?;
        let mut by_dir: HashMap<String, FolderGame> = folders
            .into_iter()
            .flat_map(|f| f.games)
            .map(|g| (path_key(g.dir()), g))
            .collect();
        let library = state.lib.lock().unwrap().games().map_err(err)?;
        let games = scan
            .games
            .into_iter()
            .map(|game| {
                let existing_id = connectors::match_existing(&game, &library).map(|x| x.id);
                let mut folder = game
                    .install_dir
                    .as_deref()
                    .filter(|_| game.from_folder)
                    .and_then(|d| by_dir.remove(&path_key(d)));
                if existing_id.is_none()
                    && let Some(f) = &mut folder
                {
                    f.list_exes();
                }
                LauncherCandidate {
                    game,
                    existing_id,
                    folder,
                }
            })
            .collect();
        Ok(LauncherScan {
            games,
            offline: scan.offline,
        })
    })
    .await
}

/// Adds launcher games to the library. Games that are already there (e.g.
/// from a desktop shortcut) only get the missing store data filled in.
#[tauri::command]
pub fn import_launcher_games(
    app: AppHandle,
    state: State<AppState>,
    games: Vec<InstalledGame>,
) -> CmdResult<Vec<Game>> {
    let lib = state.lib.lock().unwrap();
    let existing = lib.games().map_err(err)?;
    let mut out = Vec::new();
    let mut new_ids = Vec::new();
    for g in games {
        let game = match connectors::match_existing(&g, &existing) {
            Some(known) => lib
                .fill_store_info(
                    known.id,
                    g.platform,
                    g.store_id(),
                    g.install_dir.as_deref(),
                    g.process_exe.as_deref(),
                )
                .map_err(err)?,
            None => {
                let (target, args) = g.launch_parts();
                let added = lib
                    .add_game(&NewGame {
                        name: g.name.clone(),
                        platform: Some(g.platform),
                        platform_id: g.store_id().map(str::to_string),
                        launch_target: Some(target),
                        launch_args: args,
                        install_dir: g.install_dir.clone(),
                        process_exe: g.process_exe.clone(),
                        source: if g.from_folder {
                            GameSource::Folder
                        } else {
                            GameSource::Connector
                        },
                        ..Default::default()
                    })
                    .map_err(err)?;
                new_ids.push(added.id);
                added
            }
        };
        out.push(game);
    }
    drop(lib);
    std::thread::spawn(move || enrich_games(app, new_ids));
    Ok(out)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    /// Games newly found in the launchers that are not in the library yet.
    new_games: usize,
    /// Games no launcher or folder has any more.
    uninstalled: Vec<Game>,
    /// Games that were marked uninstalled and are back.
    reinstalled: Vec<Game>,
}

/// Start-up check: which games from launchers and folders are (still) installed?
#[tauri::command]
pub async fn sync_launchers(app: AppHandle) -> CmdResult<SyncReport> {
    blocking(move || {
        let state = app.state::<AppState>();
        let (scan, _) = scan_installed(&state)?;
        let lib = state.lib.lock().unwrap();
        let games = lib.games().map_err(err)?;
        let mut report = SyncReport {
            new_games: 0,
            uninstalled: Vec::new(),
            reinstalled: Vec::new(),
        };
        for f in &scan.games {
            match connectors::match_existing(f, &games) {
                Some(g) => {
                    if !g.installed {
                        lib.set_installed(g.id, true).map_err(err)?;
                        report.reinstalled.push(lib.game(g.id).map_err(err)?);
                    }
                }
                None => report.new_games += 1,
            }
        }
        for g in connectors::uninstalled(&scan, &games) {
            lib.set_installed(g.id, false).map_err(err)?;
            report.uninstalled.push(lib.game(g.id).map_err(err)?);
        }
        Ok(report)
    })
    .await
}

// ---- the user's game folders --------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformCount {
    platform: Platform,
    games: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderStatus {
    #[serde(flatten)]
    folder: GameFolder,
    /// False if it can't be reached, e.g. on an unplugged drive.
    available: bool,
    /// What was recognised in it, without corrections; most games first.
    detected: Vec<PlatformCount>,
}

impl From<FolderScan> for FolderStatus {
    fn from(scan: FolderScan) -> Self {
        let mut detected: Vec<PlatformCount> = Platform::ALL
            .into_iter()
            .map(|platform| PlatformCount {
                platform,
                games: scan
                    .games
                    .iter()
                    .filter(|g| g.detected.platform == platform)
                    .count(),
            })
            .filter(|c| c.games > 0)
            .collect();
        detected.sort_by_key(|c| std::cmp::Reverse(c.games));
        Self {
            folder: scan.folder,
            available: scan.available,
            detected,
        }
    }
}

#[tauri::command]
pub async fn list_game_folders(app: AppHandle) -> CmdResult<Vec<FolderStatus>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let folders = state.lib.lock().unwrap().game_folders().map_err(err)?;
        let scans = folders::scan_folders(&folders, &Default::default());
        Ok(scans.into_iter().map(Into::into).collect())
    })
    .await
}

#[tauri::command]
pub fn add_game_folder(state: State<AppState>, path: String) -> CmdResult<()> {
    let lib = state.lib.lock().unwrap();
    lib.add_game_folder(&path).map_err(err)
}

#[tauri::command]
pub fn remove_game_folder(state: State<AppState>, id: i64) -> CmdResult<()> {
    let lib = state.lib.lock().unwrap();
    lib.remove_game_folder(id).map_err(err)
}

/// Corrects the store of a folder (`None`: recognise it again). Returns the
/// library games that changed with it.
#[tauri::command]
pub async fn set_game_folder_platform(
    app: AppHandle,
    id: i64,
    platform: Option<Platform>,
) -> CmdResult<Vec<Game>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let (folder, choices) = {
            let lib = state.lib.lock().unwrap();
            lib.set_game_folder_platform(id, platform).map_err(err)?;
            let folders = lib.game_folders().map_err(err)?;
            let folder = folders.into_iter().find(|f| f.id == id);
            (
                folder.ok_or("Der Ordner ist nicht mehr eingetragen")?,
                lib.folder_choices().map_err(err)?,
            )
        };
        let scan = folders::scan_folder(&folder, &choices);
        adopt_platforms(&state.lib.lock().unwrap(), &scan)
    })
    .await
}

fn adopt_platforms(lib: &Library, scan: &FolderScan) -> CmdResult<Vec<Game>> {
    let games = lib.games().map_err(err)?;
    let mut changed = Vec::new();
    for found in scan.games.iter().map(FolderGame::resolve) {
        if let Some(g) = connectors::match_existing(&found, &games)
            && lib
                .adopt_platform(g.id, found.platform, found.store_id())
                .map_err(err)?
        {
            changed.push(lib.game(g.id).map_err(err)?);
        }
    }
    Ok(changed)
}

/// Remembers a correction for a found game and returns the game with it.
#[tauri::command]
pub fn set_folder_choice(
    state: State<AppState>,
    mut found: FolderGame,
    choice: Choice,
) -> CmdResult<InstalledGame> {
    let lib = state.lib.lock().unwrap();
    lib.set_folder_choice(found.dir(), &choice).map_err(err)?;
    found.choice = choice;
    Ok(found.resolve())
}

/// Fetches covers, hero images and metadata for freshly imported games.
fn enrich_games(app: AppHandle, ids: Vec<i64>) {
    let state = app.state::<AppState>();
    for id in ids {
        let Ok(game) = state.lib.lock().unwrap().game(id) else {
            continue;
        };
        let mut patch = GamePatch::default();
        if game.cover_path.is_none()
            && let Some(o) = state.art.best(&game, ArtKind::Cover)
            && let Ok(p) = download_art(&state, &game, ArtKind::Cover, &o.url)
        {
            patch.cover_path = Some(Some(p));
        }
        if game.hero_path.is_none()
            && let Some(o) = state.art.best(&game, ArtKind::Hero)
            && let Ok(p) = download_art(&state, &game, ArtKind::Hero, &o.url)
        {
            patch.hero_path = Some(Some(p));
        }
        if let Some(m) = state.art.metadata(&game) {
            patch.genre = m.genre.map(Some);
            patch.release_year = m.release_year.map(Some);
            patch.developer = m.developer.map(Some);
            patch.summary = m.summary.map(Some);
        }
        if let Ok(updated) = state.lib.lock().unwrap().update_game(id, &patch) {
            let _ = app.emit("game-updated", updated);
        }
    }
}

fn art_file(state: &AppState, game: &Game, kind: ArtKind, ext: &str) -> PathBuf {
    let k = match kind {
        ArtKind::Cover => "cover",
        ArtKind::Hero => "hero",
    };
    state
        .covers_dir()
        .join(format!("{}-{k}-{}.{ext}", game.id, now()))
}

fn ext_of(s: &str) -> &str {
    let lower = s.to_ascii_lowercase();
    let clean = lower.split(['?', '#']).next().unwrap_or("");
    for e in ["png", "webp", "jpeg", "gif"] {
        if clean.ends_with(&format!(".{e}")) {
            return e;
        }
    }
    "jpg"
}

fn download_art(state: &AppState, game: &Game, kind: ArtKind, url: &str) -> CmdResult<String> {
    let dest = art_file(state, game, kind, ext_of(url));
    state.art.download(url, &dest, kind).map_err(err)?;
    Ok(dest.to_string_lossy().into_owned())
}

fn remove_art_file(state: &AppState, path: Option<&str>) {
    if let Some(p) = path {
        // Only ever delete inside our own covers folder.
        if Path::new(p).starts_with(state.covers_dir()) {
            let _ = std::fs::remove_file(p);
        }
    }
}

// ---- games ------------------------------------------------------------------

#[tauri::command]
pub fn list_games(state: State<AppState>) -> CmdResult<Vec<Game>> {
    state.lib.lock().unwrap().games().map_err(err)
}

/// Ids of the games matching the query, in display order.
#[tauri::command]
pub fn query_games(state: State<AppState>, query: GameQuery) -> CmdResult<Vec<i64>> {
    let games = state.lib.lock().unwrap().games().map_err(err)?;
    Ok(query
        .apply(&games, now())
        .into_iter()
        .map(|g| g.id)
        .collect())
}

#[tauri::command]
pub fn get_game(state: State<AppState>, id: i64) -> CmdResult<Game> {
    state.lib.lock().unwrap().game(id).map_err(err)
}

#[tauri::command]
pub fn update_game(state: State<AppState>, id: i64, patch: GamePatch) -> CmdResult<Game> {
    state
        .lib
        .lock()
        .unwrap()
        .update_game(id, &patch)
        .map_err(err)
}

/// Progress of a launch with bookmarks, for the countdown in the UI.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LaunchProgress {
    game_id: i64,
    /// Set once the bookmarks are open and the game is about to start.
    starts_in_ms: Option<u64>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BookmarkFailed {
    name: String,
    error: String,
}

/// Clears the countdown however the launch ends.
struct ProgressEnd<'a>(&'a AppHandle);

impl Drop for ProgressEnd<'_> {
    fn drop(&mut self) {
        let _ = self.0.emit("launch-progress", None::<LaunchProgress>);
    }
}

struct GameLaunch<'a> {
    app: &'a AppHandle,
    state: &'a AppState,
    game: &'a Game,
}

impl LaunchSteps for GameLaunch<'_> {
    fn open(&mut self, bookmark: &Bookmark) -> CmdResult<()> {
        bookmarks::open(bookmark).map_err(err)
    }

    fn failed(&mut self, bookmark: &Bookmark, error: String) {
        let name = bookmark.name.clone();
        let _ = self
            .app
            .emit("bookmark-failed", BookmarkFailed { name, error });
    }

    fn waiting(&mut self, delay: Duration) {
        let _ = self.app.emit(
            "launch-progress",
            LaunchProgress {
                game_id: self.game.id,
                starts_in_ms: Some(delay.as_millis() as u64),
            },
        );
    }

    fn start(&mut self) -> CmdResult<()> {
        start(self.game)?;
        let at = now();
        let lib = self.state.lib.lock().unwrap();
        lib.record_launch(self.game.id, at).map_err(err)?;
        self.state
            .tracker
            .lock()
            .unwrap()
            .launched(self.game.id, matcher_of(self.game), at);
        Ok(())
    }
}

fn matcher_of(game: &Game) -> Matcher {
    Matcher {
        install_dir: game.install_dir.clone(),
        exe_name: game.process_exe.clone(),
    }
}

/// Whether the game runs already, also when it was started elsewhere.
fn is_active(state: &AppState, game: &Game) -> bool {
    let procs = SystemProcesses::new().snapshot();
    let tracker = state.tracker.lock().unwrap();
    tracker.is_active(game.id, &matcher_of(game), &procs)
}

/// Starts a game, with its bookmarks first if asked for (`with_bookmarks`) or
/// set as the game's default. Returns `None` when the user cancelled.
#[tauri::command]
pub async fn launch_game(
    app: AppHandle,
    id: i64,
    with_bookmarks: Option<bool>,
) -> CmdResult<Option<Game>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let pass = state
            .launches
            .enter()
            .ok_or("Es wird gerade schon ein Spiel gestartet")?;
        let game = state.lib.lock().unwrap().game(id).map_err(err)?;
        check_startable(&game)?;
        // Nothing may open next to a running game.
        let marks: &[Bookmark] = if with_bookmarks.unwrap_or(game.launch_with_bookmarks)
            && game.bookmarks.iter().any(|b| b.enabled)
            && !is_active(&state, &game)
        {
            &game.bookmarks
        } else {
            &[]
        };
        let _end = (!marks.is_empty()).then(|| {
            let progress = LaunchProgress {
                game_id: id,
                starts_in_ms: None,
            };
            let _ = app.emit("launch-progress", progress);
            ProgressEnd(&app)
        });
        let mut steps = GameLaunch {
            app: &app,
            state: &state,
            game: &game,
        };
        if !run_launch(marks, LAUNCH_DELAY, &pass.ticket, &mut steps)? {
            return Ok(None);
        }
        let game = state.lib.lock().unwrap().game(id).map_err(err)?;
        let _ = app.emit("game-updated", game.clone());
        Ok(Some(game))
    })
    .await
}

/// Calls off a launch that is still opening bookmarks or waiting.
#[tauri::command]
pub fn cancel_launch(state: State<AppState>) -> bool {
    state.launches.cancel()
}

#[tauri::command]
pub fn save_bookmark(
    state: State<AppState>,
    game_id: i64,
    id: Option<i64>,
    bookmark: BookmarkInput,
) -> CmdResult<Game> {
    let lib = state.lib.lock().unwrap();
    lib.save_bookmark(game_id, id, bookmark).map_err(err)
}

#[tauri::command]
pub fn delete_bookmark(state: State<AppState>, game_id: i64, id: i64) -> CmdResult<Game> {
    let lib = state.lib.lock().unwrap();
    lib.delete_bookmark(game_id, id).map_err(err)
}

/// Opens a single bookmark. Programs only while the game is not running.
#[tauri::command]
pub async fn open_bookmark(app: AppHandle, game_id: i64, id: i64) -> CmdResult<()> {
    blocking(move || {
        let state = app.state::<AppState>();
        let game = state.lib.lock().unwrap().game(game_id).map_err(err)?;
        let mark = game
            .bookmarks
            .iter()
            .find(|b| b.id == id)
            .ok_or("Bookmark nicht gefunden")?;
        if mark.kind == BookmarkKind::Program {
            // Also keeps a game from starting while the program opens.
            let _pass = state
                .launches
                .enter()
                .ok_or("Es wird gerade schon ein Spiel gestartet")?;
            if is_active(&state, &game) {
                return Err("Das Spiel läuft. Programme lassen sich erst danach öffnen.".into());
            }
            return bookmarks::open(mark).map_err(err);
        }
        bookmarks::open(mark).map_err(err)
    })
    .await
}

/// Whether there is something to start. Checked before any bookmark opens.
fn check_startable(game: &Game) -> CmdResult<()> {
    if !game.shortcut_path.is_empty() {
        if !Path::new(&game.shortcut_path).exists() {
            return Err(format!(
                "Verknüpfung nicht gefunden: {}",
                game.shortcut_path
            ));
        }
        return Ok(());
    }
    let target = game
        .launch_target
        .as_deref()
        .ok_or("Für dieses Spiel ist nicht bekannt, wie es gestartet wird")?;
    if !target.contains("://") && !Path::new(target).exists() {
        return Err(format!("Programm nicht gefunden: {target}"));
    }
    Ok(())
}

/// Starts a game: through its shortcut (desktop imports) or straight via the
/// store URL / exe the launcher told us (connector games).
fn start(game: &Game) -> CmdResult<()> {
    check_startable(game)?;
    if !game.shortcut_path.is_empty() {
        return open::that_detached(&game.shortcut_path).map_err(err);
    }
    let target = game.launch_target.as_deref().unwrap_or_default();
    if target.contains("://") {
        return open::that_detached(target).map_err(err);
    }
    let mut cmd = std::process::Command::new(target);
    cmd.args(split_args(game.launch_args.as_deref().unwrap_or("")));
    if let Some(dir) = Path::new(target).parent() {
        cmd.current_dir(dir);
    }
    cmd.spawn().map(|_| ()).map_err(err)
}

/// Splits a command line into arguments, keeping "quoted parts" together.
fn split_args(args: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in args.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[tauri::command]
pub fn running_games(state: State<AppState>) -> Vec<i64> {
    state
        .tracker
        .lock()
        .unwrap()
        .running()
        .into_iter()
        .collect()
}

#[tauri::command]
pub fn sessions(state: State<AppState>, id: i64) -> CmdResult<Vec<Session>> {
    state.lib.lock().unwrap().sessions(id).map_err(err)
}

/// Puts the shortcut back on the desktop and removes the game from the library.
#[tauri::command]
pub fn undo_import(state: State<AppState>, id: i64) -> CmdResult<String> {
    let (restored, pos) = restore_game(&state, id)?;
    place_icons(pos.into_iter().collect());
    Ok(restored.to_string_lossy().into_owned())
}

/// Removes a game that has no shortcut to put back (launcher games). Play
/// history goes with it; the game itself stays installed.
#[tauri::command]
pub fn remove_game(state: State<AppState>, id: i64) -> CmdResult<()> {
    let game = state.lib.lock().unwrap().game(id).map_err(err)?;
    if game.source == GameSource::Desktop && game.journal_id.is_some() {
        return Err("Dieses Spiel kommt vom Desktop. Leg es zurück auf den Desktop.".into());
    }
    // A launcher game whose shortcut we tidied away: put the shortcut back first.
    if game.journal_id.is_some() {
        let (_, pos) = restore_game(&state, id)?;
        place_icons(pos.into_iter().collect());
    }
    let lib = state.lib.lock().unwrap();
    lib.delete_game(id).map_err(err)?;
    remove_art_file(&state, game.cover_path.as_deref());
    remove_art_file(&state, game.hero_path.as_deref());
    Ok(())
}

/// Puts a game's shortcut back and removes the game (launcher games stay). Returns the restored
/// path and, if known, the icon's old desktop position for that file.
fn restore_game(state: &AppState, id: i64) -> CmdResult<(PathBuf, Option<(String, IconPosition)>)> {
    let lib = state.lib.lock().unwrap();
    let game = lib.game(id).map_err(err)?;
    let journal_id = game
        .journal_id
        .clone()
        .ok_or("Für dieses Spiel gibt es keinen Import-Eintrag")?;
    let position = state
        .importer
        .entry(&journal_id)
        .ok()
        .and_then(|e| e.desktop_position);
    let restored = state.importer.restore(&journal_id).map_err(err)?;
    if game.source != GameSource::Desktop {
        // The game comes from a launcher or folder and stays; only its shortcut goes back.
        lib.set_desktop_shortcut(id, None, None).map_err(err)?;
    } else {
        lib.delete_game(id).map_err(err)?;
        remove_art_file(state, game.cover_path.as_deref());
        remove_art_file(state, game.hero_path.as_deref());
    }
    let placement = position.zip(
        restored
            .file_name()
            .map(|n| n.to_string_lossy().into_owned()),
    );
    Ok((restored, placement.map(|(p, n)| (n, p))))
}

/// Moves restored icons back to their old spots, in the background: Explorer
/// needs a moment to show new files before they can be positioned.
fn place_icons(items: Vec<(String, IconPosition)>) {
    if !items.is_empty() {
        std::thread::spawn(move || {
            desktop_icons::apply_positions_when_visible(items, Duration::from_secs(5))
        });
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreReport {
    restored: usize,
    failed: Vec<ImportFailure>,
}

#[tauri::command]
pub fn restore_all(state: State<AppState>) -> CmdResult<RestoreReport> {
    let games = state.lib.lock().unwrap().games().map_err(err)?;
    let mut restored = 0;
    let mut failed = Vec::new();
    let mut placements = Vec::new();
    for g in games.into_iter().filter(|g| g.journal_id.is_some()) {
        match restore_game(&state, g.id) {
            Ok((_, placement)) => {
                restored += 1;
                placements.extend(placement);
            }
            Err(error) => failed.push(ImportFailure {
                path: g.shortcut_path,
                error,
            }),
        }
    }
    place_icons(placements);
    Ok(RestoreReport { restored, failed })
}

// ---- tags & collections -----------------------------------------------------

#[tauri::command]
pub fn list_tags(state: State<AppState>) -> CmdResult<Vec<String>> {
    state.lib.lock().unwrap().tags().map_err(err)
}

#[tauri::command]
pub fn add_tag(state: State<AppState>, id: i64, tag: String) -> CmdResult<Game> {
    state.lib.lock().unwrap().add_tag(id, &tag).map_err(err)
}

#[tauri::command]
pub fn remove_tag(state: State<AppState>, id: i64, tag: String) -> CmdResult<Game> {
    state.lib.lock().unwrap().remove_tag(id, &tag).map_err(err)
}

#[tauri::command]
pub fn list_collections(state: State<AppState>) -> CmdResult<Vec<Collection>> {
    state.lib.lock().unwrap().collections().map_err(err)
}

#[tauri::command]
pub fn create_collection(state: State<AppState>, name: String) -> CmdResult<Collection> {
    state
        .lib
        .lock()
        .unwrap()
        .create_collection(&name)
        .map_err(err)
}

#[tauri::command]
pub fn rename_collection(state: State<AppState>, id: i64, name: String) -> CmdResult<()> {
    state
        .lib
        .lock()
        .unwrap()
        .rename_collection(id, &name)
        .map_err(err)
}

#[tauri::command]
pub fn delete_collection(state: State<AppState>, id: i64) -> CmdResult<()> {
    state.lib.lock().unwrap().delete_collection(id).map_err(err)
}

#[tauri::command]
pub fn set_in_collection(
    state: State<AppState>,
    collection_id: i64,
    game_id: i64,
    member: bool,
) -> CmdResult<Game> {
    state
        .lib
        .lock()
        .unwrap()
        .set_in_collection(collection_id, game_id, member)
        .map_err(err)
}

// ---- saved views ------------------------------------------------------------

#[tauri::command]
pub fn list_views(state: State<AppState>) -> CmdResult<Vec<SavedView>> {
    state.lib.lock().unwrap().views().map_err(err)
}

#[tauri::command]
pub fn save_view(
    state: State<AppState>,
    id: Option<i64>,
    name: String,
    definition: ViewDefinition,
) -> CmdResult<SavedView> {
    state
        .lib
        .lock()
        .unwrap()
        .save_view(id, &name, &definition)
        .map_err(err)
}

#[tauri::command]
pub fn delete_view(state: State<AppState>, id: i64) -> CmdResult<()> {
    state.lib.lock().unwrap().delete_view(id).map_err(err)
}

// ---- boards -------------------------------------------------------------------

#[tauri::command]
pub fn list_boards(state: State<AppState>) -> CmdResult<Vec<Board>> {
    state.lib.lock().unwrap().boards().map_err(err)
}

#[tauri::command]
pub fn create_board(state: State<AppState>, name: String) -> CmdResult<Board> {
    state.lib.lock().unwrap().create_board(&name).map_err(err)
}

#[tauri::command]
pub fn save_board(state: State<AppState>, board: Board) -> CmdResult<Board> {
    let saved = state.lib.lock().unwrap().save_board(&board).map_err(err)?;
    prune_backgrounds(&state);
    Ok(saved)
}

#[tauri::command]
pub fn delete_board(state: State<AppState>, id: i64) -> CmdResult<()> {
    state.lib.lock().unwrap().delete_board(id).map_err(err)?;
    prune_backgrounds(&state);
    Ok(())
}

/// Copies a picture or video into the app's backgrounds folder (so the
/// board keeps it even if the original moves) and returns the copy's path.
/// It is only kept once a board using it is saved.
#[tauri::command]
pub async fn import_background(app: AppHandle, path: String) -> CmdResult<String> {
    use launcher_core::boards::BACKGROUND_EXTENSIONS;
    const MAX_BYTES: u64 = 500 * 1024 * 1024;
    blocking(move || {
        let state = app.state::<AppState>();
        let src = Path::new(&path);
        let ext = src
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !BACKGROUND_EXTENSIONS.contains(&ext.as_str()) {
            return Err(
                "Bitte ein Bild (JPG, PNG, WEBP, GIF) oder Video (MP4, WEBM) wählen".into(),
            );
        }
        let size = std::fs::metadata(src).map_err(err)?.len();
        if size > MAX_BYTES {
            return Err("Die Datei ist größer als 500 MB".into());
        }
        let dir = state.backgrounds_dir();
        std::fs::create_dir_all(&dir).map_err(err)?;
        let dest = dir.join(format!("{}.{ext}", now_millis()));
        std::fs::copy(src, &dest).map_err(err)?;
        Ok(dest.to_string_lossy().into_owned())
    })
    .await
}

fn now_millis() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default()
}

/// Deletes background files no board uses any more. Files copied in the
/// last hour are kept: they may belong to a board still being edited.
fn prune_backgrounds(state: &AppState) {
    let Ok(boards) = state.lib.lock().unwrap().boards() else {
        return;
    };
    let used: std::collections::HashSet<PathBuf> = boards
        .iter()
        .filter_map(|b| b.background.as_ref())
        .filter(|bg| bg.kind != "preset")
        .map(|bg| PathBuf::from(&bg.value))
        .collect();
    let Ok(entries) = std::fs::read_dir(state.backgrounds_dir()) else {
        return;
    };
    for e in entries.flatten() {
        let path = e.path();
        let recent = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age.as_secs() < 3600);
        if !recent && !used.contains(&path) {
            let _ = std::fs::remove_file(&path);
        }
    }
}

// ---- artwork & metadata -----------------------------------------------------

#[tauri::command]
pub async fn art_options(app: AppHandle, id: i64, kind: ArtKind) -> CmdResult<Vec<ArtOption>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let game = state.lib.lock().unwrap().game(id).map_err(err)?;
        Ok(state.art.options(&game, kind))
    })
    .await
}

fn apply_art(state: &AppState, id: i64, kind: ArtKind, new_path: String) -> CmdResult<Game> {
    let lib = state.lib.lock().unwrap();
    let game = lib.game(id).map_err(err)?;
    let (old, patch) = match kind {
        ArtKind::Cover => (
            game.cover_path.clone(),
            GamePatch {
                cover_path: Some(Some(new_path)),
                ..Default::default()
            },
        ),
        ArtKind::Hero => (
            game.hero_path.clone(),
            GamePatch {
                hero_path: Some(Some(new_path)),
                ..Default::default()
            },
        ),
    };
    let updated = lib.update_game(id, &patch).map_err(err)?;
    remove_art_file(state, old.as_deref());
    Ok(updated)
}

#[tauri::command]
pub async fn set_art_from_url(
    app: AppHandle,
    id: i64,
    kind: ArtKind,
    url: String,
) -> CmdResult<Game> {
    blocking(move || {
        let state = app.state::<AppState>();
        let game = state.lib.lock().unwrap().game(id).map_err(err)?;
        let path = download_art(&state, &game, kind, &url)?;
        let updated = apply_art(&state, id, kind, path)?;
        let _ = app.emit("game-updated", updated.clone());
        Ok(updated)
    })
    .await
}

#[tauri::command]
pub fn set_art_from_file(
    app: AppHandle,
    state: State<AppState>,
    id: i64,
    kind: ArtKind,
    path: String,
) -> CmdResult<Game> {
    let game = state.lib.lock().unwrap().game(id).map_err(err)?;
    let ext = ext_of(&path);
    if !["png", "jpg", "jpeg", "webp", "gif"].contains(&ext)
        && !path.to_ascii_lowercase().ends_with(".jpg")
    {
        return Err("Bitte eine Bilddatei wählen (PNG, JPG, WEBP)".into());
    }
    let dest = art_file(&state, &game, kind, ext);
    std::fs::copy(&path, &dest).map_err(err)?;
    let updated = apply_art(&state, id, kind, dest.to_string_lossy().into_owned())?;
    let _ = app.emit("game-updated", updated.clone());
    Ok(updated)
}

/// Uses an image dropped into the window. With the window's own file drop
/// turned off (it would block dragging games inside the app on Windows),
/// the page only gets the file's bytes, not its path.
#[tauri::command]
pub fn set_art_from_bytes(
    app: AppHandle,
    state: State<AppState>,
    id: i64,
    kind: ArtKind,
    name: String,
    bytes: Vec<u8>,
) -> CmdResult<Game> {
    const MAX_BYTES: usize = 25 * 1024 * 1024;
    let game = state.lib.lock().unwrap().game(id).map_err(err)?;
    let ext = ext_of(&name).to_ascii_lowercase();
    if !["png", "jpg", "jpeg", "webp", "gif"].contains(&ext.as_str()) {
        return Err("Bitte eine Bilddatei wählen (PNG, JPG, WEBP)".into());
    }
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return Err("Das Bild ist leer oder größer als 25 MB".into());
    }
    let dest = art_file(&state, &game, kind, &ext);
    let bytes = launcher_core::artwork::fit_image(&bytes, &dest, kind).unwrap_or(bytes);
    std::fs::write(&dest, &bytes).map_err(err)?;
    let updated = apply_art(&state, id, kind, dest.to_string_lossy().into_owned())?;
    let _ = app.emit("game-updated", updated.clone());
    Ok(updated)
}

/// Replaces cover and hero with the best art found now (official store art
/// first). Images nothing was found for stay as they are.
#[tauri::command]
pub async fn reload_art(app: AppHandle, id: i64) -> CmdResult<Game> {
    blocking(move || {
        let state = app.state::<AppState>();
        let game = state.lib.lock().unwrap().game(id).map_err(err)?;
        let mut updated = game.clone();
        for kind in [ArtKind::Cover, ArtKind::Hero] {
            if let Some(o) = state.art.best(&game, kind)
                && let Ok(path) = download_art(&state, &game, kind, &o.url)
            {
                updated = apply_art(&state, id, kind, path)?;
            }
        }
        let _ = app.emit("game-updated", updated.clone());
        Ok(updated)
    })
    .await
}

/// Reloads metadata and fills in missing images.
#[tauri::command]
pub async fn refresh_metadata(app: AppHandle, id: i64) -> CmdResult<Game> {
    blocking(move || {
        enrich_games(app.clone(), vec![id]);
        app.state::<AppState>()
            .lib
            .lock()
            .unwrap()
            .game(id)
            .map_err(err)
    })
    .await
}

// ---- settings ---------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// App version, e.g. `0.2.0` or `0.2.0-dev.42` for dev builds.
    version: String,
    keys: ArtworkKeys,
    data_dir: String,
    shortcuts_dir: String,
    desktop_dirs: Vec<String>,
}

#[tauri::command]
pub fn get_settings(app: AppHandle, state: State<AppState>) -> Settings {
    Settings {
        version: app.package_info().version.to_string(),
        keys: state.secrets.load(),
        data_dir: state.data_dir.to_string_lossy().into_owned(),
        shortcuts_dir: state
            .importer
            .shortcuts_dir()
            .to_string_lossy()
            .into_owned(),
        desktop_dirs: scanner::desktop_dirs()
            .iter()
            .map(|d| d.to_string_lossy().into_owned())
            .collect(),
    }
}

#[tauri::command]
pub fn save_keys(state: State<AppState>, keys: ArtworkKeys) -> CmdResult<()> {
    state.secrets.save(&keys).map_err(err)?;
    state.art.set_keys(keys);
    Ok(())
}

#[tauri::command]
pub fn open_data_folder(state: State<AppState>) -> CmdResult<()> {
    open::that_detached(&state.data_dir).map_err(err)
}
