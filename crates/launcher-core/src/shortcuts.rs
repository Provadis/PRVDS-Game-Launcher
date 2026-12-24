//! Desktop shortcuts and the games they belong to.
//!
//! The [`Importer`] moves the files, the library knows the games. This module
//! keeps the two together, and finds shortcuts that lost their game: after a
//! crash during an import, or because a backup or an empty library took the
//! place of the one that knew them.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::MutexGuard;
use std::time::Duration;

use serde::Serialize;

use crate::connectors::shortcut_matches;
use crate::covers::CoverStore;
use crate::desktop_icons::{self, IconPosition};
use crate::error::{Error, Message, Result};
use crate::importer::{EntryState, Importer, JournalEntry};
use crate::library::Library;
use crate::locate::locate;
use crate::model::{Game, GameSource, NewGame};
use crate::msg;
use crate::scanner::{self, Candidate, ShortcutKind};
use crate::util::file_name_of;

/// A shortcut in the library folder that belongs to no game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Orphan {
    /// Its journal entry.
    pub id: String,
    pub name: String,
    pub original_path: String,
}

/// Where the library and the shortcuts folder disagree.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutDifferences {
    /// Names of games whose shortcut is no longer in the folder.
    pub missing: Vec<String>,
    pub unused: Vec<Orphan>,
}

/// A shortcut that was put back, and where its icon should go.
#[derive(Debug)]
pub struct PutBack {
    pub path: PathBuf,
    position: Option<IconPosition>,
    moved_at: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub path: String,
    pub error: Message,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub imported: Vec<Game>,
    pub failed: Vec<Failure>,
    /// Names of games whose shortcut had to stay on the desktop (no rights
    /// to delete it there, typically the public desktop).
    pub kept_on_desktop: Vec<String>,
}

pub struct Shortcuts<'a> {
    pub importer: &'a Importer,
    pub covers: CoverStore<'a>,
}

