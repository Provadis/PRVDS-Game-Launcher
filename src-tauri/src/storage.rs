//! Determines the sizes of games in the background, one after the other.

use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use launcher_core::model::{Game, Platform};
use launcher_core::msg;
use launcher_core::storage::{self, Drive};
use launcher_core::util::now;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::{CmdResult, blocking, err, open_path};
use crate::state::AppState;

/// Wakes the background thread.
pub struct Wake(Mutex<Sender<()>>);

impl Wake {
    pub fn now(&self) {
        let _ = self.0.lock().unwrap().send(());
    }
}

pub fn spawn(app: AppHandle) {
    let (tx, rx) = channel();
    app.manage(Wake(Mutex::new(tx)));
    std::thread::spawn(move || {
        storage::work_in_background();
        // Not while the app is still starting.
        wait(&rx, Duration::from_secs(60));
        loop {
            measure(&app);
            wait(&rx, Duration::from_secs(3600));
        }
    });
}

fn wait(rx: &Receiver<()>, time: Duration) {
    let _ = rx.recv_timeout(time);
    while rx.try_recv().is_ok() {}
}

fn measure(app: &AppHandle) {
    let state = app.state::<AppState>();
    let pause = || {
        // Leave the disk to a running game.
        while state.tracker.lock().unwrap().is_watching() {
            std::thread::sleep(Duration::from_secs(10));
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let mut done = 0;
    loop {
        pause();
        // Asked again each time: games may have come, moved or gone.
        let due = state.lib.lock().unwrap().sizes_due(now());
        let Some(next) = due.ok().and_then(|d| d.into_iter().next()) else {
            break;
        };
        let bytes = storage::game_size(&next.install_dir, &mut || pause());
        let lib = state.lib.lock().unwrap();
        if let Err(e) = lib.save_size(&next, bytes, now()) {
            log::error!("Größe konnte nicht gespeichert werden: {e}");
            return;
        }
        let left = lib.sizes_due(now()).map_or(0, |d| d.len());
        if let Ok(game) = lib.game(next.game_id) {
            let _ = app.emit("game-updated", game);
        }
        drop(lib);
        let _ = app.emit("sizes-pending", left);
        done += 1;
    }
    if done > 0 {
        log::info!("Größe von {done} Spielen ermittelt");
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageReport {
    drives: Vec<Drive>,
    /// Games whose size is still to be determined.
    pending: usize,
}

#[tauri::command]
pub async fn storage_report(app: AppHandle) -> CmdResult<StorageReport> {
    blocking(move || {
        let state = app.state::<AppState>();
        let (games, pending) = {
            let lib = state.lib.lock().unwrap();
            let pending = lib.sizes_due(now()).map_err(err)?.len();
            (lib.games().map_err(err)?, pending)
        };
        if pending > 0 {
            app.state::<Wake>().now();
        }
        let drives = storage::drives(&games);
        Ok(StorageReport { drives, pending })
    })
    .await
}

/// Determines all sizes again.
#[tauri::command]
pub fn recheck_sizes(state: State<AppState>, wake: State<Wake>) -> CmdResult<usize> {
    let lib = state.lib.lock().unwrap();
    lib.recheck_sizes().map_err(err)?;
    let left = lib.sizes_due(now()).map_err(err)?.len();
    wake.now();
    Ok(left)
}

#[tauri::command]
pub fn open_install_dir(state: State<AppState>, id: i64) -> CmdResult<()> {
    let game = state.lib.lock().unwrap().game(id).map_err(err)?;
    let dir = game
        .install_dir
        .filter(|d| std::path::Path::new(d).is_dir())
        .ok_or_else(|| msg!("Der Ordner wurde nicht gefunden"))?;
    open_path(dir)
}

/// Opens the launcher a game can be uninstalled with. Games without one are
/// found in the list of apps in Windows.
#[tauri::command]
pub async fn open_store(app: AppHandle, id: i64) -> CmdResult<()> {
    blocking(move || {
        let state = app.state::<AppState>();
        let game = state.lib.lock().unwrap().game(id).map_err(err)?;
        if let Some(target) = store_target(&game) {
            match open::that_detached(&target) {
                Ok(()) => return Ok(()),
                Err(e) => log::warn!("{target} ließ sich nicht öffnen: {e}"),
            }
        }
        open_path("ms-settings:appsfeatures")
    })
    .await
}

fn store_target(game: &Game) -> Option<String> {
    Some(match game.store() {
        Platform::Steam => match &game.platform_id {
            Some(id) => format!("steam://nav/games/details/{id}"),
            None => "steam://open/games".into(),
        },
        Platform::Epic => "com.epicgames.launcher://apps".into(),
        Platform::Ubisoft => "uplay://".into(),
        Platform::Ea => "origin2://library/open".into(),
        Platform::Battlenet => "battlenet://".into(),
        // The target of Riot games is the Riot Client itself.
        Platform::Riot => game
            .launch_target
            .clone()
            .filter(|t| t.to_lowercase().ends_with("riotclientservices.exe"))?,
        Platform::Other => return None,
    })
}
