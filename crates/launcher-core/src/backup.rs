//! Backups of the library database, and restoring them.
//!
//! A backup is a complete SQLite file in the backups folder, written with
//! `VACUUM INTO` so it includes what is still in the write-ahead log. It gets
//! its final name only after it was checked, so there are no half backups.
//! Covers and backgrounds are not part of it.

use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;

use crate::error::{Error, IoContext, Result};
use crate::importer::{EntryState, JournalEntry};
use crate::library::{Library, SCHEMA_VERSION};
use crate::model::Game;

const DAY: i64 = 86_400;

/// Why a backup was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    Daily,
    /// Before a new version changes the database's structure.
    Upgrade,
    Manual,
    /// Before another backup was restored.
    Restore,
}

impl Reason {
    const ALL: [Reason; 4] = [
        Reason::Daily,
        Reason::Upgrade,
        Reason::Manual,
        Reason::Restore,
    ];

    fn as_str(self) -> &'static str {
        match self {
            Reason::Daily => "daily",
            Reason::Upgrade => "upgrade",
            Reason::Manual => "manual",
            Reason::Restore => "restore",
        }
    }

    /// How many are kept.
    fn keep(self) -> usize {
        match self {
            Reason::Daily => 7,
            Reason::Upgrade | Reason::Restore => 3,
            Reason::Manual => 10,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    /// File name, which also identifies the backup.
    pub name: String,
    pub created_at: i64,
    pub reason: Reason,
    pub bytes: u64,
}

pub struct Backups {
    dir: PathBuf,
}

impl Backups {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// All backups, newest first.
    pub fn list(&self) -> Vec<BackupInfo> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut found: Vec<_> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let (created_at, reason) = parse_name(&name)?;
                let bytes = e.metadata().ok()?.len();
                Some(BackupInfo {
                    name,
                    created_at,
                    reason,
                    bytes,
                })
            })
            .collect();
        found.sort_by(|a, b| (b.created_at, &b.name).cmp(&(a.created_at, &a.name)));
        found
    }

    /// Backs up the library now and deletes surplus old backups.
    pub fn create(&self, lib: &Library, reason: Reason, now: i64) -> Result<BackupInfo> {
        self.create_from(lib.conn(), reason, now)
    }

    pub(crate) fn create_from(
        &self,
        conn: &Connection,
        reason: Reason,
        now: i64,
    ) -> Result<BackupInfo> {
        fs::create_dir_all(&self.dir).ctx(&self.dir)?;
        let tmp = self.dir.join("backup.tmp");
        remove_if_there(&tmp)?;
        let written = conn
            .execute("VACUUM INTO ?1", [tmp.to_string_lossy()])
            .map_err(Error::from)
            .and_then(|_| check(&tmp));
        if let Err(e) = written {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        // Two backups within a second: move on to the next free name.
        let (created_at, path) = (now..)
            .map(|at| (at, self.dir.join(file_name(at, reason))))
            .find(|(_, p)| !p.exists())
            .expect("infinite iterator");
        fs::rename(&tmp, &path).ctx(&path)?;
        self.prune(reason);
        log::info!("Sicherung angelegt: {}", file_name(created_at, reason));
        Ok(BackupInfo {
            name: file_name(created_at, reason),
            created_at,
            reason,
            bytes: fs::metadata(&path).ctx(&path)?.len(),
        })
    }

    /// The daily backup: at most one per calendar day (UTC), and none if the
    /// newest backup already holds the same data.
    pub fn daily(&self, lib: &Library, now: i64) -> Result<Option<BackupInfo>> {
        let all = self.list();
        let done_today = all.iter().any(|b| {
            b.reason == Reason::Daily && b.created_at.div_euclid(DAY) >= now.div_euclid(DAY)
        });
        if done_today {
            return Ok(None);
        }
        if let Some(newest) = all.first() {
            // An unreadable backup counts as different.
            let same = open_read_only(&self.dir.join(&newest.name))
                .and_then(|c| fingerprint(&c))
                .is_ok_and(|old| fingerprint(lib.conn()).is_ok_and(|new| new == old));
            if same {
                return Ok(None);
            }
        }
        self.create(lib, Reason::Daily, now).map(Some)
    }

    /// Path of a listed backup. Refuses anything that is not a plain backup name.
    fn path_of(&self, name: &str) -> Result<PathBuf> {
        let path = self.dir.join(name);
        if parse_name(name).is_none() || !path.is_file() {
            return Err(Error::Other("Diese Sicherung gibt es nicht mehr".into()));
        }
        Ok(path)
    }

    /// Checks a backup and brings a copy of it up to the current structure.
    /// The backup itself is not touched. Delete the copy when done.
    fn prepare(&self, name: &str) -> Result<PathBuf> {
        let path = self.path_of(name)?;
        check(&path)?;
        let tmp = self.dir.join("restore.tmp");
        remove_with_wal(&tmp)?;
        fs::copy(&path, &tmp).ctx(&tmp)?;
        let ready = Library::open(&tmp).and_then(|lib| {
            // Folds the log back in, so the one file is complete.
            lib.conn()
                .query_row("PRAGMA journal_mode = DELETE", [], |_| Ok(()))?;
            Ok(())
        });
        match ready.and_then(|_| check(&tmp)) {
            Ok(()) => Ok(tmp),
            Err(e) => {
                let _ = remove_with_wal(&tmp);
                Err(e)
            }
        }
    }

    /// Replaces the library's contents with a backup. The current contents
    /// are backed up first; if anything fails, the library stays as it was.
    pub fn restore(&self, lib: &mut Library, name: &str, now: i64) -> Result<()> {
        let ready = self.prepare(name)?;
        let result = self
            .create(lib, Reason::Restore, now)
            .and_then(|_| lib.replace_contents(&open_read_only(&ready)?));
        let _ = remove_with_wal(&ready);
        result
    }

    /// Puts a backup in place of a library that can't be opened. The broken
    /// files are kept next to it under another name.
    pub fn restore_over_broken(&self, db: &Path, name: &str, now: i64) -> Result<Library> {
        let ready = self.prepare(name)?;
        set_aside(db, now)?;
        fs::rename(&ready, db).ctx(db)?;
        Library::open(db)
    }

    /// Deletes the oldest backups made for `reason`.
    fn prune(&self, reason: Reason) {
        let of_reason = self.list().into_iter().filter(|b| b.reason == reason);
        for old in of_reason.skip(reason.keep()) {
            let _ = fs::remove_file(self.dir.join(old.name));
        }
    }
}

