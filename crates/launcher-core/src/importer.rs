//! Moves shortcuts from the desktop into the library folder, safely and with undo.
//!
//! Steps for every file:
//! 1. copy it into the library folder (unique name),
//! 2. compare the copy byte by byte with the original,
//! 3. write a `pending` entry to the journal,
//! 4. delete the original,
//! 5. mark the entry as `moved`.
//!
//! If the app dies between 3 and 5, [`Importer::recover`] finishes or rolls
//! back the move on the next start. Undo copies the file back the same way.
//!
//! The previous journal is kept as `journal.json.bak`. If the journal can't be
//! read, [`Importer::recover`] goes back to that copy, and [`Importer::rebuild`]
//! adds what is missing from the library and the shortcuts folder.

use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use crate::desktop_icons::IconPosition;
use crate::error::{Error, IoContext, Message, Result};
use crate::model::Game;
use crate::msg;
use crate::util::{file_name_of, now};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntryState {
    Pending,
    Moved,
    Restored,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalEntry {
    pub id: String,
    pub original_path: String,
    pub stored_path: String,
    pub moved_at: i64,
    pub state: EntryState,
    /// Where the icon sat on the desktop before the import, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desktop_position: Option<IconPosition>,
    /// The original could not be deleted (e.g. on the public desktop, which
    /// needs admin rights), so the library holds a copy and it stays put.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub original_kept: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Journal {
    entries: Vec<JournalEntry>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryReport {
    /// Pending moves that were completed.
    pub completed: Vec<String>,
    /// Pending moves that were rolled back (original still there).
    pub rolled_back: Vec<String>,
    /// Set when the journal itself was damaged or gone.
    pub damage: Option<JournalDamage>,
}

/// What was left of a journal that could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum JournalDamage {
    /// The previous version could be used.
    RestoredCopy,
    /// Nothing; it starts empty and is rebuilt from the files.
    Lost,
}

pub struct Importer {
    shortcuts_dir: PathBuf,
    journal_path: PathBuf,
    /// Held for the whole of every operation: they all read the journal,
    /// change it and write it back, and pick free file names.
    lock: Mutex<()>,
    /// See [`Importer::pair_with_library`].
    pair: Mutex<()>,
}

static COUNTER: AtomicU32 = AtomicU32::new(0);

impl Importer {
    pub fn new(
        shortcuts_dir: impl Into<PathBuf>,
        journal_path: impl Into<PathBuf>,
    ) -> Result<Self> {
        let shortcuts_dir = shortcuts_dir.into();
        fs::create_dir_all(&shortcuts_dir).ctx(&shortcuts_dir)?;
        Ok(Self {
            shortcuts_dir,
            journal_path: journal_path.into(),
            lock: Mutex::new(()),
            pair: Mutex::new(()),
        })
    }

    pub fn shortcuts_dir(&self) -> &Path {
        &self.shortcuts_dir
    }

    fn lock(&self) -> MutexGuard<'_, ()> {
        // The journal on disk is complete even if a holder panicked.
        self.lock.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Hold this while a shortcut and its game are changed together, so nobody
    /// takes a shortcut whose game is about to be saved for one without a
    /// game. Always before the library's lock.
    pub fn pair_with_library(&self) -> MutexGuard<'_, ()> {
        self.pair.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn copy_path(&self) -> PathBuf {
        self.journal_path.with_extension("json.bak")
    }

    fn load(&self) -> Result<Journal> {
        Ok(read_journal(&self.journal_path)?.unwrap_or_default())
    }

    /// Writes the journal atomically (temp file + rename) and keeps the
    /// version it replaces.
    fn save(&self, journal: &Journal) -> Result<()> {
        let tmp = self.journal_path.with_extension("json.tmp");
        if let Some(parent) = self.journal_path.parent() {
            fs::create_dir_all(parent).ctx(parent)?;
        }
        write_synced(&tmp, &serde_json::to_vec_pretty(journal)?).ctx(&tmp)?;
        if self.journal_path.exists() {
            let copy = self.copy_path();
            fs::copy(&self.journal_path, &copy).ctx(&copy)?;
        }
        fs::rename(&tmp, &self.journal_path).ctx(&self.journal_path)?;
        Ok(())
    }

    /// Makes sure there is a readable journal. A damaged one is kept under
    /// another name.
    fn repair(&self) -> Result<Option<JournalDamage>> {
        match read_journal(&self.journal_path) {
            Ok(Some(_)) => return Ok(None),
            Ok(None) => {
                // Normal before the first import.
                if !self.copy_path().exists() && self.stored_files().is_empty() {
                    return Ok(None);
                }
                log::error!("Import-Journal fehlt");
            }
            Err(Error::Json(e)) => {
                log::error!("Import-Journal beschädigt: {e}");
                let name = format!("broken-{}.json", now());
                let aside = self.journal_path.with_extension(name);
                fs::rename(&self.journal_path, &aside).ctx(&self.journal_path)?;
            }
            Err(e) => return Err(e),
        }
        let (journal, damage) = match read_journal(&self.copy_path()) {
            Ok(Some(copy)) => (copy, JournalDamage::RestoredCopy),
            _ => (Journal::default(), JournalDamage::Lost),
        };
        self.save(&journal)?;
        Ok(Some(damage))
    }

    /// Shortcuts in the library folder.
    fn stored_files(&self) -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(&self.shortcuts_dir) else {
            return Vec::new();
        };
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && is_shortcut(p))
            .collect();
        files.sort();
        files
    }

    fn update_state(&self, id: &str, state: EntryState) -> Result<JournalEntry> {
        let mut journal = self.load()?;
        let entry = journal
            .entries
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or_else(|| Error::NotFound(no_entry(id)))?;
        entry.state = state;
        let entry = entry.clone();
        self.save(&journal)?;
        Ok(entry)
    }

    pub fn entries(&self) -> Result<Vec<JournalEntry>> {
        let _lock = self.lock();
        Ok(self.load()?.entries)
    }

    pub fn entry(&self, id: &str) -> Result<JournalEntry> {
        let _lock = self.lock();
        self.find(id)
    }

    fn find(&self, id: &str) -> Result<JournalEntry> {
        self.load()?
            .entries
            .into_iter()
            .find(|e| e.id == id)
            .ok_or_else(|| Error::NotFound(no_entry(id)))
    }

    /// Moves one shortcut into the library folder.
    pub fn move_in(&self, src: &Path) -> Result<JournalEntry> {
        self.move_in_at(src, None)
    }

    /// Like [`Importer::move_in`], and remembers the icon's desktop position
    /// so a later restore can put it back on the same spot.
    pub fn move_in_at(
        &self,
        src: &Path,
        desktop_position: Option<IconPosition>,
    ) -> Result<JournalEntry> {
        let _lock = self.lock();
        let file_name = src
            .file_name()
            .ok_or_else(|| Error::Reason(msg!("Ungültiger Pfad: {path}", path = src.display())))?;
        let dest = unique_path(&self.shortcuts_dir, file_name.to_string_lossy().as_ref());
        copy_verified(src, &dest)?;

        let entry = JournalEntry {
            id: new_id(),
            original_path: src.to_string_lossy().into_owned(),
            stored_path: dest.to_string_lossy().into_owned(),
            moved_at: now(),
            state: EntryState::Pending,
            desktop_position,
            original_kept: false,
        };
        let mut journal = self.load()?;
        journal.entries.push(entry.clone());
        if let Err(e) = self.save(&journal) {
            let _ = fs::remove_file(&dest);
            return Err(e);
        }

        if let Err(e) = fs::remove_file(src) {
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                // No right to delete it (public desktop): keep the copy and
                // leave the original where it is.
                let mut journal = self.load()?;
                let stored = journal
                    .entries
                    .iter_mut()
                    .find(|x| x.id == entry.id)
                    .ok_or_else(|| Error::NotFound(no_entry(&entry.id)))?;
                stored.original_kept = true;
                stored.state = EntryState::Moved;
                let stored = stored.clone();
                self.save(&journal)?;
                return Ok(stored);
            }
            // Original could not be removed (e.g. locked): roll back.
            let _ = fs::remove_file(&dest);
            journal.entries.retain(|x| x.id != entry.id);
            let _ = self.save(&journal);
            return Err(Error::Io {
                path: src.to_path_buf(),
                source: e,
            });
        }
        self.update_state(&entry.id, EntryState::Moved)
    }

    /// Moves a shortcut back to where it came from. If a file with the same
    /// name exists there, a numbered name is used. Returns the restored path.
    pub fn restore(&self, id: &str) -> Result<PathBuf> {
        let _lock = self.lock();
        let entry = self.find(id)?;
        if entry.state == EntryState::Restored {
            return Ok(PathBuf::from(entry.original_path));
        }
        let original = PathBuf::from(&entry.original_path);
        if entry.original_kept && original.exists() {
            // The original never left: just drop our copy.
            let stored = PathBuf::from(&entry.stored_path);
            if stored.exists() {
                fs::remove_file(&stored).ctx(&stored)?;
            }
            self.update_state(id, EntryState::Restored)?;
            return Ok(original);
        }
        let dir = original.parent().map(Path::to_path_buf).ok_or_else(|| {
            Error::Reason(msg!("Ungültiger Pfad: {path}", path = entry.original_path))
        })?;
        fs::create_dir_all(&dir).ctx(&dir)?;
        let name = original
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let dest = unique_path(&dir, &name);
        let stored = PathBuf::from(&entry.stored_path);
        copy_verified(&stored, &dest)?;
        fs::remove_file(&stored).ctx(&stored)?;
        self.update_state(id, EntryState::Restored)?;
        Ok(dest)
    }

    /// Marks an entry as done whose shortcut is lost. Fine if it is unknown.
    pub fn close(&self, id: &str) -> Result<()> {
        let _lock = self.lock();
        match self.update_state(id, EntryState::Restored) {
            Err(Error::NotFound(_)) => Ok(()),
            other => other.map(|_| ()),
        }
    }

    /// Repairs a damaged journal and entries left `pending` by a crash.
    pub fn recover(&self) -> Result<RecoveryReport> {
        let _lock = self.lock();
        let mut report = RecoveryReport {
            damage: self.repair()?,
            ..Default::default()
        };
        let mut journal = self.load()?;
        let mut changed = false;
        journal.entries.retain_mut(|e| {
            if e.state != EntryState::Pending {
                return true;
            }
            changed = true;
            let original = Path::new(&e.original_path);
            let stored = Path::new(&e.stored_path);
            if original.exists() {
                // The original was not deleted: undo the copy.
                let _ = fs::remove_file(stored);
                report.rolled_back.push(e.id.clone());
                false
            } else if stored.exists() {
                e.state = EntryState::Moved;
                report.completed.push(e.id.clone());
                true
            } else {
                false
            }
        });
        if changed {
            self.save(&journal)?;
        }
        Ok(report)
    }

    /// Adds entries for stored shortcuts the journal does not know, so they
    /// can be put back: with what the library knows about them, or else with
    /// `desktop` as the place they came from. Returns how many it added.
    pub fn rebuild(&self, games: &[Game], desktop: Option<&Path>) -> Result<usize> {
        let _lock = self.lock();
        let mut journal = self.load()?;
        let known: HashSet<String> = journal
            .entries
            .iter()
            .filter(|e| e.state != EntryState::Restored)
            .map(|e| path_key(&e.stored_path))
            .collect();
        let ids: HashSet<String> = journal.entries.iter().map(|e| e.id.clone()).collect();
        let mut lost: Vec<&Game> = games
            .iter()
            .filter(|g| g.journal_id.as_ref().is_some_and(|id| !ids.contains(id)))
            .collect();
        let mut added = 0;
        for file in self.stored_files() {
            let path = file.to_string_lossy().into_owned();
            if known.contains(&path_key(&path)) {
                continue;
            }
            // Launcher games only remember where their shortcut came from.
            let name = file_name_of(&path);
            let owner = lost
                .iter()
                .position(|g| path_key(&g.shortcut_path) == path_key(&path))
                .or_else(|| {
                    lost.iter().position(|g| {
                        let from = g.original_path.as_deref().map(file_name_of);
                        g.shortcut_path.is_empty()
                            && from.is_some_and(|f| f.eq_ignore_ascii_case(name))
                    })
                })
                .map(|i| lost.remove(i));
            let from_desktop = || desktop.map(|d| d.join(name).to_string_lossy().into_owned());
            let Some(original_path) = owner
                .and_then(|g| g.original_path.clone())
                .or_else(from_desktop)
            else {
                continue;
            };
            let original = Path::new(&original_path);
            let same = original.exists() && same_content(original, &file);
            if owner.is_none() && same {
                // A copy left by a crash before the original was deleted.
                continue;
            }
            journal.entries.push(JournalEntry {
                id: owner
                    .and_then(|g| g.journal_id.clone())
                    .unwrap_or_else(new_id),
                original_path,
                stored_path: path,
                moved_at: now(),
                state: EntryState::Moved,
                desktop_position: None,
                original_kept: same,
            });
            added += 1;
        }
        if added > 0 {
            self.save(&journal)?;
        }
        Ok(added)
    }
}

