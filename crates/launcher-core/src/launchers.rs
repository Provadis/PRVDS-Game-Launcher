//! What the launchers and the user's folders have, next to what the library
//! knows. Scanning takes a while, so the library is only locked around it.

use std::sync::{Mutex, MutexGuard};

use serde::Serialize;

use crate::connectors::{self, CONNECTOR_PLATFORMS, InstalledGame, match_existing};
use crate::error::{Error, Result};
use crate::folders::{GameFolder, scan_folder};
use crate::library::Library;
use crate::model::{Game, Platform};
use crate::msg;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherCandidate {
    /// To import it with.
    pub id: String,
    pub game: InstalledGame,
    /// The library game it matches, if any.
    pub existing_id: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherScan {
    pub games: Vec<LauncherCandidate>,
    /// Game folders that can't be read right now.
    pub unreachable: Vec<String>,
}

fn lock(lib: &Mutex<Library>) -> MutexGuard<'_, Library> {
    lib.lock().unwrap()
}

/// All games installed in the given launchers (all when empty) and in the
/// user's own folders.
pub fn scan(lib: &Mutex<Library>, platforms: &[Platform]) -> Result<LauncherScan> {
    let platforms = if platforms.is_empty() {
        &CONNECTOR_PLATFORMS
    } else {
        platforms
    };
    let folders = lock(lib).game_folders()?;
    let scan = connectors::scan(platforms, &folders);
    let (games, choices) = {
        let lib = lock(lib);
        (lib.games()?, lib.folder_choices()?)
    };
    let found = scan.games.into_iter().map(|mut g| {
        let existing = match_existing(&g, &games);
        if let Some(known) = existing {
            g.adopt(known);
        } else if let Some(choice) = choices.get(&g.platform_id).filter(|_| g.is_loose()) {
            g.choose(choice);
        }
        LauncherCandidate {
            id: g.key(),
            existing_id: existing.map(|x| x.id),
            game: g,
        }
    });
    Ok(LauncherScan {
        games: found.collect(),
        unreachable: scan.unreachable,
    })
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    /// Games newly found in the launchers that are not in the library yet.
    pub new_games: usize,
    /// Connector games no launcher has any more.
    pub uninstalled: Vec<Game>,
    /// Games that were marked uninstalled and are back.
    pub reinstalled: Vec<Game>,
}

/// Which connector games are (still) installed? Marks them in the library.
pub fn sync(lib: &Mutex<Library>) -> Result<SyncReport> {
    let folders = lock(lib).game_folders()?;
    let scan = connectors::scan(&CONNECTOR_PLATFORMS, &folders);
    let lib = lock(lib);
    let games = lib.games()?;
    let mut report = SyncReport::default();
    for f in &scan.games {
        match match_existing(f, &games) {
            Some(g) => {
                if !g.installed {
                    lib.set_installed(g.id, true)?;
                    report.reinstalled.push(lib.game(g.id)?);
                }
            }
            None => report.new_games += 1,
        }
    }
    for g in connectors::uninstalled(&scan, &games) {
        lib.set_installed(g.id, false)?;
        report.uninstalled.push(lib.game(g.id)?);
    }
    log::info!(
        "Launcher abgeglichen: {} Spiele, {} neu, {} deinstalliert, {} wieder da",
        scan.games.len(),
        report.new_games,
        report.uninstalled.len(),
        report.reinstalled.len()
    );
    Ok(report)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderStatus {
    #[serde(flatten)]
    folder: GameFolder,
    /// False while the folder can't be read, e.g. its drive is not connected.
    reachable: bool,
    detected: Vec<Platform>,
    games: usize,
}

/// The user's game folders with what is in them.
pub fn folder_status(lib: &Mutex<Library>) -> Result<Vec<FolderStatus>> {
    let folders = lock(lib).game_folders()?;
    let status = folders.into_iter().map(|folder| {
        let scan = scan_folder(&folder);
        let reachable = scan.is_some();
        let scan = scan.unwrap_or_default();
        FolderStatus {
            folder,
            reachable,
            detected: scan.detected,
            games: scan.games.len(),
        }
    });
    Ok(status.collect())
}

/// Corrects a folder's service (`None` = detect it). Returns the library
/// games that changed with it.
pub fn set_folder_platform(
    lib: &Mutex<Library>,
    id: i64,
    platform: Option<Platform>,
) -> Result<Vec<Game>> {
    let folders = lock(lib).game_folders()?;
    let old = folders
        .into_iter()
        .find(|f| f.id == id)
        .ok_or_else(|| Error::Reason(msg!("Ordner nicht gefunden")))?;
    let new = GameFolder {
        platform,
        ..old.clone()
    };
    let before = scan_folder(&old).unwrap_or_default().games;
    let after = scan_folder(&new).unwrap_or_default().games;
    let lib = lock(lib);
    lib.set_folder_platform(id, platform)?;
    lib.follow_folder_platform(&before, &after)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_a_game_from_the_folder_to_the_library_and_back() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path().join("Games/Foo");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("foo.exe"), "x").unwrap();
        let root = tmp.path().join("Games").to_string_lossy().into_owned();
        let lib = Mutex::new(Library::open_in_memory().unwrap());
        lock(&lib).add_game_folder(&root).unwrap();
        let status = folder_status(&lib).unwrap().remove(0);
        assert!(status.reachable && status.games == 1);

        // Corrected before the import.
        let found = scan(&lib, &[Platform::Riot]).unwrap().games.remove(0);
        assert_eq!(found.existing_id, None);
        lock(&lib)
            .save_folder_choice(&found.game.platform_id, Some(Platform::Ea), None)
            .unwrap();
        let found = scan(&lib, &[Platform::Riot]).unwrap().games.remove(0);
        assert_eq!(found.game.platform, Platform::Ea);

        let added = lock(&lib).import_found(&[found.game]).unwrap().remove(0).0;
        let again = scan(&lib, &[Platform::Riot]).unwrap().games.remove(0);
        assert_eq!(again.existing_id, Some(added.id));

        let away = tmp.path().join("Foo");
        std::fs::rename(&game, &away).unwrap();
        assert_eq!(sync(&lib).unwrap().uninstalled.len(), 1);
        std::fs::rename(&away, &game).unwrap();
        let report = sync(&lib).unwrap();
        assert_eq!(report.reinstalled.len(), 1);
        assert_eq!(report.uninstalled.len(), 0);

        let changed = set_folder_platform(&lib, status.folder.id, Some(Platform::Epic)).unwrap();
        // This game has been corrected on its own.
        assert!(changed.is_empty());
        assert!(set_folder_platform(&lib, 99, None).is_err());
    }
}
