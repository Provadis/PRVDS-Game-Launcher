//! Shortcuts: from the desktop into the library and back.

use launcher_core::model::Game;
use launcher_core::scanner::Candidate;
use launcher_core::shortcuts::{Failure, ImportReport, Orphan, PutBack, place_icons};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::art::complete_later;
use super::{CmdResult, blocking, err};
use crate::state::AppState;

#[tauri::command]
pub async fn scan_desktop(app: AppHandle) -> CmdResult<Vec<Candidate>> {
    blocking(move || Ok(app.state::<AppState>().shortcuts().on_desktop())).await
}

#[derive(Clone, Serialize)]
struct Progress {
    done: usize,
    total: usize,
}

/// How far the import or the way back to the desktop is.
fn show_progress(app: &AppHandle, done: usize, total: usize) {
    let _ = app.emit("shortcut-progress", Progress { done, total });
}

#[tauri::command]
pub async fn import_shortcuts(app: AppHandle, paths: Vec<String>) -> CmdResult<ImportReport> {
    blocking(move || {
        let progress = |done, total| show_progress(&app, done, total);
        let state = app.state::<AppState>();
        let report = state.shortcuts().import_all(paths, progress);
        complete_later(&app, &report.imported);
        Ok(report)
    })
    .await
}

/// Shortcuts in the library folder that belong to no game.
#[tauri::command]
pub async fn orphaned_shortcuts(app: AppHandle) -> CmdResult<Vec<Orphan>> {
    blocking(move || {
        let state = app.state::<AppState>();
        Ok(state.shortcuts().differences().map_err(err)?.unused)
    })
    .await
}

/// Takes them back into the library.
#[tauri::command]
pub async fn adopt_shortcuts(app: AppHandle, ids: Vec<String>) -> CmdResult<ImportReport> {
    blocking(move || {
        let state = app.state::<AppState>();
        let mut report = ImportReport::default();
        for id in ids {
            match state.shortcuts().adopt(&id) {
                Ok(game) => report.imported.push(game),
                Err(e) => report.failed.push(Failure {
                    path: id,
                    error: err(e),
                }),
            }
        }
        complete_later(&app, &report.imported);
        Ok(report)
    })
    .await
}

/// Puts them back on the desktop.
#[tauri::command]
pub async fn return_shortcuts(app: AppHandle, ids: Vec<String>) -> CmdResult<RestoreReport> {
    blocking(move || {
        let state = app.state::<AppState>();
        let mut back = Vec::new();
        let mut failed = Vec::new();
        for id in ids {
            match state.shortcuts().put_back_orphan(&id) {
                Ok(b) => back.push(b),
                Err(e) => failed.push(Failure {
                    path: id,
                    error: err(e),
                }),
            }
        }
        Ok(RestoreReport::new(back, failed))
    })
    .await
}

/// Moves desktop shortcuts of launcher games off the desktop, the same safe
/// way as a desktop import. Returns the games that got a shortcut tidied away.
#[tauri::command]
pub async fn tidy_desktop(app: AppHandle) -> CmdResult<Vec<Game>> {
    blocking(move || app.state::<AppState>().shortcuts().tidy().map_err(err)).await
}

/// Puts the shortcut back on the desktop and removes the game from the library.
#[tauri::command]
pub async fn undo_import(app: AppHandle, id: i64) -> CmdResult<String> {
    blocking(move || {
        let back = app.state::<AppState>().shortcuts().put_back(id);
        let back = back.map_err(err)?;
        let path = back.path.to_string_lossy().into_owned();
        place_icons([back]);
        Ok(path)
    })
    .await
}

/// Whether the game's shortcut can go back to the desktop. False if it is
/// lost; the game can then only be removed without it.
#[tauri::command]
pub async fn can_put_back(app: AppHandle, id: i64) -> CmdResult<bool> {
    blocking(move || {
        let state = app.state::<AppState>();
        let game = state.lib.lock().unwrap().game(id).map_err(err)?;
        state.shortcuts().can_put_back(&game).map_err(err)
    })
    .await
}

/// Removes a game that has no shortcut to put back (launcher games), or with
/// `without_shortcut` one whose shortcut is lost. Play history goes with it;
/// the game itself stays installed.
#[tauri::command]
pub async fn remove_game(app: AppHandle, id: i64, without_shortcut: bool) -> CmdResult<()> {
    blocking(move || {
        let state = app.state::<AppState>();
        let back = state.shortcuts().remove(id, without_shortcut);
        place_icons(back.map_err(err)?);
        Ok(())
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreReport {
    restored: usize,
    failed: Vec<Failure>,
}

impl RestoreReport {
    fn new(back: Vec<PutBack>, failed: Vec<Failure>) -> Self {
        let restored = back.len();
        place_icons(back);
        Self { restored, failed }
    }
}

#[tauri::command]
pub async fn restore_all(app: AppHandle) -> CmdResult<RestoreReport> {
    blocking(move || {
        let state = app.state::<AppState>();
        let progress = |done, total| show_progress(&app, done, total);
        let (back, failed) = state.shortcuts().put_back_all(progress).map_err(err)?;
        Ok(RestoreReport::new(back, failed))
    })
    .await
}
