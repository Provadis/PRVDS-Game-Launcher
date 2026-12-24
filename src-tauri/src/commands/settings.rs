//! API keys, and where things are stored.

use launcher_core::artwork::{ArtworkKeys, KeyChecks, KeysSet};
use launcher_core::scanner::{self};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use super::{CmdResult, blocking, err};
use crate::state::AppState;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// App version, e.g. `0.2.0` or `0.2.0-dev.42` for dev builds.
    version: String,
    keys: KeysSet,
    data_dir: String,
    shortcuts_dir: String,
    desktop_dirs: Vec<String>,
}

#[tauri::command]
pub fn get_settings(app: AppHandle, state: State<AppState>) -> Settings {
    Settings {
        version: app.package_info().version.to_string(),
        keys: (&state.secrets.load()).into(),
        data_dir: state.data_dir.to_string_lossy().into_owned(),
        shortcuts_dir: state
            .importer
            .shortcuts_dir()
            .to_string_lossy()
            .into_owned(),
        desktop_dirs: scanner::desktop_dirs()
            .iter()
            .map(|d| d.to_string_lossy().into_owned())
            .collect(),
    }
}

/// Stores changed keys (see [`ArtworkKeys::with`]) and has the services check
/// them. They are kept whatever the services say, as they may be offline.
#[tauri::command]
pub async fn save_keys(app: AppHandle, keys: ArtworkKeys) -> CmdResult<KeyChecks> {
    blocking(move || {
        let state = app.state::<AppState>();
        let keys = state.secrets.load().with(keys);
        crate::logs::hide_keys(&keys);
        state.secrets.save(&keys).map_err(err)?;
        state.art.set_keys(keys);
        Ok(state.art.check_keys())
    })
    .await
}

#[tauri::command]
pub fn open_data_folder(state: State<AppState>) -> CmdResult<()> {
    open::that_detached(&state.data_dir).map_err(err)
}
