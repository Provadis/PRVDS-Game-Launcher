//! Sets up the log file and lets the interface write to it.

use std::sync::OnceLock;
use std::time::Duration;

use launcher_core::artwork::ArtworkKeys;
use launcher_core::error::IoContext;
use launcher_core::logfile::{FLUSH_INTERVAL, LogFile};
use tauri::State;

use crate::commands::{CmdResult, err, open_path};
use crate::state::AppState;

static LOG: OnceLock<LogFile> = OnceLock::new();

/// Starts logging. Panics end up in the log as well.
pub fn init(dir: std::path::PathBuf, version: &str) {
    let log = LOG.get_or_init(|| LogFile::new(dir));
    if log::set_logger(log).is_err() {
        return;
    }
    log::set_max_level(log::LevelFilter::Debug);
    let print = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("Absturz: {info}");
        print(info);
    }));
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(Duration::from_secs(FLUSH_INTERVAL as u64));
            tick();
        }
    });
    log::info!(
        "Gestartet: Version {version}, {}",
        launcher_core::util::os_version()
    );
}

fn tick() {
    if let Some(log) = LOG.get() {
        log.tick();
    }
}

/// Writes out what is left, before the app ends.
pub fn finish() {
    log::info!("Beendet");
    if let Some(log) = LOG.get() {
        log.finish();
    }
}

pub fn hide_keys(keys: &ArtworkKeys) {
    if let Some(log) = LOG.get() {
        let keys = [
            &keys.steamgriddb,
            &keys.igdb_client_id,
            &keys.igdb_client_secret,
        ];
        log.set_secrets(keys.into_iter().flatten().cloned().collect());
    }
}

/// An error or note from the interface.
#[tauri::command]
pub fn log_ui(level: String, message: String) {
    match level.as_str() {
        "error" => log::error!(target: "ui", "Oberfläche: {message}"),
        _ => log::debug!(target: "ui", "Oberfläche: {message}"),
    }
}

#[tauri::command]
pub fn is_log_verbose() -> bool {
    LOG.get().is_some_and(LogFile::is_verbose)
}

#[tauri::command]
pub fn set_log_verbose(on: bool) {
    if let Some(log) = LOG.get() {
        log.set_verbose(on);
        log::info!("Ausführliches Logging {}", if on { "an" } else { "aus" });
    }
}

#[tauri::command]
pub fn open_logs(state: State<AppState>) -> CmdResult<()> {
    let dir = state.data_dir.join("logs");
    std::fs::create_dir_all(&dir).ctx(&dir).map_err(err)?;
    if let Some(log) = LOG.get() {
        log::Log::flush(log);
    }
    open_path(dir)
}