/// Moves a database (with its log files) out of the way without deleting it.
pub fn set_aside(db: &Path, now: i64) -> Result<()> {
    for suffix in ["-wal", "-shm", ""] {
        let from = with_suffix(db, suffix);
        if from.exists() {
            let to = with_suffix(&db.with_extension(format!("broken-{now}.db")), suffix);
            fs::rename(&from, &to).ctx(&from)?;
        }
    }
    Ok(())
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    s.into()
}

fn remove_if_there(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e).ctx(path),
        _ => Ok(()),
    }
}

fn remove_with_wal(path: &Path) -> Result<()> {
    for suffix in ["-wal", "-shm", ""] {
        remove_if_there(&with_suffix(path, suffix))?;
    }
    Ok(())
}

fn file_name(at: i64, reason: Reason) -> String {
    format!("library-{at}-{}.db", reason.as_str())
}

fn parse_name(name: &str) -> Option<(i64, Reason)> {
    let (at, reason) = name
        .strip_prefix("library-")?
        .strip_suffix(".db")?
        .split_once('-')?;
    let reason = Reason::ALL.into_iter().find(|r| r.as_str() == reason)?;
    Some((at.parse().ok()?, reason))
}

fn open_read_only(path: &Path) -> Result<Connection> {
    Ok(Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?)
}

/// Makes sure a file is an intact library this version can read.
fn check(path: &Path) -> Result<()> {
    let damaged = || Error::Other("Diese Sicherung ist beschädigt".into());
    let conn = open_read_only(path)?;
    let state: String = conn
        .query_row("PRAGMA integrity_check(1)", [], |r| r.get(0))
        .map_err(|_| damaged())?;
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if state != "ok" || version < 1 {
        return Err(damaged());
    }
    if version > SCHEMA_VERSION {
        return Err(Error::Other(
            "Diese Sicherung stammt aus einer neueren Version der App".into(),
        ));
    }
    Ok(())
}

/// A hash over everything stored, to tell whether something changed. Leaves
/// out when a game's images were last looked up, as that changes by itself.
fn fingerprint(conn: &Connection) -> Result<u64> {
    let mut hash = DefaultHasher::new();
    let schema: Vec<(String, Option<String>)> = conn
        .prepare("SELECT name, sql FROM sqlite_master WHERE type = 'table' ORDER BY name")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    schema.hash(&mut hash);
    for (table, _) in &schema {
        let mut stmt = conn.prepare(&format!("SELECT * FROM \"{table}\" ORDER BY rowid"))?;
        let columns: Vec<usize> = stmt
            .column_names()
            .iter()
            .enumerate()
            .filter(|(_, c)| **c != "art_checked_at")
            .map(|(i, _)| i)
            .collect();
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            for &i in &columns {
                match row.get_ref(i)? {
                    ValueRef::Null => 0u8.hash(&mut hash),
                    ValueRef::Integer(n) => (1u8, n).hash(&mut hash),
                    ValueRef::Real(n) => (2u8, n.to_bits()).hash(&mut hash),
                    ValueRef::Text(t) => (3u8, t).hash(&mut hash),
                    ValueRef::Blob(b) => (4u8, b).hash(&mut hash),
                }
            }
        }
    }
    Ok(hash.finish())
}