impl Shortcuts<'_> {
    fn lib(&self) -> MutexGuard<'_, Library> {
        self.covers.lib.lock().unwrap()
    }

    /// Shortcuts on the desktop that can be imported.
    pub fn on_desktop(&self) -> Vec<Candidate> {
        // Those we could only copy (public desktop) are still there: hide them.
        let kept: Vec<String> = self
            .importer
            .entries()
            .unwrap_or_default()
            .into_iter()
            .filter(|e| e.original_kept && e.state == EntryState::Moved)
            .map(|e| e.original_path.to_lowercase())
            .collect();
        scanner::scan_dirs(&scanner::desktop_dirs())
            .into_iter()
            .filter(|c| !c.title.to_lowercase().contains("prvds game launcher"))
            .filter(|c| !kept.contains(&c.path.to_lowercase()))
            .collect()
    }

    /// Imports shortcuts from the desktop. `progress` hears how many of how
    /// many are done.
    pub fn import_all(
        &self,
        paths: Vec<String>,
        progress: impl FnMut(usize, usize),
    ) -> ImportReport {
        self.import_found(&self.on_desktop(), paths, progress)
    }

    fn import_found(
        &self,
        found: &[Candidate],
        paths: Vec<String>,
        mut progress: impl FnMut(usize, usize),
    ) -> ImportReport {
        let mut report = ImportReport::default();
        // Remember where the icons sat, so "back to desktop" can put them there again.
        let positions = desktop_icons::read_positions();
        let total = paths.len();
        for (done, path) in paths.into_iter().enumerate() {
            progress(done, total);
            let file = Path::new(&path);
            let position = positions.get(&desktop_icons::key(file)).copied();
            let imported = if found.iter().any(|c| c.path == path) {
                self.import(file, position)
            } else {
                Err(Error::Reason(msg!("Nicht mehr auf dem Desktop")))
            };
            match imported {
                Ok((game, kept)) => {
                    if kept {
                        report.kept_on_desktop.push(game.name.clone());
                    }
                    report.imported.push(game);
                }
                Err(e) => {
                    log::error!("Import fehlgeschlagen: {path}: {e}");
                    let error = e.message();
                    report.failed.push(Failure { path, error });
                }
            }
        }
        log::info!("Vom Desktop importiert: {} Spiele", report.imported.len());
        report
    }

    /// Imports one shortcut, for the game it belongs to if that is known
    /// already (see [`take_in`]). The flag says whether the original had to stay.
    pub fn import(&self, path: &Path, position: Option<IconPosition>) -> Result<(Game, bool)> {
        let candidate =
            scanner::inspect(path).ok_or_else(|| Error::Reason(msg!("Keine Verknüpfung")))?;
        let _pair = self.importer.pair_with_library();
        let entry = self.importer.move_in_at(path, position)?;
        let game = self
            .importer
            .entries()
            .and_then(|journal| take_in(&self.lib(), &journal, candidate, &entry));
        match game {
            Ok(game) => Ok((game, entry.original_kept)),
            Err(e) => {
                // Keep desktop and library consistent: put the shortcut back.
                let _ = self.importer.restore(&entry.id);
                Err(e)
            }
        }
    }

    /// Moves the shortcuts of launcher games off the desktop, so they can be
    /// put back like imported ones. Returns the games that had one.
    pub fn tidy(&self) -> Result<Vec<Game>> {
        let games: Vec<Game> = self
            .lib()
            .games()?
            .into_iter()
            .filter(|g| g.source == GameSource::Connector && g.journal_id.is_none())
            .collect();
        if games.is_empty() {
            return Ok(Vec::new());
        }
        let positions = desktop_icons::read_positions();
        let mut done = Vec::new();
        let mut used = HashSet::new();
        for c in self.on_desktop() {
            let Some(game) = games
                .iter()
                .find(|g| !used.contains(&g.id) && shortcut_matches(&c, g))
            else {
                continue;
            };
            let path = Path::new(&c.path);
            let _pair = self.importer.pair_with_library();
            let position = positions.get(&desktop_icons::key(path)).copied();
            let Ok(entry) = self.importer.move_in_at(path, position) else {
                continue;
            };
            let lib = self.lib();
            if lib
                .set_desktop_shortcut(game.id, Some(&entry.id), Some(&entry.original_path))
                .is_err()
            {
                let _ = self.importer.restore(&entry.id);
                continue;
            }
            used.insert(game.id);
            done.extend(lib.game(game.id));
        }
        Ok(done)
    }

    // ---- back to the desktop -------------------------------------------------

    /// Puts a game's shortcut back and takes the game out of the library until it
    /// is imported again. Launcher games stay, only their shortcut goes back.
    pub fn put_back(&self, id: i64) -> Result<PutBack> {
        let _pair = self.importer.pair_with_library();
        let lib = self.lib();
        let game = lib.game(id)?;
        let journal_id = game
            .journal_id
            .as_deref()
            .ok_or_else(|| Error::Reason(msg!("Für dieses Spiel gibt es keinen Import-Eintrag")))?;
        let back = self.restore(journal_id)?;
        if game.source == GameSource::Connector {
            lib.set_desktop_shortcut(id, None, None)?;
        } else {
            lib.put_away(id)?;
        }
        Ok(back)
    }

    /// Puts back the shortcuts of all games, and those without a game.
    /// `progress` hears how many of how many are done.
    pub fn put_back_all(
        &self,
        mut progress: impl FnMut(usize, usize),
    ) -> Result<(Vec<PutBack>, Vec<Failure>)> {
        let mut back = Vec::new();
        let mut failed = Vec::new();
        let mut games = self.lib().games()?;
        games.retain(|g| g.journal_id.is_some());
        let orphans = self.differences()?.unused;
        let total = games.len() + orphans.len();
        for g in games {
            progress(back.len() + failed.len(), total);
            match self.put_back(g.id) {
                Ok(b) => back.push(b),
                Err(e) => failed.push(Failure {
                    path: g.shortcut_path,
                    error: e.message(),
                }),
            }
        }
        for orphan in orphans {
            progress(back.len() + failed.len(), total);
            match self.put_back_orphan(&orphan.id) {
                Ok(b) => back.push(b),
                Err(e) => failed.push(Failure {
                    path: orphan.original_path,
                    error: e.message(),
                }),
            }
        }
        Ok((back, failed))
    }

    fn restore(&self, journal_id: &str) -> Result<PutBack> {
        let entry = self.importer.entry(journal_id)?;
        let path = self.importer.restore(journal_id)?;
        log::info!("Zurück auf den Desktop gelegt: {}", path.display());
        Ok(PutBack {
            path,
            position: entry.desktop_position,
            moved_at: entry.moved_at,
        })
    }

    /// Whether a game's shortcut can be put back, or there is none to put
    /// back. If not, the game can only be removed with [`Self::remove`].
    pub fn can_put_back(&self, game: &Game) -> Result<bool> {
        let Some(id) = &game.journal_id else {
            return Ok(true);
        };
        let entries = self.importer.entries()?;
        Ok(entries.iter().any(|e| e.id == *id && is_there(e)))
    }

    /// Removes a game with its play history. A launcher game's shortcut goes
    /// back to the desktop first. Desktop games are only removed if their
    /// shortcut is lost: otherwise it has to be put back.
    /// `without_shortcut`: the user knows that no shortcut comes back.
    pub fn remove(&self, id: i64, without_shortcut: bool) -> Result<Option<PutBack>> {
        let game = self.lib().game(id)?;
        let mut back = None;
        if let Some(journal_id) = &game.journal_id {
            if without_shortcut && !self.can_put_back(&game)? {
                self.importer.close(journal_id)?;
                log::info!("Ohne Verknüpfung entfernt: {}", game.name);
            } else if game.source == GameSource::Desktop {
                return Err(Error::Reason(msg!(
                    "Dieses Spiel kommt vom Desktop. Leg es zurück auf den Desktop."
                )));
            } else {
                back = Some(self.put_back(id)?);
            }
        }
        let files = self.lib().delete_game(id)?;
        self.covers.remove_files(&files);
        Ok(back)
    }

    // ---- shortcuts without a game ----------------------------------------------

    pub fn differences(&self) -> Result<ShortcutDifferences> {
        let _pair = self.importer.pair_with_library();
        let games = self.lib().games()?;
        Ok(shortcut_differences(&games, &self.importer.entries()?))
    }

    fn orphan_entry(&self, lib: &Library, journal_id: &str) -> Result<JournalEntry> {
        let entry = self.importer.entry(journal_id)?;
        let taken = lib
            .games()?
            .iter()
            .any(|g| g.journal_id.as_deref() == Some(journal_id));
        if taken || entry.state != EntryState::Moved {
            return Err(Error::Reason(msg!(
                "Diese Verknüpfung ist inzwischen zugeordnet"
            )));
        }
        Ok(entry)
    }

    /// Takes a shortcut back into the library: for the launcher game it
    /// belonged to, or as a game of its own.
    pub fn adopt(&self, journal_id: &str) -> Result<Game> {
        let _pair = self.importer.pair_with_library();
        let lib = self.lib();
        let entry = self.orphan_entry(&lib, journal_id)?;
        let candidate = scanner::inspect(Path::new(&entry.stored_path))
            .ok_or_else(|| Error::Reason(msg!("Keine Verknüpfung")))?;
        take_in(&lib, &self.importer.entries()?, candidate, &entry)
    }

    pub fn put_back_orphan(&self, journal_id: &str) -> Result<PutBack> {
        let _pair = self.importer.pair_with_library();
        self.orphan_entry(&self.lib(), journal_id)?;
        self.restore(journal_id)
    }
}