/// `None` if there is no such file.
fn read_journal(path: &Path) -> Result<Option<Journal>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).ctx(path),
    }
}

/// Writes a file and waits until it is on the disk.
fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn is_shortcut(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["lnk", "url", "exe"].contains(&e.to_ascii_lowercase().as_str()))
}

fn path_key(path: &str) -> String {
    path.replace('/', "\\").to_lowercase()
}

fn same_content(a: &Path, b: &Path) -> bool {
    matches!((fs::read(a), fs::read(b)), (Ok(a), Ok(b)) if a == b)
}

fn new_id() -> String {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{nanos:x}-{n:x}")
}

/// `dir/name`, or `dir/name (2).ext`, `dir/name (3).ext`, ... if taken.
pub fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let p = Path::new(name);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (2..)
        .map(|i| dir.join(format!("{stem} ({i}){ext}")))
        .find(|c| !c.exists())
        .expect("infinite iterator")
}

fn copy_verified(src: &Path, dest: &Path) -> Result<()> {
    let original = fs::read(src).ctx(src)?;
    // Fails if the name was taken meanwhile, instead of overwriting the file.
    let mut file = fs::File::create_new(dest).ctx(dest)?;
    let written = file.write_all(&original).and_then(|_| file.sync_all());
    drop(file);
    if let Err(e) = written {
        let _ = fs::remove_file(dest);
        return Err(e).ctx(dest);
    }
    let copy = fs::read(dest).ctx(dest)?;
    if copy != original {
        let _ = fs::remove_file(dest);
        return Err(Error::Reason(msg!(
            "Die Kopie von {path} ist nicht identisch mit dem Original",
            path = src.display()
        )));
    }
    Ok(())
}

