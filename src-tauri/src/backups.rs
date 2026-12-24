//! Backups: the daily one, and the commands behind the settings and the
//! screen shown when the library can't be opened.

use std::collections::HashMap;
use std::time::Duration;

use launcher_core::backup::{BackupInfo, Reason, set_aside};
use launcher_core::error::Message;
use launcher_core::library::Library;
use launcher_core::msg;
use launcher_core::playtime::Tracker;
use launcher_core::shortcuts::{ShortcutDifferences, shortcut_differences};
use launcher_core::util::now;
use tauri::{AppHandle, Manager, State};

use crate::commands::art::complete_games;
use crate::commands::{CmdResult, blocking, err};
use crate::state::{AppState, JournalNotice};

/// Makes the daily backup shortly after the start, and looks again every hour
/// for when the app stays open for days.
pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(30));
        loop {
            let state = app.state::<AppState>();
            if state.problem.lock().unwrap().is_none() {
                // A failed one is tried again in an hour.
                let made = state.backups.daily(&state.library_path(), now());
                if let Err(e) = made {
                    log::error!("Tägliche Sicherung fehlgeschlagen: {e}");
                }
            }
            std::thread::sleep(Duration::from_secs(3600));
        }
    });
}

#[tauri::command]
pub fn list_backups(state: State<AppState>) -> Vec<BackupInfo> {
    state.backups.list()
}

#[tauri::command]
pub async fn create_backup(app: AppHandle) -> CmdResult<BackupInfo> {
    blocking(move || {
        let state = app.state::<AppState>();
        if state.problem.lock().unwrap().is_some() {
            return Err(msg!("Die Bibliothek ist nicht geöffnet"));
        }
        state
            .backups
            .create_beside(&state.library_path(), Reason::Manual, now())
            .map_err(err)
    })
    .await
}

/// Restores a backup, also in place of a library that can't be opened.
/// Reports where the shortcuts folder no longer matches.
#[tauri::command]
pub async fn restore_backup(app: AppHandle, name: String) -> CmdResult<ShortcutDifferences> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _pair = state.importer.pair_with_library();
        // Both held throughout, so no session starts or ends in between.
        // Always the library first, like everywhere else.
        let mut lib = state.lib.lock().unwrap();
        let mut tracker = state.tracker.lock().unwrap();
        if tracker.is_watching() {
            return Err(msg!("Bitte erst das laufende Spiel beenden"));
        }
        let mut problem = state.problem.lock().unwrap();
        if problem.is_some() {
            *lib = state
                .backups
                .restore_over_broken(&state.library_path(), &name, now())
                .map_err(err)?;
            *problem = None;
        } else {
            state.backups.restore(&mut lib, &name, now()).map_err(err)?;
        }
        log::info!("Sicherung wiederhergestellt: {name}");
        // Game ids may stand for other games now.
        *tracker = Tracker::new();
        tracker.resume(lib.open_sessions().map_err(err)?);
        state.rebuild_journal(&lib);
        let without_art = lib.forget_missing_art().unwrap_or_default();
        let differences = shortcut_differences(
            &lib.games().map_err(err)?,
            &state.importer.entries().map_err(err)?,
        );
        let app = app.clone();
        std::thread::spawn(move || complete_games(&app, without_art));
        Ok(differences)
    })
    .await
}

/// Why the library could not be opened, if so.
#[tauri::command]
pub fn startup_problem(state: State<AppState>) -> Option<Message> {
    state.problem.lock().unwrap().clone()
}

/// Whether the import journal was damaged at the start. Answers only once.
#[tauri::command]
pub fn journal_notice(state: State<AppState>) -> Option<JournalNotice> {
    state.journal_notice.lock().unwrap().take()
}

/// Tries to open the library again, or with `fresh` starts an empty one. The
/// unreadable file is kept under another name.
#[tauri::command]
pub async fn reopen_library(app: AppHandle, fresh: bool) -> CmdResult<()> {
    blocking(move || {
        let state = app.state::<AppState>();
        let mut lib = state.lib.lock().unwrap();
        let mut problem = state.problem.lock().unwrap();
        if problem.is_none() {
            return Ok(());
        }
        let path = state.library_path();
        if fresh {
            set_aside(&path, now()).map_err(err)?;
        }
        *lib = Library::open_backed_up(&path, Some(&state.backups)).map_err(err)?;
        *problem = None;
        state.rebuild_journal(&lib);
        let open = lib.open_sessions().map_err(err)?;
        state.tracker.lock().unwrap().resume(open);
        Ok(())
    })
    .await
}

#[tauri::command]
pub fn get_prefs(state: State<AppState>) -> CmdResult<HashMap<String, String>> {
    state.lib.lock().unwrap().settings().map_err(err)
}

/// `None` goes back to the default.
#[tauri::command]
pub fn set_pref(state: State<AppState>, key: String, value: Option<String>) -> CmdResult<()> {
    state
        .lib
        .lock()
        .unwrap()
        .set_setting(&key, value.as_deref())
        .map_err(err)
}
