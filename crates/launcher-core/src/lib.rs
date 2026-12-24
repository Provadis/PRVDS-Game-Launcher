//! Core logic of the PRVDS Game Launcher.
//!
//! Everything in here is plain Rust and independent of the GUI, so it can be
//! unit tested on any OS. Windows specific bits (registry, credential store)
//! sit behind `cfg(windows)`.

pub mod artwork;
pub mod backgrounds;
pub mod backup;
pub mod boards;
pub mod bookmarks;
pub mod bulk;
pub mod connectors;
pub mod covers;
pub mod desktop_icons;
pub mod epic;
pub mod error;
pub mod folders;
pub mod importer;
pub mod launch;
pub mod launchers;
pub mod library;
pub mod locate;
pub mod logfile;
pub mod model;
pub mod playtime;
pub mod query;
pub mod scanner;
pub mod secrets;
pub mod shortcuts;
pub mod storage;
pub mod suggest;
pub mod util;

pub use error::{Error, Result};
