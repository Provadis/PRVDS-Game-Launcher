//! Starting games and what opens with them.

use std::time::Duration;

use launcher_core::bookmarks::{
    self, Bookmark, BookmarkInput, BookmarkKind, LAUNCH_DELAY, LaunchSteps, run_launch,
};
use launcher_core::error::Message;
use launcher_core::launch;
use launcher_core::model::Game;
use launcher_core::msg;
use launcher_core::playtime::{Matcher, SystemProcesses};
use launcher_core::util::now;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use super::{CmdResult, blocking, err};
use crate::state::AppState;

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
    error: Message,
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

    fn failed(&mut self, bookmark: &Bookmark, error: Message) {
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
        if let Err(e) = launch::start(self.game) {
            log::error!("Start fehlgeschlagen: {}: {e}", self.game.name);
            return Err(err(e));
        }
        log::info!("Spiel gestartet: {}", self.game.name);
        let at = now();
        let lib = self.state.lib.lock().unwrap();
        lib.record_launch(self.game.id, at).map_err(err)?;
        self.state
            .tracker
            .lock()
            .unwrap()
            .launched(self.game.id, Matcher::of(self.game), at);
        Ok(())
    }
}

/// Whether the game runs already, also when it was started elsewhere.
fn is_active(state: &AppState, game: &Game) -> bool {
    let procs = SystemProcesses::new().snapshot();
    let tracker = state.tracker.lock().unwrap();
    tracker.is_active(game.id, &Matcher::of(game), &procs)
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
            .ok_or_else(|| msg!("Es wird gerade schon ein Spiel gestartet"))?;
        let game = state.lib.lock().unwrap().game(id).map_err(err)?;
        launch::check_startable(&game).map_err(err)?;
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
            .ok_or_else(|| msg!("Bookmark nicht gefunden"))?;
        if mark.kind == BookmarkKind::Program {
            // Also keeps a game from starting while the program opens.
            let _pass = state
                .launches
                .enter()
                .ok_or_else(|| msg!("Es wird gerade schon ein Spiel gestartet"))?;
            if is_active(&state, &game) {
                return Err(msg!(
                    "Das Spiel läuft. Programme lassen sich erst danach öffnen."
                ));
            }
            return bookmarks::open(mark).map_err(err);
        }
        bookmarks::open(mark).map_err(err)
    })
    .await
}