/// Gives a shortcut in the library folder to the game it belongs to: one from a
/// launcher, one whose shortcut was put back on the desktop before, or one
/// whose shortcut is lost. If there is none, it becomes a new game.
fn take_in(
    lib: &Library,
    journal: &[JournalEntry],
    candidate: Candidate,
    entry: &JournalEntry,
) -> Result<Game> {
    let there = stored_ids(journal);
    let mut waiting = lib.games()?;
    waiting.retain(|g| g.journal_id.as_deref().is_none_or(|id| !there.contains(id)));
    waiting.sort_by_key(|g| g.source != GameSource::Connector);
    waiting.extend(lib.away_games()?);
    let same_file = |g: &&Game| {
        g.original_path
            .as_ref()
            .is_some_and(|p| p.to_lowercase() == entry.original_path.to_lowercase())
    };
    let owner = waiting
        .iter()
        .find(|g| shortcut_matches(&candidate, g))
        .or_else(|| waiting.iter().find(same_file))
        .map(|g| g.id);
    let new = new_game(candidate, entry);
    match owner {
        Some(id) => lib.give_shortcut(id, &new),
        None => lib.add_game(&new),
    }
}

/// Journal entries whose shortcut is in the library folder.
fn stored_ids(journal: &[JournalEntry]) -> HashSet<&str> {
    journal
        .iter()
        .filter(|e| is_stored(e))
        .map(|e| &*e.id)
        .collect()
}

