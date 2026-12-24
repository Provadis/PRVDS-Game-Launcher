//! Saved views, boards and their backgrounds.

use std::path::Path;

use launcher_core::backgrounds;
use launcher_core::boards::Board;
use launcher_core::query::{SavedView, ViewDefinition};
use launcher_core::util::now;
use tauri::{AppHandle, Manager, State};

use super::{CmdResult, blocking, err};
use crate::state::AppState;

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

#[tauri::command]
pub fn list_boards(state: State<AppState>) -> CmdResult<Vec<Board>> {
    state.lib.lock().unwrap().boards().map_err(err)
}

#[tauri::command]
pub fn create_board(state: State<AppState>, name: String) -> CmdResult<Board> {
    state.lib.lock().unwrap().create_board(&name).map_err(err)
}

#[tauri::command]
pub fn save_board(app: AppHandle, state: State<AppState>, board: Board) -> CmdResult<Board> {
    let saved = state.lib.lock().unwrap().save_board(&board).map_err(err)?;
    prune_backgrounds(app);
    Ok(saved)
}

#[tauri::command]
pub fn delete_board(app: AppHandle, state: State<AppState>, id: i64) -> CmdResult<()> {
    state.lib.lock().unwrap().delete_board(id).map_err(err)?;
    prune_backgrounds(app);
    Ok(())
}

/// Copies a picture or video into the app's backgrounds folder and returns
/// the copy's path. It is only kept once a board using it is saved.
#[tauri::command]
pub async fn import_background(app: AppHandle, path: String) -> CmdResult<String> {
    blocking(move || {
        let dir = app.state::<AppState>().backgrounds_dir();
        let copy = backgrounds::import(&dir, Path::new(&path)).map_err(err)?;
        Ok(copy.to_string_lossy().into_owned())
    })
    .await
}

/// Deletes background files nobody needs any more, in the background.
fn prune_backgrounds(app: AppHandle) {
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let unused = backgrounds::unused(&state.backgrounds_dir(), &state.lib.lock().unwrap());
        let pruned = unused.and_then(|files| {
            backgrounds::prune(files, &state.backups, &state.library_path(), now())
        });
        if let Err(e) = pruned {
            log::warn!("Hintergründe nicht aufgeräumt: {e}");
        }
    });
}
