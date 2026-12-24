//! How much space games take. Only file sizes are read, never contents, and
//! nothing is deleted.

use std::path::{Path, PathBuf};

use rusqlite::params;
use serde::Serialize;

use crate::error::Result;
use crate::library::Library;
use crate::locate::vdf_values;
use crate::model::Game;
use crate::util::path_starts_with;

/// Sizes older than this are determined again.
pub const REFRESH_AFTER: i64 = 7 * 86_400;
/// `keep_going` is asked after this many files.
const STEP: u32 = 500;

/// Games in folders below these names have their files further up.
const EXE_FOLDERS: [&str; 7] = ["binaries", "bin", "win64", "win32", "x64", "x86", "bin64"];

/// A game whose size is unknown or out of date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueSize {
    pub game_id: i64,
    pub install_dir: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drive {
    /// Where it is mounted, e.g. `C:\`.
    pub name: String,
    pub total: u64,
    pub free: u64,
    /// Space of the games on it; a shared folder counts once.
    pub games: u64,
}

impl Library {
    /// Installed games whose size should be determined, unknown ones first.
    pub fn sizes_due(&self, now: i64) -> Result<Vec<DueSize>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, install_dir FROM games \
             WHERE installed AND away_since IS NULL AND COALESCE(install_dir, '') <> '' \
               AND (size_checked_at IS NULL OR size_checked_at <= ?1 OR size_checked_at > ?2) \
             ORDER BY size_checked_at IS NOT NULL, size_checked_at, id",
        )?;
        let rows = stmt
            .query_map(params![now - REFRESH_AFTER, now + 86_400], |r| {
                Ok(DueSize {
                    game_id: r.get(0)?,
                    install_dir: r.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Stores a result, unless the game moved or went away meanwhile.
    pub fn save_size(&self, of: &DueSize, bytes: Option<u64>, now: i64) -> Result<()> {
        self.conn().execute(
            "UPDATE games SET size_bytes = ?1, size_checked_at = ?2 WHERE id = ?3 AND install_dir = ?4",
            params![bytes.map(|b| b as i64), now, of.game_id, of.install_dir],
        )?;
        Ok(())
    }

    /// Makes all sizes due. The old ones stay visible until then.
    pub fn recheck_sizes(&self) -> Result<()> {
        self.conn()
            .execute("UPDATE games SET size_checked_at = NULL", [])?;
        Ok(())
    }
}

/// Size of an installed game: what the launcher says, else the sum of its
/// files. `None` if the folder is gone or not one a game has for itself.
pub fn game_size(install_dir: &str, keep_going: &mut dyn FnMut()) -> Option<u64> {
    let dir = game_root(install_dir);
    if is_shared(&dir) || !Path::new(&dir).is_dir() {
        return None;
    }
    steam_size(Path::new(&dir)).or_else(|| folder_size(Path::new(&dir), keep_going))
}

/// The folder of a game whose exe lies in e.g. `Binaries\Win64`.
fn game_root(dir: &str) -> String {
    let mut dir = dir.trim_end_matches(['\\', '/']);
    while let Some(i) = dir.rfind(['\\', '/']) {
        let name = &dir[i + 1..];
        let up = &dir[..i];
        if !EXE_FOLDERS.iter().any(|f| name.eq_ignore_ascii_case(f)) || is_shared(up) {
            break;
        }
        dir = up;
    }
    dir.to_string()
}

/// Drives, Windows itself, "Program Files", the user's folders: a shortcut may
/// point there, but it is not the size of a game.
fn is_shared(dir: &str) -> bool {
    let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let user = dirs::home_dir().map(|p| p.to_string_lossy().into_owned());
    let shared = ["ProgramFiles", "ProgramFiles(x86)", "ProgramData", "PUBLIC"]
        .into_iter()
        .filter_map(var)
        .chain(
            [
                dirs::desktop_dir(),
                dirs::download_dir(),
                dirs::data_dir(),
                dirs::data_local_dir(),
                dirs::document_dir(),
            ]
            .into_iter()
            .flatten()
            .map(|p| p.to_string_lossy().into_owned()),
        )
        .chain(user);
    is_shared_among(dir, shared, var("SystemRoot").as_deref())
}

fn is_shared_among(
    dir: &str,
    shared: impl IntoIterator<Item = String>,
    windows: Option<&str>,
) -> bool {
    let trimmed = dir.trim_end_matches(['\\', '/']);
    trimmed.is_empty()
        || trimmed.ends_with(':')
        || windows.is_some_and(|w| path_starts_with(dir, w))
        // The folder itself or one above it.
        || shared.into_iter().any(|s| path_starts_with(&s, dir))
}

/// `SizeOnDisk` from the manifest of a game in `steamapps/common/<dir>`.
fn steam_size(dir: &Path) -> Option<u64> {
    let common = dir.parent()?;
    let is_common = common.file_name()?.eq_ignore_ascii_case("common");
    let steamapps = common.parent().filter(|_| is_common)?;
    let name = dir.file_name()?.to_string_lossy();
    for entry in std::fs::read_dir(steamapps).ok()?.flatten() {
        let file = entry.file_name().to_string_lossy().to_lowercase();
        if !file.starts_with("appmanifest_") || !file.ends_with(".acf") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        let first = |key: &str| vdf_values(&text, key).into_iter().next();
        if first("installdir").is_some_and(|d| d.eq_ignore_ascii_case(&name)) {
            // Zero while Steam is still at it: count the files then.
            return first("SizeOnDisk")?.parse().ok().filter(|b| *b > 0);
        }
    }
    None
}

/// Adds up the files below `dir`. Links and junctions are not followed, and
/// folders that can't be read are left out.
pub fn folder_size(dir: &Path, keep_going: &mut dyn FnMut()) -> Option<u64> {
    let mut total = 0;
    let mut seen = 0;
    let mut open = vec![std::fs::read_dir(dir).ok()?];
    while let Some(entries) = open.pop() {
        let mut below: Vec<PathBuf> = Vec::new();
        for entry in entries.flatten() {
            // On Windows both come with the listing, without opening the file.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                below.push(entry.path());
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
            seen += 1;
            if seen % STEP == 0 {
                keep_going();
            }
        }
        open.extend(below.iter().filter_map(|d| std::fs::read_dir(d).ok()));
    }
    Some(total)
}

/// Free and used space of all local drives, with the share of the games.
pub fn drives(games: &[Game]) -> Vec<Drive> {
    let disks = match sysinfo::Disks::new_with_refreshed_list_specifics(
        sysinfo::DiskRefreshKind::nothing().with_storage(),
    ) {
        Ok(disks) => disks,
        Err(e) => {
            log::warn!("Laufwerke sind nicht lesbar: {e}");
            return Vec::new();
        }
    };
    let disks = disks.iter().map(|d| Drive {
        name: d.mount_point().to_string_lossy().into_owned(),
        total: d.total_space(),
        free: d.available_space(),
        games: 0,
    });
    assign(games, disks.filter(|d| d.total > 0).collect())
}

fn assign(games: &[Game], mut drives: Vec<Drive>) -> Vec<Drive> {
    let mut dirs: Vec<(String, u64)> = games
        .iter()
        .filter(|g| g.installed)
        .filter_map(|g| Some((game_root(g.install_dir.as_deref()?), g.size_bytes? as u64)))
        .collect();
    // Outer folders first: what lies inside them is in their size already.
    dirs.sort_by_key(|(d, size)| (d.len(), std::cmp::Reverse(*size)));
    let mut counted: Vec<String> = Vec::new();
    for (dir, size) in dirs {
        if counted.iter().any(|c| path_starts_with(&dir, c)) {
            continue;
        }
        // The most specific one, for drives mounted in a folder.
        let drive = drives
            .iter_mut()
            .filter(|d| d.name == "/" || path_starts_with(&dir, &d.name))
            .max_by_key(|d| d.name.len());
        if let Some(drive) = drive {
            drive.games += size;
        }
        counted.push(dir);
    }
    drives.sort_by(|a, b| a.name.cmp(&b.name));
    drives.dedup_by(|a, b| a.name == b.name);
    drives
}

/// Lets the current thread work with low priority for processor and disk.
pub fn work_in_background() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
        };
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{GamePatch, NewGame};

    fn add(lib: &Library, name: &str, dir: Option<&str>) -> i64 {
        let game = NewGame {
            name: name.into(),
            install_dir: dir.map(str::to_string),
            ..Default::default()
        };
        lib.add_game(&game).unwrap().id
    }

    fn write(path: PathBuf, bytes: usize) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, vec![0; bytes]).unwrap();
    }

    #[test]
    fn adds_up_files_without_following_links() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path().join("Spiel");
        write(game.join("a.bin"), 1000);
        write(game.join("data/tief/b.bin"), 234);
        write(tmp.path().join("Mods/riesig.bin"), 50_000);
        #[cfg(unix)]
        std::os::unix::fs::symlink(tmp.path().join("Mods"), game.join("mods")).unwrap();
        #[cfg(windows)]
        {
            // A junction, which needs no special rights.
            let made = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(game.join("mods"))
                .arg(tmp.path().join("Mods"))
                .output()
                .unwrap();
            assert!(made.status.success());
        }
        assert_eq!(folder_size(&game, &mut || ()), Some(1234));
        assert_eq!(folder_size(&tmp.path().join("weg"), &mut || ()), None);

        for i in 0..1200 {
            write(game.join(format!("viele/{i}")), 1);
        }
        let mut asked = 0;
        assert_eq!(folder_size(&game, &mut || asked += 1), Some(2434));
        assert_eq!(asked, 2);
    }

    #[test]
    fn steam_names_the_size_itself() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path().join("steamapps/common/Hades II");
        write(game.join("x"), 10);
        let manifest = tmp.path().join("steamapps/appmanifest_1145350.acf");
        let size = |on_disk: &str| {
            let text = format!(
                "\"AppState\"\n{{\n\"appid\" \"1145350\"\n\"installdir\" \"Hades II\"\n\"SizeOnDisk\" \"{on_disk}\"\n}}"
            );
            std::fs::write(&manifest, text).unwrap();
            game_size(&game.to_string_lossy(), &mut || ())
        };
        assert_eq!(size("12000000000"), Some(12_000_000_000));
        assert_eq!(size("0"), Some(10));
    }

    #[test]
    fn goes_up_from_the_folder_of_the_exe() {
        assert_eq!(
            game_root(r"D:\Spiele\Satis\Binaries\Win64\"),
            r"D:\Spiele\Satis"
        );
        assert_eq!(game_root(r"D:\Spiele\Cabinet"), r"D:\Spiele\Cabinet");
        assert_eq!(game_root(r"D:\bin\x64"), r"D:\bin");
    }

    #[test]
    fn knows_folders_that_are_no_game() {
        let shared = |dir: &str| {
            let list = [r"C:\Program Files", r"C:\Users\Ali\Desktop"].map(String::from);
            is_shared_among(dir, list, Some(r"C:\Windows"))
        };
        for dir in [
            r"C:\",
            "C:",
            r"c:\windows\System32",
            r"C:\Program Files\",
            r"C:\Users\Ali",
            r"C:\Users",
        ] {
            assert!(shared(dir), "{dir}");
        }
        for dir in [
            r"C:\Program Files\Spiel",
            r"D:\Fortnite",
            r"C:\Users\Ali\Desktop\Spiel",
        ] {
            assert!(!shared(dir), "{dir}");
        }
    }

    #[test]
    fn sizes_are_due_once_a_week() {
        let lib = Library::open_in_memory().unwrap();
        let a = add(&lib, "A", Some(r"D:\A"));
        add(&lib, "Ohne Ordner", None);
        let gone = add(&lib, "Weg", Some(r"D:\Weg"));
        lib.set_installed(gone, false).unwrap();
        let due = lib.sizes_due(1000).unwrap();
        assert_eq!(due.iter().map(|d| d.game_id).collect::<Vec<_>>(), [a]);
        assert_eq!(lib.game(a).unwrap().size_bytes, None);

        lib.save_size(&due[0], Some(48 << 30), 1000).unwrap();
        assert_eq!(lib.game(a).unwrap().size_bytes, Some(48 << 30));
        assert!(lib.sizes_due(1000 + REFRESH_AFTER - 1).unwrap().is_empty());
        assert_eq!(lib.sizes_due(1000 + REFRESH_AFTER).unwrap().len(), 1);

        lib.recheck_sizes().unwrap();
        assert_eq!(lib.sizes_due(1001).unwrap().len(), 1);
        assert!(lib.game(a).unwrap().size_bytes.is_some());

        // Moved: the old size is void, and a late result does not count.
        let patch = GamePatch {
            install_dir: Some(Some(r"E:\A".into())),
            ..Default::default()
        };
        lib.update_game(a, &patch).unwrap();
        assert_eq!(lib.game(a).unwrap().size_bytes, None);
        lib.save_size(&due[0], Some(1), 1002).unwrap();
        assert_eq!(lib.game(a).unwrap().size_bytes, None);

        // Installed again: look right away.
        let now = lib.sizes_due(1003).unwrap();
        lib.save_size(&now[0], Some(5), 1003).unwrap();
        lib.set_installed(a, false).unwrap();
        lib.set_installed(a, true).unwrap();
        assert_eq!(lib.sizes_due(1004).unwrap().len(), 1);
    }

    #[test]
    fn shared_folders_count_once() {
        let lib = Library::open_in_memory().unwrap();
        for (name, dir, size, installed) in [
            ("CoD", r"D:\CoD", 200, true),
            ("Warzone", r"d:\cod\", 200, true),
            ("Kampagne", r"D:\CoD\sp", 50, true),
            ("Anderes", r"D:\CoD 2", 30, true),
            ("Auf C", r"C:\Games\X", 7, true),
            ("Weg", r"C:\Games\Y", 1000, false),
        ] {
            let id = add(&lib, name, Some(dir));
            let due = DueSize {
                game_id: id,
                install_dir: dir.into(),
            };
            lib.save_size(&due, Some(size), 1).unwrap();
            lib.set_installed(id, installed).unwrap();
        }
        let drive = |name: &str| Drive {
            name: name.into(),
            total: 1000,
            free: 100,
            games: 0,
        };
        let out = assign(&lib.games().unwrap(), vec![drive(r"D:\"), drive(r"C:\")]);
        let games: Vec<_> = out.iter().map(|d| (d.name.as_str(), d.games)).collect();
        assert_eq!(games, [(r"C:\", 7), (r"D:\", 230)]);
    }
}
