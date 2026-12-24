//! Tauri commands called from the frontend: thin calls into `launcher_core`,
//! by topic. Backups, storage, tray, logs and updates have theirs next to the
//! code that runs in the background.

pub mod art;
pub mod games;
pub mod launch;
pub mod launchers;
pub mod settings;
pub mod shortcuts;
pub mod views;

pub type CmdResult<T> = Result<T, String>;

pub fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Runs blocking work (network, disk) off the main thread.
pub async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> CmdResult<T> + Send + 'static,
) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(err)?
}