fn is_stored(e: &JournalEntry) -> bool {
    e.state == EntryState::Moved && Path::new(&e.stored_path).exists()
}

/// What is known about a game from its shortcut in the library folder.
fn new_game(candidate: Candidate, entry: &JournalEntry) -> NewGame {
    let target = candidate.info.target.as_deref();
    let install = locate(
        candidate.platform,
        candidate.platform_id.as_deref(),
        target.filter(|_| candidate.kind != ShortcutKind::Url),
        &candidate.title,
    );
    NewGame {
        name: candidate.title,
        platform: Some(candidate.platform),
        platform_id: candidate.platform_id,
        shortcut_path: entry.stored_path.clone(),
        original_path: Some(entry.original_path.clone()),
        journal_id: Some(entry.id.clone()),
        launch_target: candidate.info.target,
        install_dir: install.install_dir,
        process_exe: install.process_exe,
        ..Default::default()
    }
}

/// Whether an entry's shortcut is where the journal says, or back already.
fn is_there(e: &JournalEntry) -> bool {
    e.state == EntryState::Restored
        || Path::new(&e.stored_path).exists()
        || (e.original_kept && Path::new(&e.original_path).exists())
}

pub fn shortcut_differences(games: &[Game], journal: &[JournalEntry]) -> ShortcutDifferences {
    let there = stored_ids(journal);
    let used: HashSet<&str> = games
        .iter()
        .filter_map(|g| g.journal_id.as_deref())
        .collect();
    ShortcutDifferences {
        missing: games
            .iter()
            .filter(|g| {
                g.journal_id
                    .as_deref()
                    .is_some_and(|id| !there.contains(id))
            })
            .map(|g| g.name.clone())
            .collect(),
        unused: journal
            .iter()
            .filter(|e| is_stored(e))
            .filter(|e| !used.contains(&*e.id))
            .map(|e| Orphan {
                id: e.id.clone(),
                name: scanner::inspect(Path::new(&e.stored_path))
                    .map_or_else(|| file_name_of(&e.stored_path).into(), |c| c.title),
                original_path: e.original_path.clone(),
            })
            .collect(),
    }
}

