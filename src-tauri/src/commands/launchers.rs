//! Games installed in the launchers and in the user's own folders.

use launcher_core::connectors::{self, Pick};
use launcher_core::launchers::{self, FolderStatus, LauncherScan, SyncReport};
use launcher_core::model::{Game, Platform};
use tauri::{AppHandle, Manager, State};

use super::art::complete_later;
use super::{CmdResult, blocking, err};
use crate::state::AppState;

#[tauri::command]
pub async fn scan_launchers(app: AppHandle, platforms: Vec<Platform>) -> CmdResult<LauncherScan> {
    blocking(move || {
        let state = app.state::<AppState>();
        let scan = launchers::scan(&state.lib, &platforms).map_err(err)?;
        *state.found.lock().unwrap() = scan.games.iter().map(|c| c.game.clone()).collect();
        Ok(scan)
    })
    .await
}

/// Adds games of the last [`scan_launchers`] to the library. Games that are
/// already there (e.g. from a desktop shortcut) only get the missing store
/// data filled in.
#[tauri::command]
pub async fn import_launcher_games(app: AppHandle, picks: Vec<Pick>) -> CmdResult<Vec<Game>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let games = connectors::picked(&state.found.lock().unwrap(), &picks).map_err(err)?;
        let imported = state
            .lib
            .lock()
            .unwrap()
            .import_found(&games)
            .map_err(err)?;
        log::info!("Aus Launchern importiert: {} Spiele", imported.len());
        let new: Vec<_> = imported
            .iter()
            .filter(|(_, new)| *new)
            .map(|(g, _)| g.clone())
            .collect();
        complete_later(&app, &new);
        Ok(imported.into_iter().map(|(g, _)| g).collect())
    })
    .await
}

/// Start-up check: which connector games are (still) installed?
#[tauri::command]
pub async fn sync_launchers(app: AppHandle) -> CmdResult<SyncReport> {
    blocking(move || launchers::sync(&app.state::<AppState>().lib).map_err(err)).await
}

#[tauri::command]
pub async fn list_game_folders(app: AppHandle) -> CmdResult<Vec<FolderStatus>> {
    blocking(move || launchers::folder_status(&app.state::<AppState>().lib).map_err(err)).await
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
        launchers::set_folder_platform(&state.lib, id, platform).map_err(err)
    })
    .await
}
