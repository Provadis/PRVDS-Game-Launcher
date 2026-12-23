//! Tauri commands called from the frontend.

use std::path::{Path, PathBuf};

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use launcher_core::artwork::{ArtKind, ArtOption, ArtworkKeys};
use launcher_core::boards::Board;
use launcher_core::bookmarks::{
    self, Bookmark, BookmarkInput, BookmarkKind, LAUNCH_DELAY, LaunchSteps, run_launch,
};
use launcher_core::bulk::{BulkResult, BulkStep};
use launcher_core::connectors::{self, CONNECTOR_PLATFORMS, InstalledGame};
use launcher_core::desktop_icons::{self, IconPosition};
use launcher_core::folders::{GameFolder, scan_folder};
use launcher_core::importer::EntryState;
use launcher_core::locate::locate;
use launcher_core::model::{
    ArtVersion, Collection, Game, GamePatch, GameSource, NewGame, Platform, Session,
};
use launcher_core::playtime::{Matcher, SystemProcesses};
use launcher_core::query::{GameQuery, SavedView, ViewDefinition};
use launcher_core::scanner::{self, Candidate};
use launcher_core::suggest::{Suggestion, suggest};
use launcher_core::util::now;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::AppState;

pub type CmdResult<T> = Result<T, String>;

pub fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Runs blocking work (network, disk) off the main thread.
pub async fn blocking<T: Send + 'static>(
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
        let pos = positions
            .get(&desktop_icons::key(Path::new(&path)))
            .copied();
        match import_one(&state, Path::new(&path), pos) {
            Ok((game, kept)) => {
                if kept {
                    kept_on_desktop.push(game.name.clone());
                }
                imported.push(game);
            }
            Err(error) => {
                log::error!("Import fehlgeschlagen: {path}: {error}");
                failed.push(ImportFailure { path, error });
            }
        }
    }
    log::info!("Vom Desktop importiert: {} Spiele", imported.len());
    let ids: Vec<i64> = imported.iter().map(|g| g.id).collect();
    std::thread::spawn(move || enrich_games(app, ids));
    ImportReport {
        imported,
        failed,
        kept_on_desktop,
    }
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
            .filter(|g| g.source == GameSource::Connector && g.journal_id.is_none())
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
                .move_in_at(path, positions.get(&desktop_icons::key(path)).copied())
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
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherScan {
    games: Vec<LauncherCandidate>,
    /// Game folders that can't be read right now.
    unreachable: Vec<String>,
}

fn game_folders(state: &AppState) -> CmdResult<Vec<GameFolder>> {
    state.lib.lock().unwrap().game_folders().map_err(err)
}

