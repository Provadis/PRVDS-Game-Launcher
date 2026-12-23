use std::time::Duration;

use launcher_core::playtime::{Matcher, SystemProcesses, TrackerEvent};
use launcher_core::util::now;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;

/// While a game runs.
const INTERVAL: Duration = Duration::from_secs(5);
/// Looking out for games started outside the app.
const IDLE_INTERVAL: Duration = Duration::from_secs(10);

/// Polls running processes: for games launched here, and for library games
/// started elsewhere (a launcher, a shortcut, or before the app).
pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        let mut procs = SystemProcesses::new();
        loop {
            let state = app.state::<AppState>();
            let watching = state.tracker.lock().unwrap().is_watching();
            std::thread::sleep(if watching { INTERVAL } else { IDLE_INTERVAL });

            let hints = state
                .lib
                .lock()
                .unwrap()
                .process_hints()
                .unwrap_or_default();
            let helpers = state
                .lib
                .lock()
                .unwrap()
                .bookmark_programs()
                .unwrap_or_default();
            state.tracker.lock().unwrap().set_helpers(helpers);
            state
                .tracker
                .lock()
                .unwrap()
                .set_library(hints.into_iter().map(|h| {
                    (
                        h.id,
                        Matcher {
                            install_dir: h.install_dir,
                            exe_name: h.process_exe,
                        },
                    )
                }));
            let snapshot = procs.snapshot();
            let events = state.tracker.lock().unwrap().tick(&snapshot, now());
            for ev in events {
                record(&app, ev);
            }
        }
    });
}

fn record(app: &AppHandle, ev: TrackerEvent) {
    let state = app.state::<AppState>();
    let lib = state.lib.lock().unwrap();
    let changed = lib.track(&ev).unwrap_or_else(|e| {
        log::error!("Spielzeit konnte nicht gespeichert werden: {e}");
        false
    });
    let game_id = match ev {
        TrackerEvent::Started { game_id, .. }
        | TrackerEvent::Progress { game_id, .. }
        | TrackerEvent::Ended { game_id, .. }
        | TrackerEvent::NotDetected { game_id } => game_id,
    };
    let game = lib.game(game_id);
    let name = game.as_ref().map_or("?", |g| g.name.as_str());
    match ev {
        TrackerEvent::Started { resumed: true, .. } => {
            log::info!("Sitzung wird fortgesetzt: {name}");
        }
        TrackerEvent::Started { detected, .. } => log::info!(
            "Spiel läuft: {name}{}",
            if detected {
                " (außerhalb gestartet)"
            } else {
                ""
            }
        ),
        TrackerEvent::Progress { .. } => {}
        TrackerEvent::Ended { duration_secs, .. } => {
            log::info!("Sitzung beendet: {name}, {} Min.", duration_secs / 60);
        }
        TrackerEvent::NotDetected { .. } => log::warn!("Kein Spielprozess gefunden: {name}"),
    }
    if changed && let Ok(game) = game {
        let _ = app.emit("game-updated", game);
    }
    drop(lib);
    let _ = app.emit("tracker", ev);
}

/// Saves where running sessions stand, before the app ends. They stay open,
/// so the next start can continue them.
pub fn save(app: &AppHandle) {
    let state = app.state::<AppState>();
    let sessions = state.tracker.lock().unwrap().progress();
    let lib = state.lib.lock().unwrap();
    for s in &sessions {
        let _ = lib.track(s);
    }
}
