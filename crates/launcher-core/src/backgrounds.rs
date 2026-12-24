//! Pictures and videos behind boards, copied into the app's own folder so a
//! board keeps them even if the original moves.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

use crate::artwork::image_extension;
use crate::backup::{Backups, open_read_only, set_aside_files};
use crate::boards::{BACKGROUND_EXTENSIONS, BoardLayout};
use crate::error::{Error, IoContext, Result};
use crate::library::Library;
use crate::msg;
use crate::util::file_name_of;

const MAX_BYTES: u64 = 500 * 1024 * 1024;
/// Files copied this recently may belong to a board still being edited.
const EDITING: Duration = Duration::from_secs(3600);
/// How long a library that was set aside still counts, in seconds.
const SET_ASIDE_COUNTS: i64 = 90 * 86_400;

/// Copies a picture or video into `dir` and returns the copy's path. It is
/// only kept once a board using it is saved.
pub fn import(dir: &Path, src: &Path) -> Result<PathBuf> {
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !BACKGROUND_EXTENSIONS.contains(&ext.as_str()) || !holds(src, &ext)? {
        return Err(Error::Reason(msg!(
            "Bitte ein Bild (JPG, PNG, WEBP, GIF) oder Video (MP4, WEBM) wählen"
        )));
    }
    if fs::metadata(src).ctx(src)?.len() > MAX_BYTES {
        return Err(Error::Reason(msg!("Die Datei ist größer als 500 MB")));
    }
    fs::create_dir_all(dir).ctx(dir)?;
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let dest = dir.join(format!("{millis}.{ext}"));
    fs::copy(src, &dest).ctx(&dest)?;
    Ok(dest)
}

/// Whether a file's content is what its extension says: a picture or a video.
fn holds(src: &Path, ext: &str) -> Result<bool> {
    let mut start = Vec::new();
    let file = fs::File::open(src).ctx(src)?;
    file.take(64).read_to_end(&mut start).ctx(src)?;
    Ok(match ext {
        "mp4" => start.get(4..8) == Some(b"ftyp"),
        "webm" => start.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]),
        _ => image_extension(&start).is_ok(),
    })
}

/// Background files that no board of `lib` uses, apart from recent ones.
pub fn unused(dir: &Path, lib: &Library) -> Result<Vec<PathBuf>> {
    let used = used_by(lib.conn())?;
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(Vec::new());
    };
    Ok(entries
        .flatten()
        .filter(|e| !used.contains(&e.file_name()))
        .filter(|e| {
            let changed = e.metadata().and_then(|m| m.modified());
            let age = changed.ok().and_then(|t| t.elapsed().ok());
            age.is_some_and(|a| a > EDITING)
        })
        .map(|e| e.path())
        .collect())
}

/// Deletes those of the `unused` files that no backup needs either, nor a
/// library that was set aside a while ago. Leaves all of them if a backup
/// can't be read. Opens every backup, so not for the main thread.
pub fn prune(unused: Vec<PathBuf>, backups: &Backups, library: &Path, now: i64) -> Result<()> {
    if unused.is_empty() {
        return Ok(());
    }
    let mut needed = HashSet::new();
    for path in backups.files() {
        needed.extend(used_by(&open_read_only(&path)?)?);
    }
    for (path, at) in set_aside_files(library) {
        // One that can't be read can't be brought back either.
        if now - at < SET_ASIDE_COUNTS
            && let Ok(names) = open_read_only(&path).and_then(|c| used_by(&c))
        {
            needed.extend(names);
        }
    }
    for path in unused {
        if !path.file_name().is_some_and(|n| needed.contains(n)) {
            let _ = fs::remove_file(&path);
        }
    }
    Ok(())
}

/// Names of the files the boards in a database use.
fn used_by(conn: &Connection) -> Result<HashSet<OsString>> {
    // Backups from before there were boards.
    let boards: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name = 'boards')",
        [],
        |r| r.get(0),
    )?;
    if !boards {
        return Ok(HashSet::new());
    }
    let mut stmt = conn.prepare("SELECT layout FROM boards")?;
    let layouts: Vec<String> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(layouts
        .iter()
        .filter_map(|l| serde_json::from_str::<BoardLayout>(l).ok()?.background)
        .filter(|b| b.kind != "preset")
        .map(|b| file_name_of(&b.value).into())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::{Reason, set_aside};
    use crate::boards::BoardBackground;

    #[test]
    fn takes_only_pictures_and_videos() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("backgrounds");
        let import = |name: &str, bytes: &[u8]| {
            let src = tmp.path().join(name);
            fs::write(&src, bytes).unwrap();
            import(&dir, &src).is_ok()
        };
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
        assert!(import("a.png", png));
        // Browsers go by the content as well.
        assert!(import("b.jpg", png));
        assert!(import("c.mp4", b"\0\0\0\x20ftypisom"));
        assert!(import("d.webm", &[0x1A, 0x45, 0xDF, 0xA3, 1]));
        assert!(!import("e.png", b"MZ\x90\0"));
        assert!(!import("f.mp4", png));
        assert!(!import("g.exe", png));
        assert!(!import("h.png", b""));
    }

    #[test]
    fn keeps_what_a_backup_still_needs() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("backgrounds");
        let db = tmp.path().join("library.db");
        let backups = Backups::new(tmp.path().join("backups"));
        fs::create_dir(&dir).unwrap();
        let old = SystemTime::now() - Duration::from_secs(7200);
        for name in ["backup.png", "aside.png", "nobody.png", "new.png"] {
            let file = fs::File::create(dir.join(name)).unwrap();
            if name != "new.png" {
                file.set_modified(old).unwrap();
            }
        }
        let with_board = |lib: &Library, file: &str| {
            let mut board = lib.create_board("Abend").unwrap();
            board.background = Some(BoardBackground {
                kind: "image".into(),
                value: dir.join(file).to_string_lossy().into_owned(),
                ..Default::default()
            });
            assert!(lib.save_board(&board).unwrap().background.is_some());
            board.id
        };
        let lib = Library::open(&db).unwrap();
        let id = with_board(&lib, "backup.png");
        backups.create(&lib, Reason::Manual, 1).unwrap();
        lib.delete_board(id).unwrap();
        with_board(&lib, "aside.png");
        drop(lib);
        set_aside(&db, 1000).unwrap();

        // Started empty, then a board is saved.
        let lib = Library::open(&db).unwrap();
        lib.create_board("Neu").unwrap();
        let there = || {
            let mut names: Vec<_> = fs::read_dir(&dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        };
        prune(unused(&dir, &lib).unwrap(), &backups, &db, 2000).unwrap();
        assert_eq!(there(), ["aside.png", "backup.png", "new.png"]);
        // Much later, and with the backup gone.
        for path in backups.files() {
            fs::remove_file(path).unwrap();
        }
        let later = 2000 + SET_ASIDE_COUNTS;
        prune(unused(&dir, &lib).unwrap(), &backups, &db, later).unwrap();
        assert_eq!(there(), ["new.png"]);
    }
}