fn no_entry(id: &str) -> Message {
    msg!("Der Import-Eintrag dieser Verknüpfung fehlt").detail(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, PathBuf, Importer) {
        let tmp = tempfile::tempdir().unwrap();
        let desktop = tmp.path().join("Desktop");
        fs::create_dir_all(&desktop).unwrap();
        let imp = Importer::new(
            tmp.path().join("lib/Shortcuts"),
            tmp.path().join("lib/journal.json"),
        )
        .unwrap();
        (tmp, desktop, imp)
    }

    #[test]
    fn moves_and_restores() {
        let (_tmp, desktop, imp) = setup();
        let src = desktop.join("Elden Ring.url");
        fs::write(&src, b"[InternetShortcut]\nURL=steam://rungameid/1245620\n").unwrap();

        let entry = imp.move_in(&src).unwrap();
        assert!(!src.exists());
        assert_eq!(entry.state, EntryState::Moved);
        assert_eq!(
            fs::read(&entry.stored_path).unwrap(),
            b"[InternetShortcut]\nURL=steam://rungameid/1245620\n"
        );

        let back = imp.restore(&entry.id).unwrap();
        assert_eq!(back, src);
        assert!(src.exists());
        assert!(!Path::new(&entry.stored_path).exists());
        assert_eq!(imp.entry(&entry.id).unwrap().state, EntryState::Restored);
    }

    #[test]
    fn handles_name_clashes() {
        let (_tmp, desktop, imp) = setup();
        let a = desktop.join("Game.lnk");
        fs::write(&a, b"one").unwrap();
        let e1 = imp.move_in(&a).unwrap();
        fs::write(&a, b"two").unwrap();
        let e2 = imp.move_in(&a).unwrap();
        assert_ne!(e1.stored_path, e2.stored_path);
        assert!(e2.stored_path.ends_with("Game (2).lnk"));

        // A new file with the same name appeared on the desktop meanwhile.
        fs::write(&a, b"three").unwrap();
        let restored = imp.restore(&e1.id).unwrap();
        assert!(restored.ends_with("Game (2).lnk"));
        assert_eq!(fs::read(&a).unwrap(), b"three");
        assert_eq!(fs::read(&restored).unwrap(), b"one");
    }

    #[test]
    fn recovers_pending_entries() {
        let (_tmp, desktop, imp) = setup();
        // Simulate a crash after the copy and journal write, before the delete.
        let src = desktop.join("A.url");
        fs::write(&src, b"a").unwrap();
        let stored = imp.shortcuts_dir().join("A.url");
        fs::write(&stored, b"a").unwrap();
        // ... and a crash after the delete, before marking as moved.
        let gone = desktop.join("B.url");
        let stored_b = imp.shortcuts_dir().join("B.url");
        fs::write(&stored_b, b"b").unwrap();
        let journal = Journal {
            entries: vec![
                JournalEntry {
                    id: "a".into(),
                    original_path: src.to_string_lossy().into(),
                    stored_path: stored.to_string_lossy().into(),
                    moved_at: 0,
                    state: EntryState::Pending,
                    desktop_position: None,
                    original_kept: false,
                },
                JournalEntry {
                    id: "b".into(),
                    original_path: gone.to_string_lossy().into(),
                    stored_path: stored_b.to_string_lossy().into(),
                    moved_at: 0,
                    state: EntryState::Pending,
                    desktop_position: None,
                    original_kept: false,
                },
            ],
        };
        imp.save(&journal).unwrap();

        let report = imp.recover().unwrap();
        assert_eq!(report.rolled_back, vec!["a".to_string()]);
        assert_eq!(report.completed, vec!["b".to_string()]);
        assert!(src.exists() && !stored.exists());
        assert_eq!(imp.entries().unwrap().len(), 1);
        assert_eq!(imp.entry("b").unwrap().state, EntryState::Moved);
    }

    #[test]
    fn keeps_desktop_position() {
        let (_tmp, desktop, imp) = setup();
        let src = desktop.join("Game.lnk");
        fs::write(&src, b"x").unwrap();
        let pos = IconPosition { x: 120, y: 340 };
        let e = imp.move_in_at(&src, Some(pos)).unwrap();
        assert_eq!(imp.entry(&e.id).unwrap().desktop_position, Some(pos));
        imp.restore(&e.id).unwrap();
        assert_eq!(imp.entry(&e.id).unwrap().desktop_position, Some(pos));
    }

    #[test]
    fn reads_old_journal_without_position() {
        let json = r#"{"id":"a","originalPath":"C:/a.lnk","storedPath":"D:/a.lnk","movedAt":1,"state":"moved"}"#;
        let e: JournalEntry = serde_json::from_str(json).unwrap();
        assert_eq!(e.desktop_position, None);
    }

    #[test]
    fn restoring_a_kept_original_only_drops_the_copy() {
        let (_tmp, desktop, imp) = setup();
        let src = desktop.join("Valorant.lnk");
        fs::write(&src, b"v").unwrap();
        let e = imp.move_in(&src).unwrap();
        // Simulate an import from the public desktop: the original stayed.
        fs::write(&src, b"v").unwrap();
        let mut journal = imp.load().unwrap();
        journal.entries[0].original_kept = true;
        imp.save(&journal).unwrap();

        let restored = imp.restore(&e.id).unwrap();
        assert_eq!(restored, src);
        assert!(src.exists());
        assert!(!Path::new(&e.stored_path).exists());
        assert!(imp.shortcuts_dir().read_dir().unwrap().next().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn keeps_original_without_delete_rights() {
        use std::os::unix::fs::PermissionsExt;
        let (_tmp, desktop, imp) = setup();
        let public = desktop.join("public");
        fs::create_dir(&public).unwrap();
        let src = public.join("Diablo IV.lnk");
        fs::write(&src, b"d4").unwrap();
        fs::set_permissions(&public, fs::Permissions::from_mode(0o555)).unwrap();
        // Superusers ignore the permission bits; nothing to test then.
        let enforced = fs::write(public.join("probe"), b"").is_err();
        let result = imp.move_in(&src);
        fs::set_permissions(&public, fs::Permissions::from_mode(0o755)).unwrap();
        if !enforced {
            return;
        }
        let e = result.unwrap();
        assert!(e.original_kept);
        assert_eq!(e.state, EntryState::Moved);
        assert!(src.exists() && Path::new(&e.stored_path).exists());
    }

    #[test]
    fn missing_source_fails_cleanly() {
        let (_tmp, desktop, imp) = setup();
        assert!(imp.move_in(&desktop.join("nope.lnk")).is_err());
        assert!(imp.entries().unwrap().is_empty());
    }

    fn put(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, name).unwrap();
        path
    }

    #[test]
    fn parallel_changes_lose_nothing() {
        let (_tmp, desktop, imp) = setup();
        // The same names twice, so the threads also compete for free names.
        let dirs = ["a", "b"].map(|d| desktop.join(d));
        for d in &dirs {
            fs::create_dir(d).unwrap();
            (0..40).for_each(|i| drop(put(d, &format!("{i}.url"))));
        }
        std::thread::scope(|s| {
            for d in &dirs {
                let imp = &imp;
                s.spawn(move || {
                    for i in 0..40 {
                        let e = imp.move_in(&d.join(format!("{i}.url"))).unwrap();
                        if i % 4 == 0 {
                            imp.restore(&e.id).unwrap();
                        }
                    }
                });
            }
        });
        let entries = imp.entries().unwrap();
        assert_eq!(entries.len(), 80);
        let moved: Vec<_> = entries
            .iter()
            .filter(|e| e.state == EntryState::Moved)
            .collect();
        assert_eq!(moved.len(), 60);
        assert!(moved.iter().all(|e| Path::new(&e.stored_path).exists()));
        assert_eq!(imp.stored_files().len(), 60);
    }

    #[test]
    fn a_damaged_journal_falls_back_to_the_copy() {
        for garbage in [&b""[..], b"{\"entries\": [{\"id\"", &[0; 64]] {
            let (tmp, desktop, imp) = setup();
            let e = imp.move_in(&put(&desktop, "A.url")).unwrap();
            fs::write(&imp.journal_path, garbage).unwrap();

            let report = imp.recover().unwrap();
            assert_eq!(report.damage, Some(JournalDamage::RestoredCopy));
            // The copy is from just before the move was finished.
            assert_eq!(report.completed, vec![e.id.clone()]);
            assert_eq!(imp.entry(&e.id).unwrap().state, EntryState::Moved);
            assert_eq!(imp.recover().unwrap(), RecoveryReport::default());
            let kept = fs::read_dir(tmp.path().join("lib"))
                .unwrap()
                .flatten()
                .find(|f| f.file_name().to_string_lossy().contains("broken"))
                .unwrap();
            assert_eq!(fs::read(kept.path()).unwrap(), garbage);
        }
    }

    #[test]
    fn a_missing_journal_is_only_damage_if_there_was_one() {
        let (_tmp, desktop, imp) = setup();
        assert_eq!(imp.recover().unwrap().damage, None);
        imp.move_in(&put(&desktop, "A.url")).unwrap();
        fs::remove_file(&imp.journal_path).unwrap();
        let damage = imp.recover().unwrap().damage;
        assert_eq!(damage, Some(JournalDamage::RestoredCopy));
    }

    #[test]
    fn rebuilds_a_lost_journal() {
        use crate::library::Library;
        use crate::model::{GameSource, NewGame};
        let (_tmp, desktop, imp) = setup();
        let lib = Library::open_in_memory().unwrap();
        let game = imp.move_in(&put(&desktop, "Desktop.url")).unwrap();
        let tidied = imp.move_in(&put(&desktop, "Launcher.url")).unwrap();
        imp.move_in(&put(&desktop, "Orphan.url")).unwrap();
        // The app died before this original was deleted.
        fs::copy(
            put(&desktop, "Copy.url"),
            imp.shortcuts_dir().join("Copy.url"),
        )
        .unwrap();
        lib.add_game(&NewGame {
            name: "Desktop".into(),
            shortcut_path: game.stored_path.clone(),
            original_path: Some(game.original_path.clone()),
            journal_id: Some(game.id.clone()),
            ..Default::default()
        })
        .unwrap();
        let g = lib
            .add_game(&NewGame {
                name: "Launcher".into(),
                source: GameSource::Connector,
                ..Default::default()
            })
            .unwrap();
        lib.set_desktop_shortcut(g.id, Some(&tidied.id), Some(&tidied.original_path))
            .unwrap();
        fs::write(&imp.journal_path, b"").unwrap();
        fs::write(imp.copy_path(), b"").unwrap();
        assert_eq!(imp.recover().unwrap().damage, Some(JournalDamage::Lost));

        let games = lib.games().unwrap();
        assert_eq!(imp.rebuild(&games, Some(&desktop)).unwrap(), 3);
        assert_eq!(imp.rebuild(&games, Some(&desktop)).unwrap(), 0);
        for e in imp.entries().unwrap() {
            imp.restore(&e.id).unwrap();
        }
        assert_eq!(
            imp.entry(&game.id).unwrap().original_path,
            game.original_path
        );
        assert!(imp.entry(&tidied.id).is_ok());
        for name in ["Desktop.url", "Launcher.url", "Orphan.url"] {
            assert!(desktop.join(name).exists(), "{name}");
        }
        assert!(!desktop.join("Copy (2).url").exists());
    }
}