/// Moves restored icons back to their old spots, in the background: Explorer
/// needs a moment to show new files before they can be positioned. If several
/// had the same spot, the last one imported gets it, as it sat there last.
pub fn place_icons(items: impl IntoIterator<Item = PutBack>) {
    let mut items: Vec<PutBack> = items.into_iter().collect();
    items.sort_by_key(|p| std::cmp::Reverse(p.moved_at));
    let items: Vec<_> = items
        .into_iter()
        .filter_map(|p| Some((p.path, p.position?)))
        .collect();
    if !items.is_empty() {
        std::thread::spawn(move || {
            desktop_icons::place_when_visible(items, Duration::from_secs(5))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::{Backups, Reason, set_aside};
    use crate::boards::{Board, BoardSlot};
    use crate::connectors::{InstalledGame, Launch};
    use crate::model::Platform;
    use std::fs;
    use std::sync::Mutex;

    struct Setup {
        tmp: tempfile::TempDir,
        importer: Importer,
        lib: Mutex<Library>,
    }

    impl Setup {
        fn new() -> Self {
            let tmp = tempfile::tempdir().unwrap();
            fs::create_dir(tmp.path().join("Desktop")).unwrap();
            let importer = Importer::new(
                tmp.path().join("Shortcuts"),
                tmp.path().join("journal.json"),
            );
            Self {
                importer: importer.unwrap(),
                lib: Mutex::new(Library::open(&tmp.path().join("library.db")).unwrap()),
                tmp,
            }
        }

        fn shortcuts(&self) -> Shortcuts<'_> {
            Shortcuts {
                importer: &self.importer,
                covers: CoverStore {
                    lib: &self.lib,
                    dir: self.tmp.path().join("covers"),
                },
            }
        }

        /// A Steam shortcut on the desktop.
        fn put(&self, name: &str, steam_id: u32) -> PathBuf {
            let path = self.tmp.path().join("Desktop").join(format!("{name}.url"));
            let url = format!("[InternetShortcut]\r\nURL=steam://rungameid/{steam_id}\r\n");
            fs::write(&path, url).unwrap();
            path
        }

        fn launcher_game(&self, name: &str) -> Game {
            let game = NewGame {
                name: name.into(),
                source: GameSource::Connector,
                ..Default::default()
            };
            self.lib.lock().unwrap().add_game(&game).unwrap()
        }

        fn names(&self) -> Vec<String> {
            let games = self.lib.lock().unwrap().games().unwrap();
            games.into_iter().map(|g| g.name).collect()
        }

        fn only_orphan(&self) -> Orphan {
            let mut unused = self.shortcuts().differences().unwrap().unused;
            assert_eq!(unused.len(), 1);
            unused.remove(0)
        }
    }

    #[test]
    fn a_crash_during_the_import_leaves_an_orphan() {
        let s = Setup::new();
        let path = s.put("Hades II", 1145350);
        // Moved, but the app died before the game was saved.
        s.importer.move_in(&path).unwrap();
        s.importer.recover().unwrap();
        let orphan = s.only_orphan();
        assert_eq!(orphan.name, "Hades II");

        let game = s.shortcuts().adopt(&orphan.id).unwrap();
        assert_eq!(game.platform_id.as_deref(), Some("1145350"));
        assert!(Path::new(&game.shortcut_path).exists());
        assert_eq!(s.shortcuts().differences().unwrap(), Default::default());
        // Only once, and not behind the game's back.
        assert!(s.shortcuts().adopt(&orphan.id).is_err());
        assert!(s.shortcuts().put_back_orphan(&orphan.id).is_err());
        assert_eq!(s.shortcuts().put_back(game.id).unwrap().path, path);
    }

    #[test]
    fn a_restored_backup_orphans_later_imports() {
        let s = Setup::new();
        let backups = Backups::new(s.tmp.path().join("backups"));
        let old = s.put("Valheim", 892970);
        s.shortcuts().import(&old, None).unwrap();
        let saved = backups
            .create(&s.lib.lock().unwrap(), Reason::Manual, 1)
            .unwrap();
        let new = s.put("Hades II", 1145350);
        s.shortcuts().import(&new, None).unwrap();
        backups
            .restore(&mut s.lib.lock().unwrap(), &saved.name, 2)
            .unwrap();
        assert_eq!(s.names(), ["Valheim"]);

        s.shortcuts().put_back_orphan(&s.only_orphan().id).unwrap();
        assert!(new.exists() && !old.exists());
    }

    #[test]
    fn imports_only_what_is_on_the_desktop() {
        let s = Setup::new();
        let here = s.put("Valheim", 892970);
        let elsewhere = s.tmp.path().join("other.url");
        fs::copy(&here, &elsewhere).unwrap();
        let found = scanner::scan_dirs(&[here.parent().unwrap().into()]);
        let paths = [&here, &elsewhere].map(|p| p.to_string_lossy().into_owned());
        let mut seen = Vec::new();
        let progress = |done, total| seen.push((done, total));
        let report = s.shortcuts().import_found(&found, paths.to_vec(), progress);
        assert_eq!((report.imported.len(), report.failed.len()), (1, 1));
        assert_eq!(seen, [(0, 2), (1, 2)]);
        assert!(!here.exists() && elsewhere.exists());
        assert_eq!(s.names(), ["Valheim"]);
    }

    #[test]
    fn an_empty_library_orphans_everything() {
        let s = Setup::new();
        let paths = [s.put("Valheim", 892970), s.put("Hades II", 1145350)];
        for p in &paths {
            s.shortcuts().import(p, None).unwrap();
        }
        let db = s.tmp.path().join("library.db");
        *s.lib.lock().unwrap() = Library::open_in_memory().unwrap();
        set_aside(&db, 1).unwrap();
        *s.lib.lock().unwrap() = Library::open(&db).unwrap();
        let unused = s.shortcuts().differences().unwrap().unused;
        assert_eq!(unused.len(), 2);

        s.shortcuts().adopt(&unused[0].id).unwrap();
        assert_eq!(s.names(), ["Valheim"]);
        let mut seen = Vec::new();
        let progress = |done, total| seen.push((done, total));
        let (back, failed) = s.shortcuts().put_back_all(progress).unwrap();
        assert_eq!(seen, [(0, 2), (1, 2)]);
        assert_eq!((back.len(), failed.len()), (2, 0));
        assert!(paths.iter().all(|p| p.exists()) && s.names().is_empty());
    }

    #[test]
    fn adopts_a_shortcut_for_its_launcher_game() {
        let s = Setup::new();
        let entry = s.importer.move_in(&s.put("Hades II", 1145350)).unwrap();
        let id = s.launcher_game("Hades II").id;
        let game = s.shortcuts().adopt(&entry.id).unwrap();
        assert_eq!((game.id, game.journal_id), (id, Some(entry.id)));
        assert_eq!(s.names().len(), 1);
    }

    #[test]
    fn imports_a_shortcut_for_its_launcher_game() {
        let s = Setup::new();
        let id = s.launcher_game("Hades II").id;
        let path = s.put("Hades II", 1145350);
        let (game, _) = s.shortcuts().import(&path, None).unwrap();
        assert_eq!(game.id, id);
        assert!(game.journal_id.is_some() && !path.exists());
        assert_eq!(s.names(), ["Hades II"]);

        assert_eq!(s.shortcuts().put_back(id).unwrap().path, path);
        assert!(path.exists());
        assert_eq!(s.names(), ["Hades II"]);
    }

    /// A board with a field of the given games, next to each other.
    fn board_with(lib: &Library, games: &[i64]) -> Board {
        let mut board = lib.create_board("Abend").unwrap();
        board.fields[0].slots = (0..).zip(games).map(|(col, &g)| slot(col, g)).collect();
        lib.save_board(&board).unwrap()
    }

    fn slot(col: u32, game_id: i64) -> BoardSlot {
        BoardSlot {
            col,
            game_id,
            ..Default::default()
        }
    }

    #[test]
    fn a_game_put_back_keeps_all_until_the_next_import() {
        let s = Setup::new();
        let sc = s.shortcuts();
        let path = s.put("Petit Planet", 5);
        let id = sc.import(&path, None).unwrap().0.id;
        let other = s.launcher_game("Hades II").id;
        let board = {
            let lib = s.lib.lock().unwrap();
            lib.add_session(id, 100, 160).unwrap();
            lib.add_tag(id, "gemütlich").unwrap();
            board_with(&lib, &[id, other])
        };

        sc.put_back_all(|_, _| ()).unwrap();
        assert_eq!(s.names(), ["Hades II"]);
        {
            let lib = s.lib.lock().unwrap();
            assert!(lib.tags().unwrap().is_empty());
            assert_eq!(lib.process_hints().unwrap().len(), 1);
            let mut seen = lib.board(board.id).unwrap();
            assert_eq!(seen.fields[0].slots, [slot(1, other)]);
            // Saving what is seen does not take the place away.
            seen.name = "Nacht".into();
            lib.save_board(&seen).unwrap();
        }

        let (back, _) = sc.import(&path, None).unwrap();
        assert_eq!((back.id, back.playtime_secs), (id, 60));
        assert_eq!(back.tags, ["gemütlich"]);
        assert!(Path::new(&back.shortcut_path).exists());
        let lib = s.lib.lock().unwrap();
        let after = lib.board(board.id).unwrap();
        assert_eq!((&*after.name, &after.fields), ("Nacht", &board.fields));
    }

    #[test]
    fn a_restored_backup_gets_its_shortcuts_from_the_desktop() {
        let s = Setup::new();
        let path = s.put("Petit Planet", 5);
        let id = s.shortcuts().import(&path, None).unwrap().0.id;
        let board = board_with(&s.lib.lock().unwrap(), &[id]);
        let backups = Backups::new(s.tmp.path().join("backups"));
        let saved = backups
            .create(&s.lib.lock().unwrap(), Reason::Manual, 1)
            .unwrap();
        s.shortcuts().put_back(id).unwrap();
        s.lib.lock().unwrap().delete_game(id).unwrap();
        backups
            .restore(&mut s.lib.lock().unwrap(), &saved.name, 2)
            .unwrap();

        let (game, _) = s.shortcuts().import(&path, None).unwrap();
        assert_eq!((game.id, s.names().len()), (id, 1));
        assert!(s.shortcuts().can_put_back(&game).unwrap());
        let lib = s.lib.lock().unwrap();
        assert_eq!(lib.board(board.id).unwrap(), board);
        assert_eq!(s.importer.entries().unwrap().len(), 2);
    }

    #[test]
    fn a_launcher_brings_back_a_game_that_was_put_back() {
        let s = Setup::new();
        let path = s.put("Hades II", 1145350);
        let id = s.shortcuts().import(&path, None).unwrap().0.id;
        s.shortcuts().put_back(id).unwrap();
        let lib = s.lib.lock().unwrap();
        let found = InstalledGame {
            platform: Platform::Steam,
            platform_id: "1145350".into(),
            name: "Hades II".into(),
            install_dir: Some("D:/Hades II".into()),
            process_exe: None,
            store_platform: None,
            exes: Vec::new(),
            launch: Launch::Url {
                url: "steam://rungameid/1145350".into(),
            },
        };
        let (game, new) = lib.import_found(&[found]).unwrap().remove(0);
        assert_eq!(
            (game.id, new, game.source),
            (id, false, GameSource::Connector)
        );
        assert!(game.launch_target.unwrap().contains("1145350"));
        assert_eq!(lib.games().unwrap().len(), 1);
    }

    /// Until 0.5.0-dev.64 the import added launcher games a second time.
    #[test]
    fn putting_all_back_removes_doubled_games() {
        let s = Setup::new();
        let path = s.put("Hades II", 1145350);
        s.shortcuts().import(&path, None).unwrap();
        let id = s.launcher_game("Hades II").id;
        assert_eq!(s.names().len(), 2);
        s.shortcuts().put_back_all(|_, _| ()).unwrap();
        assert!(path.exists());
        assert_eq!(s.names(), ["Hades II"]);

        let (game, _) = s.shortcuts().import(&path, None).unwrap();
        assert_eq!((game.id, s.names().len()), (id, 1));
    }

    #[test]
    fn removes_games_whose_shortcut_is_lost() {
        let s = Setup::new();
        let import = |name, id| s.shortcuts().import(&s.put(name, id), None).unwrap().0;
        let here = import("Da", 1);
        let no_file = import("Datei weg", 2);
        let no_entry = import("Eintrag weg", 3);
        fs::remove_file(&no_file.shortcut_path).unwrap();
        s.lib
            .lock()
            .unwrap()
            .set_desktop_shortcut(no_entry.id, Some("unbekannt"), None)
            .unwrap();
        let no_entry = s.lib.lock().unwrap().game(no_entry.id).unwrap();

        let sc = s.shortcuts();
        assert!(sc.can_put_back(&here).unwrap());
        assert!(sc.remove(here.id, true).is_err());
        for g in [&no_file, &no_entry] {
            assert!(!sc.can_put_back(g).unwrap());
            assert!(sc.put_back(g.id).is_err());
            assert!(sc.remove(g.id, false).is_err());
            sc.remove(g.id, true).unwrap();
        }
        assert_eq!(s.names(), ["Da"]);
        let closed = s.importer.entry(no_file.journal_id.as_ref().unwrap());
        assert_eq!(closed.unwrap().state, EntryState::Restored);
    }

    #[test]
    fn finds_shortcuts_that_moved_since() {
        let s = Setup::new();
        let import = |name, id| s.shortcuts().import(&s.put(name, id), None).unwrap().0;
        import("Da", 1);
        let gone = import("Zurueckgelegt", 2);
        s.importer.restore(&gone.journal_id.unwrap()).unwrap();
        s.importer.move_in(&s.put("Neu", 3)).unwrap();
        let diff = s.shortcuts().differences().unwrap();
        assert_eq!(diff.missing, ["Zurueckgelegt"]);
        assert_eq!(diff.unused[0].name, "Neu");
    }
}
