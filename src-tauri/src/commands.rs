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

use launcher_core::error::{IoContext, Message};
use launcher_core::msg;

pub type CmdResult<T> = Result<T, Message>;

pub fn err(e: launcher_core::Error) -> Message {
    e.message()
}

/// For errors that should not happen and that no text explains.
pub fn unexpected(e: impl std::fmt::Display) -> Message {
    msg!("Unerwarteter Fehler: {error}", error = e)
}

/// Opens a file, folder or address with the program Windows has for it.
pub fn open_path(target: impl AsRef<std::path::Path>) -> CmdResult<()> {
    let target = target.as_ref();
    open::that_detached(target).ctx(target).map_err(err)
}

/// Runs blocking work (network, disk) off the main thread.
pub async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> CmdResult<T> + Send + 'static,
) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(unexpected)?
}