/// All games installed in the given launchers (all when empty) and in the
/// user's own folders.
#[tauri::command]
pub async fn scan_launchers(app: AppHandle, platforms: Vec<Platform>) -> CmdResult<LauncherScan> {
    blocking(move || {
        let platforms = if platforms.is_empty() {
            CONNECTOR_PLATFORMS.to_vec()
        } else {
            platforms
        };
        let state = app.state::<AppState>();
        let scan = connectors::scan(&platforms, &game_folders(&state)?);
        let (games, choices) = {
            let lib = state.lib.lock().unwrap();
            (
                lib.games().map_err(err)?,
                lib.folder_choices().map_err(err)?,
            )
        };
        let found = scan.games.into_iter().map(|mut g| {
            let existing = connectors::match_existing(&g, &games);
            if let Some(known) = existing {
                g.adopt(known);
            } else if let Some(choice) = choices.get(&g.platform_id).filter(|_| g.is_loose()) {
                g.choose(choice);
            }
            LauncherCandidate {
                existing_id: existing.map(|x| x.id),
                game: g,
            }
        });
        Ok(LauncherScan {
            games: found.collect(),
            unreachable: scan.unreachable,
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
    let imported = state
        .lib
        .lock()
        .unwrap()
        .import_found(&games)
        .map_err(err)?;
    let new_ids = imported
        .iter()
        .filter(|(_, new)| *new)
        .map(|(g, _)| g.id)
        .collect();
    log::info!("Aus Launchern importiert: {} Spiele", imported.len());
    std::thread::spawn(move || enrich_games(app, new_ids));
    Ok(imported.into_iter().map(|(g, _)| g).collect())
}

// ---- game folders -------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderStatus {
    #[serde(flatten)]
    folder: GameFolder,
    /// False while the folder can't be read, e.g. its drive is not connected.
    reachable: bool,
    detected: Vec<Platform>,
    games: usize,
}

/// The user's game folders with what is in them.
#[tauri::command]
pub async fn list_game_folders(app: AppHandle) -> CmdResult<Vec<FolderStatus>> {
    blocking(move || {
        let folders = game_folders(&app.state::<AppState>())?;
        Ok(folders
            .into_iter()
            .map(|folder| {
                let scan = scan_folder(&folder);
                let reachable = scan.is_some();
                let scan = scan.unwrap_or_default();
                FolderStatus {
                    folder,
                    reachable,
                    detected: scan.detected,
                    games: scan.games.len(),
                }
            })
            .collect())
    })
    .await
}

#[tauri::command]
pub fn add_game_folders(state: State<AppState>, paths: Vec<String>) -> CmdResult<()> {
    let lib = state.lib.lock().unwrap();
    for path in paths {
        lib.add_game_folder(&path).map_err(err)?;
    }
    Ok(())
}

/// Games from the folder stay in the library.
#[tauri::command]
pub fn remove_game_folder(state: State<AppState>, id: i64) -> CmdResult<()> {
    let lib = state.lib.lock().unwrap();
    lib.delete_game_folder(id).map_err(err)
}

/// Remembers what the user corrected for a found game that is not imported
/// yet. `None` leaves that part as it is.
#[tauri::command]
pub fn save_folder_choice(
    state: State<AppState>,
    game: String,
    platform: Option<Platform>,
    exe: Option<String>,
) -> CmdResult<()> {
    let lib = state.lib.lock().unwrap();
    lib.save_folder_choice(&game, platform, exe.as_deref())
        .map_err(err)
}

/// Corrects a folder's service (`None` = detect it). Returns the library
/// games that changed with it.
#[tauri::command]
pub async fn set_folder_platform(
    app: AppHandle,
    id: i64,
    platform: Option<Platform>,
) -> CmdResult<Vec<Game>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let old = game_folders(&state)?
            .into_iter()
            .find(|f| f.id == id)
            .ok_or("Ordner nicht gefunden")?;
        let new = GameFolder {
            platform,
            ..old.clone()
        };
        let before = scan_folder(&old).unwrap_or_default().games;
        let after = scan_folder(&new).unwrap_or_default().games;
        let lib = state.lib.lock().unwrap();
        lib.set_folder_platform(id, platform).map_err(err)?;
        lib.follow_folder_platform(&before, &after).map_err(err)
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    /// Games newly found in the launchers that are not in the library yet.
    new_games: usize,
    /// Connector games no launcher has any more.
    uninstalled: Vec<Game>,
    /// Games that were marked uninstalled and are back.
    reinstalled: Vec<Game>,
}

/// Start-up check: which connector games are (still) installed?
#[tauri::command]
pub async fn sync_launchers(app: AppHandle) -> CmdResult<SyncReport> {
    blocking(move || {
        let state = app.state::<AppState>();
        let scan = connectors::scan(&CONNECTOR_PLATFORMS, &game_folders(&state)?);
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
        log::info!(
            "Launcher abgeglichen: {} Spiele, {} neu, {} deinstalliert, {} wieder da",
            scan.games.len(),
            report.new_games,
            report.uninstalled.len(),
            report.reinstalled.len()
        );
        Ok(report)
    })
    .await
}

/// Fetches covers, hero images and metadata for freshly imported games.
pub fn enrich_games(app: AppHandle, ids: Vec<i64>) {
    let state = app.state::<AppState>();
    for id in ids {
        let Ok(game) = state.lib.lock().unwrap().game(id) else {
            continue;
        };
        for (kind, path) in [
            (ArtKind::Cover, &game.cover_path),
            (ArtKind::Hero, &game.hero_path),
        ] {
            if path.is_none()
                && let Err(e) = state.covers().check(&state.art, &game, kind)
            {
                log_art_error(&game, &e);
            }
        }
        let mut patch = GamePatch::default();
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

fn log_art_error(game: &Game, e: &launcher_core::Error) {
    log::warn!("Cover von {} nicht geladen: {e}", game.name);
}

/// How often each game's images are looked up again.
const ART_CHECK_INTERVAL: i64 = 24 * 3600;

/// Looks for new covers and hero images in the background, for games not
/// checked within [`ART_CHECK_INTERVAL`]. One game after the other with a
/// pause, so neither the app nor the services notice.
#[tauri::command]
pub fn check_art(app: AppHandle) {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let due = state
            .lib
            .lock()
            .unwrap()
            .art_check_due(now() - ART_CHECK_INTERVAL)
            .unwrap_or_default();
        // Offline: leave the games due for the next call.
        if !due.is_empty() && state.art.online() {
            for id in due {
                check_game_art(&app, id, &[ArtKind::Cover, ArtKind::Hero]);
                let _ = state.lib.lock().unwrap().set_art_checked(id, now());
                std::thread::sleep(Duration::from_secs(1));
            }
        }
        RUNNING.store(false, Ordering::SeqCst);
    });
}

fn check_game_art(app: &AppHandle, id: i64, kinds: &[ArtKind]) {
    let state = app.state::<AppState>();
    for &kind in kinds {
        let Ok(game) = state.lib.lock().unwrap().game(id) else {
            return;
        };
        match state.covers().check(&state.art, &game, kind) {
            Ok(updated) => {
                if (&updated.cover_path, &updated.hero_path) != (&game.cover_path, &game.hero_path)
                {
                    let _ = app.emit("game-updated", updated);
                }
            }
            Err(e) => log_art_error(&game, &e),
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

/// Games to play next; the same `seed` gives the same ones.
#[tauri::command]
pub fn suggestions(state: State<AppState>, seed: u32) -> CmdResult<Vec<Suggestion>> {
    let games = state.lib.lock().unwrap().games().map_err(err)?;
    Ok(suggest(&games, seed.into(), 5, now()))
}

/// Changes many games at once: all of them or, if something fails, none.
#[tauri::command]
pub fn bulk_edit(state: State<AppState>, steps: Vec<BulkStep>) -> CmdResult<BulkResult> {
    state.lib.lock().unwrap().bulk_edit(&steps).map_err(err)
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
        if let Err(e) = start(self.game) {
            log::error!("Start fehlgeschlagen: {}: {e}", self.game.name);
            return Err(e);
        }
        log::info!("Spiel gestartet: {}", self.game.name);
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
    match cmd.spawn() {
        // ERROR_ELEVATION_REQUIRED: only the shell can ask for admin rights.
        Err(e) if e.raw_os_error() == Some(740) => {
            bookmarks::open_program(Path::new(target), game.launch_args.as_deref()).map_err(err)
        }
        other => other.map(|_| ()).map_err(err),
    }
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
    let (restored, placement) = restore_game(&state, id)?;
    place_icons(placement.into_iter().collect());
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
        let (_, placement) = restore_game(&state, id)?;
        place_icons(placement.into_iter().collect());
    }
    let lib = state.lib.lock().unwrap();
    let files = lib.delete_game(id).map_err(err)?;
    state.covers().remove_files(&files);
    Ok(())
}

/// Puts a game's shortcut back and removes the game (launcher games stay). Returns the restored
/// path and, if known, where its icon sat on the desktop.
fn restore_game(state: &AppState, id: i64) -> CmdResult<(PathBuf, Option<Placement>)> {
    let lib = state.lib.lock().unwrap();
    let game = lib.game(id).map_err(err)?;
    let journal_id = game
        .journal_id
        .clone()
        .ok_or("Für dieses Spiel gibt es keinen Import-Eintrag")?;
    let entry = state.importer.entry(&journal_id).map_err(err)?;
    let restored = state.importer.restore(&journal_id).map_err(err)?;
    log::info!("Zurück auf den Desktop gelegt: {}", game.name);
    if game.source == GameSource::Connector {
        // The game comes from a launcher and stays; only its shortcut goes back.
        lib.set_desktop_shortcut(id, None, None).map_err(err)?;
    } else {
        let files = lib.delete_game(id).map_err(err)?;
        state.covers().remove_files(&files);
    }
    let placement = entry.desktop_position.map(|position| Placement {
        path: restored.clone(),
        position,
        moved_at: entry.moved_at,
    });
    Ok((restored, placement))
}

/// A restored shortcut whose icon should go back to its old spot.
struct Placement {
    path: PathBuf,
    position: IconPosition,
    moved_at: i64,
}

/// Moves restored icons back to their old spots, in the background: Explorer
/// needs a moment to show new files before they can be positioned. If several
/// had the same spot, the last one imported gets it, as it sat there last.
fn place_icons(mut items: Vec<Placement>) {
    if !items.is_empty() {
        items.sort_by_key(|p| std::cmp::Reverse(p.moved_at));
        let items = items.into_iter().map(|p| (p.path, p.position)).collect();
        std::thread::spawn(move || {
            desktop_icons::place_when_visible(items, Duration::from_secs(5))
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

/// The image a game has and the ones it had before.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtHistory {
    current: Option<ArtVersion>,
    /// Last replaced first.
    previous: Vec<ArtVersion>,
}

#[tauri::command]
pub fn art_history(state: State<AppState>, id: i64, kind: ArtKind) -> CmdResult<ArtHistory> {
    let versions = state.lib.lock().unwrap().art_versions(id, kind);
    let (current, previous): (Vec<_>, Vec<_>) = versions
        .map_err(err)?
        .into_iter()
        .partition(|v| v.replaced_at.is_none());
    Ok(ArtHistory {
        current: current.into_iter().next(),
        previous: previous
            .into_iter()
            .filter(|v| Path::new(&v.path).is_file())
            .collect(),
    })
}

/// Goes back to an earlier image. It stays until the user changes it.
#[tauri::command]
pub fn restore_art(
    app: AppHandle,
    state: State<AppState>,
    id: i64,
    art_id: i64,
) -> CmdResult<Game> {
    let updated = state.covers().restore(id, art_id).map_err(err)?;
    let _ = app.emit("game-updated", updated.clone());
    Ok(updated)
}

/// Whether the current image follows the store or stays as it is. When
/// turned on, a new one is looked up right away in the background.
#[tauri::command]
pub fn set_art_auto(
    app: AppHandle,
    state: State<AppState>,
    id: i64,
    kind: ArtKind,
    auto: bool,
) -> CmdResult<()> {
    let lib = state.lib.lock().unwrap();
    lib.set_art_chosen(id, kind, !auto).map_err(err)?;
    if auto {
        std::thread::spawn(move || check_game_art(&app, id, &[kind]));
    }
    Ok(())
}

#[tauri::command]
pub async fn set_art_from_url(
    app: AppHandle,
    id: i64,
    kind: ArtKind,
    url: String,
    source: String,
) -> CmdResult<Game> {
    blocking(move || {
        let state = app.state::<AppState>();
        let updated = state
            .covers()
            .choose_url(&state.art, id, kind, &url, &source)
            .map_err(err)?;
        let _ = app.emit("game-updated", updated.clone());
        Ok(updated)
    })
    .await
}

fn check_image_name(name: &str) -> CmdResult<()> {
    let name = name.to_ascii_lowercase();
    if [".png", ".jpg", ".jpeg", ".webp", ".gif"]
        .iter()
        .any(|e| name.ends_with(e))
    {
        Ok(())
    } else {
        Err("Bitte eine Bilddatei wählen (PNG, JPG, WEBP)".into())
    }
}

#[tauri::command]
pub async fn set_art_from_file(
    app: AppHandle,
    id: i64,
    kind: ArtKind,
    path: String,
) -> CmdResult<Game> {
    blocking(move || {
        check_image_name(&path)?;
        let state = app.state::<AppState>();
        let bytes = std::fs::read(&path).map_err(err)?;
        let updated = state
            .covers()
            .choose_own(id, kind, &path, bytes)
            .map_err(err)?;
        let _ = app.emit("game-updated", updated.clone());
        Ok(updated)
    })
    .await
}

/// Uses an image dropped into the window. With the window's own file drop
/// turned off (it would block dragging games inside the app on Windows),
/// the page only gets the file's bytes, not its path.
#[tauri::command]
pub async fn set_art_from_bytes(
    app: AppHandle,
    id: i64,
    kind: ArtKind,
    name: String,
    bytes: Vec<u8>,
) -> CmdResult<Game> {
    const MAX_BYTES: usize = 25 * 1024 * 1024;
    blocking(move || {
        check_image_name(&name)?;
        if bytes.is_empty() || bytes.len() > MAX_BYTES {
            return Err("Das Bild ist leer oder größer als 25 MB".into());
        }
        let state = app.state::<AppState>();
        let updated = state
            .covers()
            .choose_own(id, kind, &name, bytes)
            .map_err(err)?;
        let _ = app.emit("game-updated", updated.clone());
        Ok(updated)
    })
    .await
}

/// Replaces cover and hero with the best art found now (official store art
/// first), also images the user picked. Images nothing was found for stay
/// as they are.
#[tauri::command]
pub async fn reload_art(app: AppHandle, id: i64) -> CmdResult<Game> {
    blocking(move || {
        let state = app.state::<AppState>();
        let mut game = state.lib.lock().unwrap().game(id).map_err(err)?;
        for kind in [ArtKind::Cover, ArtKind::Hero] {
            // One image that can't be loaded must not stop the other.
            match state.covers().reload(&state.art, &game, kind) {
                Ok(updated) => game = updated,
                Err(e) => log_art_error(&game, &e),
            }
        }
        let _ = app.emit("game-updated", game.clone());
        Ok(game)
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
    crate::logs::hide_keys(&keys);
    state.art.set_keys(keys);
    Ok(())
}

#[tauri::command]
pub fn open_data_folder(state: State<AppState>) -> CmdResult<()> {
    open::that_detached(&state.data_dir).map_err(err)
}