/// Where the library and the shortcuts folder disagree after a restore,
/// because shortcuts were imported or put back since the backup.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutDifferences {
    /// Games whose shortcut is no longer in the folder.
    pub missing: Vec<String>,
    /// Shortcuts in the folder that belong to no game.
    pub unused: Vec<String>,
}

pub fn shortcut_differences(games: &[Game], journal: &[JournalEntry]) -> ShortcutDifferences {
    let mut out = ShortcutDifferences::default();
    for g in games.iter().filter(|g| g.journal_id.is_some()) {
        let there = journal.iter().any(|e| {
            Some(&e.id) == g.journal_id.as_ref()
                && e.state == EntryState::Moved
                && Path::new(&e.stored_path).exists()
        });
        if !there {
            out.missing.push(g.name.clone());
        }
    }
    for e in journal.iter().filter(|e| e.state == EntryState::Moved) {
        let used = games.iter().any(|g| g.journal_id.as_ref() == Some(&e.id));
        if !used && Path::new(&e.stored_path).exists() {
            let name = Path::new(&e.stored_path).file_name();
            out.unused
                .push(name.unwrap_or_default().to_string_lossy().into_owned());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::importer::Importer;
    use crate::model::NewGame;

    fn setup() -> (tempfile::TempDir, PathBuf, Backups) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let backups = Backups::new(tmp.path().join("backups"));
        (tmp, db, backups)
    }

    fn add(lib: &Library, name: &str) -> Game {
        lib.add_game(&NewGame {
            name: name.into(),
            ..Default::default()
        })
        .unwrap()
    }

    fn names(lib: &Library) -> Vec<String> {
        lib.games().unwrap().into_iter().map(|g| g.name).collect()
    }

    #[test]
    fn restores_everything() {
        let (_tmp, db, backups) = setup();
        let mut lib = Library::open(&db).unwrap();
        let g = add(&lib, "Elden Ring");
        lib.add_tag(g.id, "Souls").unwrap();
        let c = lib.create_collection("Favoriten").unwrap();
        lib.set_in_collection(c.id, g.id, true).unwrap();
        lib.create_board("Abend").unwrap();
        lib.add_session(g.id, 1000, 4600).unwrap();
        lib.set_setting("lang", Some("en")).unwrap();
        let saved = backups.create(&lib, Reason::Manual, 5000).unwrap();
        let before = fingerprint(lib.conn()).unwrap();

        lib.delete_game(g.id).unwrap();
        lib.delete_collection(c.id).unwrap();
        add(&lib, "Hades II");
        backups.restore(&mut lib, &saved.name, 6000).unwrap();

        assert_eq!(fingerprint(lib.conn()).unwrap(), before);
        assert_eq!(lib.games().unwrap()[0].playtime_secs, 3600);
        // The state before the restore can be brought back as well.
        let undo = backups.list().remove(0);
        assert_eq!(undo.reason, Reason::Restore);
        backups.restore(&mut lib, &undo.name, 7000).unwrap();
        assert_eq!(names(&lib), ["Hades II"]);
        // And it is all in the file, not just in this connection.
        drop(lib);
        assert_eq!(names(&Library::open(&db).unwrap()), ["Hades II"]);
        assert!(!backups.dir.join("restore.tmp").exists());
    }

    #[test]
    fn includes_what_is_still_in_the_log() {
        let (_tmp, db, backups) = setup();
        let lib = Library::open(&db).unwrap();
        lib.conn()
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
            .unwrap();
        lib.conn()
            .execute_batch("PRAGMA wal_autocheckpoint = 0;")
            .unwrap();
        add(&lib, "Valheim");
        let main_file = fs::read(&db).unwrap();
        assert!(!main_file.windows(7).any(|w| w == b"Valheim"));

        let saved = backups.create(&lib, Reason::Daily, 1).unwrap();
        let copy = Library::open(&backups.dir.join(saved.name)).unwrap();
        assert_eq!(names(&copy), ["Valheim"]);
    }

    #[test]
    fn daily_only_when_something_changed() {
        let (_tmp, db, backups) = setup();
        let lib = Library::open(&db).unwrap();
        let g = add(&lib, "Hades II");
        assert!(backups.daily(&lib, 10 * DAY).unwrap().is_some());
        add(&lib, "Valheim");
        // Same day.
        assert!(backups.daily(&lib, 10 * DAY + 80_000).unwrap().is_none());
        assert!(backups.daily(&lib, 11 * DAY).unwrap().is_some());
        // Nothing but a look for new covers since.
        lib.set_art_checked(g.id, 99).unwrap();
        assert!(backups.daily(&lib, 12 * DAY).unwrap().is_none());
        lib.set_setting("lang", Some("en")).unwrap();
        assert!(backups.daily(&lib, 12 * DAY).unwrap().is_some());
    }

    #[test]
    fn keeps_the_newest_of_each_kind() {
        let (_tmp, db, backups) = setup();
        let lib = Library::open(&db).unwrap();
        for i in 0..12 {
            backups.create(&lib, Reason::Daily, i * DAY).unwrap();
            backups.create(&lib, Reason::Upgrade, i * DAY).unwrap();
        }
        let days = |reason| -> Vec<i64> {
            let all = backups.list().into_iter().filter(|b| b.reason == reason);
            all.map(|b| b.created_at / DAY).collect()
        };
        assert_eq!(days(Reason::Daily), [11, 10, 9, 8, 7, 6, 5]);
        assert_eq!(days(Reason::Upgrade), [11, 10, 9]);
    }

    #[test]
    fn refuses_damaged_and_foreign_files() {
        let (_tmp, db, backups) = setup();
        let mut lib = Library::open(&db).unwrap();
        for i in 0..200 {
            add(&lib, &format!("Spiel {i}"));
        }
        let saved = backups.create(&lib, Reason::Manual, 1).unwrap();
        let path = backups.dir.join(&saved.name);
        let good = fs::read(&path).unwrap();

        let mut bad = good.clone();
        let half = bad.len() / 2;
        bad[half..].fill(0xAA);
        for bytes in [bad, good[..half].to_vec(), b"no database".to_vec(), vec![]] {
            fs::write(&path, bytes).unwrap();
            assert!(backups.restore(&mut lib, &saved.name, 2).is_err());
            assert_eq!(names(&lib).len(), 200);
        }
        assert!(backups.restore(&mut lib, "../library.db", 2).is_err());
        assert!(backups.restore(&mut lib, "library-5-manual.db", 2).is_err());

        fs::write(&path, good).unwrap();
        let newer = Connection::open(&path).unwrap();
        newer.pragma_update(None, "user_version", 999).unwrap();
        drop(newer);
        assert!(backups.restore(&mut lib, &saved.name, 2).is_err());
    }

    #[test]
    fn replaces_a_broken_library() {
        let (tmp, db, backups) = setup();
        let lib = Library::open(&db).unwrap();
        add(&lib, "Hades II");
        let saved = backups.create(&lib, Reason::Daily, 1).unwrap();
        drop(lib);
        fs::write(&db, b"garbage, not a database at all").unwrap();
        assert!(Library::open(&db).is_err());

        let lib = backups.restore_over_broken(&db, &saved.name, 7).unwrap();
        assert_eq!(names(&lib), ["Hades II"]);
        let kept = fs::read(tmp.path().join("library.broken-7.db")).unwrap();
        assert!(kept.starts_with(b"garbage"));
    }

    #[test]
    fn finds_shortcuts_that_moved_since() {
        let tmp = tempfile::tempdir().unwrap();
        let imp = Importer::new(tmp.path().join("Shortcuts"), tmp.path().join("j.json")).unwrap();
        let lib = Library::open_in_memory().unwrap();
        let mut entries = Vec::new();
        for name in ["Da", "Zurueckgelegt", "Neu"] {
            let src = tmp.path().join(format!("{name}.url"));
            fs::write(&src, name).unwrap();
            entries.push(imp.move_in(&src).unwrap());
        }
        for (name, e) in [("Da", &entries[0]), ("Zurueckgelegt", &entries[1])] {
            lib.add_game(&NewGame {
                name: name.into(),
                journal_id: Some(e.id.clone()),
                ..Default::default()
            })
            .unwrap();
        }
        imp.restore(&entries[1].id).unwrap();
        let diff = shortcut_differences(&lib.games().unwrap(), &imp.entries().unwrap());
        assert_eq!(diff.missing, ["Zurueckgelegt"]);
        assert_eq!(diff.unused, ["Neu.url"]);
    }
}
