//! Games in the library, with their tags and collections.

use launcher_core::bulk::{BulkResult, BulkStep};
use launcher_core::model::{Collection, Game, GamePatch, Session};
use launcher_core::query::GameQuery;
use launcher_core::suggest::{Suggestion, suggest};
use launcher_core::util::now;
use tauri::State;

use super::{CmdResult, err};
use crate::state::AppState;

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

#[tauri::command]
pub fn sessions(state: State<AppState>, id: i64) -> CmdResult<Vec<Session>> {
    state.lib.lock().unwrap().sessions(id).map_err(err)
}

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
