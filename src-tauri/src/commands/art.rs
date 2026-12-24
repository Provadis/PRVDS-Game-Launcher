//! Covers, hero images and infos.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use launcher_core::artwork::{ArtKind, ArtOption, read_image};
use launcher_core::covers::ArtHistory;
use launcher_core::error::IoContext;
use launcher_core::model::Game;
use launcher_core::msg;
use launcher_core::util::now;
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Emitter, Manager, State};

use super::{CmdResult, blocking, err, unexpected};
use crate::state::AppState;

/// Loads images and infos of new games in the background.
pub fn complete_later(app: &AppHandle, games: &[Game]) {
    let app = app.clone();
    let ids = games.iter().map(|g| g.id).collect();
    std::thread::spawn(move || complete_games(&app, ids));
}

/// Fetches the images and infos the games lack.
pub fn complete_games(app: &AppHandle, ids: Vec<i64>) {
    let state = app.state::<AppState>();
    for id in ids {
        if let Ok(updated) = state.covers().complete(&state.art, id) {
            let _ = app.emit("game-updated", updated);
        }
    }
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
    if let Some(updated) = state.covers().check_game(&state.art, id, kinds) {
        let _ = app.emit("game-updated", updated);
    }
}

#[tauri::command]
pub async fn art_options(app: AppHandle, id: i64, kind: ArtKind) -> CmdResult<Vec<ArtOption>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let game = state.lib.lock().unwrap().game(id).map_err(err)?;
        Ok(state.art.options(&game, kind))
    })
    .await
}

#[tauri::command]
pub fn art_history(state: State<AppState>, id: i64, kind: ArtKind) -> CmdResult<ArtHistory> {
    state.covers().history(id, kind).map_err(err)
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

fn use_own_image(app: &AppHandle, id: i64, kind: ArtKind, bytes: Vec<u8>) -> CmdResult<Game> {
    let state = app.state::<AppState>();
    let updated = state.covers().choose_own(id, kind, bytes).map_err(err)?;
    let _ = app.emit("game-updated", updated.clone());
    Ok(updated)
}

#[tauri::command]
pub async fn set_art_from_file(
    app: AppHandle,
    id: i64,
    kind: ArtKind,
    path: String,
) -> CmdResult<Game> {
    blocking(move || {
        let file = std::fs::File::open(&path).ctx(&path).map_err(err)?;
        let size = file.metadata().ctx(&path).map_err(err)?.len();
        let bytes = read_image(file, Some(size)).map_err(err)?;
        use_own_image(&app, id, kind, bytes)
    })
    .await
}

/// Uses an image dropped into the window as cover. With the window's own file
/// drop turned off (it would block dragging games inside the app on Windows),
/// the page only gets the file's bytes, not its path. They are the body of
/// the request, as a list of numbers in JSON would take long.
#[tauri::command]
pub async fn set_cover_from_bytes(app: AppHandle, request: Request<'_>) -> CmdResult<Game> {
    let id = request.headers().get("id").and_then(|v| v.to_str().ok());
    let id = id
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| msg!("Dieses Spiel gibt es nicht mehr"))?;
    let bytes = match request.body() {
        InvokeBody::Raw(bytes) => bytes.clone(),
        // How Tauri sends bytes when its own protocol is not available.
        InvokeBody::Json(list) => serde_json::from_value(list.clone()).map_err(unexpected)?,
    };
    blocking(move || {
        let bytes = read_image(bytes.as_slice(), None).map_err(err)?;
        use_own_image(&app, id, ArtKind::Cover, bytes)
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
        let game = state.covers().reload_all(&state.art, id).map_err(err)?;
        let _ = app.emit("game-updated", game.clone());
        Ok(game)
    })
    .await
}

/// Reloads metadata and fills in missing images.
#[tauri::command]
pub async fn refresh_metadata(app: AppHandle, id: i64) -> CmdResult<Game> {
    blocking(move || {
        complete_games(&app, vec![id]);
        app.state::<AppState>()
            .lib
            .lock()
            .unwrap()
            .game(id)
            .map_err(err)
    })
    .await
}
