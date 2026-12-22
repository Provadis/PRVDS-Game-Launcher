//! Finds games in folders the user added, for installs no launcher knows
//! (any more) and for games without a launcher.
//!
//! The store is recognised by what its launcher leaves in a game's folder.
//! The user can correct it for a whole folder and for a single game.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::connectors::{
    InstalledGame, Launch, Scan, UninstallEntry, battlenet_games, drop_store_duplicates,
    ea_game_in, steam_library_games,
};
use crate::epic;
use crate::locate::riot_product_info;
use crate::model::Platform;
use crate::scanner::{ShortcutInfo, ShortcutKind, detect_platform, launcher_exe_platform};
use crate::util::{file_name_of, normalize_name, path_key, path_starts_with};

/// A folder to look for games in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameFolder {
    pub id: i64,
    pub path: String,
    /// Set by the user for everything in it. `None`: recognised per game.
    pub platform: Option<Platform>,
}

/// What the user corrected for one found game.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub platform: Option<Platform>,
    /// Program to start instead of the suggested way.
    pub exe: Option<String>,
}

/// Corrections by [`path_key`] of the game's folder.
pub type Choices = HashMap<String, Choice>;

/// A game found in a [`GameFolder`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderGame {
    /// As recognised, without any correction.
    pub detected: InstalledGame,
    /// Programs that could be the game, best guess first.
    pub exes: Vec<String>,
    /// Correction for the whole folder.
    pub folder_platform: Option<Platform>,
    pub choice: Choice,
}

impl FolderGame {
    pub fn dir(&self) -> &str {
        self.detected.install_dir.as_deref().unwrap_or_default()
    }

    /// Looks for the programs if that has not happened yet. Skipped while
    /// scanning for games that start through their store, as it takes time.
    pub fn list_exes(&mut self) {
        if self.exes.is_empty() {
            self.exes = find_exes(Path::new(self.dir()));
        }
    }

    /// The game with all corrections applied.
    pub fn resolve(&self) -> InstalledGame {
        let mut game = self.detected.clone();
        let platform = self
            .choice
            .platform
            .or(self.folder_platform)
            .unwrap_or(game.platform);
        let mut exe = self.choice.exe.clone();
        if platform != game.platform {
            // The id and the store link belong to the other store.
            game.platform = platform;
            game.platform_id.clear();
            if exe.is_none() && matches!(game.launch, Launch::Url { .. }) {
                exe = self.exes.first().cloned();
            }
        }
        if let Some(path) = exe {
            game.launch = Launch::Exe {
                path,
                args: String::new(),
            };
        }
        game
    }
}

/// Result of looking through one folder.
#[derive(Debug, Clone)]
pub struct FolderScan {
    pub folder: GameFolder,
    /// False if the folder can't be read, e.g. on an unplugged drive.
    pub available: bool,
    pub games: Vec<FolderGame>,
}

pub fn scan_folders(folders: &[GameFolder], choices: &Choices) -> Vec<FolderScan> {
    folders.iter().map(|f| scan_folder(f, choices)).collect()
}

pub fn scan_folder(folder: &GameFolder, choices: &Choices) -> FolderScan {
    let root = Path::new(&folder.path);
    let mut found = Vec::new();
    let available = std::fs::read_dir(root).is_ok();
    if available {
        visit(&library_root(root), 0, &mut found);
    }
    let games = found
        .into_iter()
        .map(|(detected, exes)| {
            let dir = detected.install_dir.as_deref().unwrap_or_default();
            let mut game = FolderGame {
                choice: choices.get(&path_key(dir)).cloned().unwrap_or_default(),
                folder_platform: folder.platform,
                exes,
                detected,
            };
            let platform = game.choice.platform.or(folder.platform);
            if platform.is_some_and(|p| p != game.detected.platform) {
                game.list_exes();
            }
            game
        })
        .collect();
    FolderScan {
        folder: folder.clone(),
        available,
        games,
    }
}

/// Adds the folders' games to what the launchers reported. A game its
/// launcher knows is kept as the launcher describes it.
pub fn merge(scan: &mut Scan, folders: &[FolderScan]) {
    let mut games = std::mem::take(&mut scan.games);
    for f in folders {
        if !f.available {
            scan.offline.push(f.folder.path.clone());
            continue;
        }
        scan.folders.push(f.folder.path.clone());
        for found in &f.games {
            let game = found.resolve();
            let known = games.iter().any(|g| {
                let same_id = !game.platform_id.is_empty()
                    && g.platform == game.platform
                    && g.platform_id.eq_ignore_ascii_case(&game.platform_id);
                same_id
                    || g.install_dir
                        .as_deref()
                        .is_some_and(|d| path_starts_with(d, found.dir()))
            });
            if !known {
                games.push(game);
            }
        }
    }
    games = drop_store_duplicates(games);
    games.sort_by_key(|g| g.name.to_lowercase());
    scan.games = games;
}

// ---- Walking a folder ---------------------------------------------------------

type Found = (InstalledGame, Vec<String>);

/// How deep folders of games may be nested: `D:\Games\GOG\<game>`.
const MAX_DEPTH: usize = 3;

/// Never searched when they turn up inside a folder.
const SYSTEM_DIRS: &[&str] = &[
    "windows",
    "windows.old",
    "users",
    "programdata",
    "program files",
    "program files (x86)",
    "system volume information",
    "recovery",
    "perflogs",
];

/// Folders that are part of a game rather than a game of their own.
const PART_DIRS: &[&str] = &[
    "app", "bin", "bin32", "bin64", "binaries", "build", "client", "content", "data", "engine",
    "files", "game", "launcher", "release", "retail", "system", "tools", "win32", "win64",
    "windows", "x64", "x86",
];

struct Listing {
    files: Vec<String>,
    dirs: Vec<PathBuf>,
}

impl Listing {
    fn read(dir: &Path) -> Option<Self> {
        let mut out = Self {
            files: Vec::new(),
            dirs: Vec::new(),
        };
        for entry in std::fs::read_dir(dir).ok()?.flatten() {
            let path = entry.path();
            // Follows links: people link games to other drives.
            if path.is_dir() {
                out.dirs.push(path);
            } else {
                out.files
                    .push(entry.file_name().to_string_lossy().into_owned());
            }
        }
        out.dirs.sort();
        Some(out)
    }

    fn has_file(&self, name: &str) -> bool {
        self.files.iter().any(|f| f.eq_ignore_ascii_case(name))
    }

    fn dir(&self, name: &str) -> Option<&PathBuf> {
        self.dirs.iter().find(|d| dir_name(d) == name)
    }

    fn has_game_exe(&self) -> bool {
        self.files.iter().any(|f| is_game_exe(f))
    }

    /// A program with its libraries or data next to it, not just some exe.
    fn looks_like_game(&self) -> bool {
        self.has_game_exe()
            && (self
                .files
                .iter()
                .any(|f| f.to_lowercase().ends_with(".dll"))
                || self.dirs.iter().any(|d| dir_name(d).ends_with("_data")))
    }

    fn is_store_launcher(&self) -> bool {
        self.files
            .iter()
            .any(|f| launcher_exe_platform(f).is_some())
    }
}

/// Lower case name of a folder.
fn dir_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// `...\steamapps` and `...\steamapps\common` stand for their Steam library.
fn library_root(path: &Path) -> PathBuf {
    let steamapps = if dir_name(path) == "common" {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    match steamapps.parent() {
        Some(library) if dir_name(steamapps) == "steamapps" => library.to_path_buf(),
        _ => path.to_path_buf(),
    }
}

fn visit(dir: &Path, depth: usize, out: &mut Vec<Found>) {
    let Some(list) = Listing::read(dir) else {
        return;
    };
    let steamapps = list.dir("steamapps");
    if let Some(s) = steamapps {
        let games = steam_library_games(s);
        out.extend(games.into_iter().map(|g| (from_folder(g), Vec::new())));
    }
    if let Some(found) = store_game(dir, &list) {
        out.push(found);
        return;
    }
    if list.is_store_launcher() {
        // Ubisoft Connect keeps games inside its own folder.
        if let Some(games) = list.dir("games").filter(|_| depth < MAX_DEPTH) {
            visit(games, depth + 1, out);
        }
        return;
    }
    if steamapps.is_none() && !holds_games(&list, depth) {
        out.extend(plain_game(dir));
        return;
    }
    for d in &list.dirs {
        let name = dir_name(d);
        if name != "steamapps"
            && !name.starts_with(['$', '.'])
            && !SYSTEM_DIRS.contains(&name.as_str())
        {
            visit(d, depth + 1, out);
        }
    }
}

/// Whether this is a folder of games rather than one game.
fn holds_games(list: &Listing, depth: usize) -> bool {
    if depth == 0 {
        // The folder the user picked: a single game only if it looks like one.
        return !list.looks_like_game()
            && (!list.has_game_exe() || list.dirs.iter().any(|d| !find_exes(d).is_empty()));
    }
    depth < MAX_DEPTH
        && !list.has_game_exe()
        && list.dirs.iter().any(|d| {
            Listing::read(d).is_some_and(|l| {
                l.dir("steamapps").is_some()
                    || store_game(d, &l).is_some()
                    || (l.looks_like_game() && !PART_DIRS.contains(&dir_name(d).as_str()))
            })
        })
}

fn from_folder(game: InstalledGame) -> InstalledGame {
    InstalledGame {
        from_folder: true,
        ..game
    }
}

fn exe_game(platform: Platform, dir: &Path, exe: &str) -> InstalledGame {
    InstalledGame {
        platform,
        platform_id: String::new(),
        name: file_name_of(&dir.to_string_lossy()).to_string(),
        install_dir: Some(dir.to_string_lossy().into_owned()),
        launch: Launch::Exe {
            path: exe.to_string(),
            args: String::new(),
        },
        // The folder is enough to spot the game, and exes are often stubs.
        process_exe: None,
        from_folder: true,
    }
}

/// A game some store's launcher left its traces in.
fn store_game(dir: &Path, list: &Listing) -> Option<Found> {
    let by_exe = |platform| {
        let exes = find_exes(dir);
        let game = exe_game(platform, dir, exes.first()?);
        Some((game, exes))
    };
    if let Some(store) = list.dir(".egstore") {
        return match epic::game_in(dir, store) {
            Some(g) => Some((from_folder(g), Vec::new())),
            None => by_exe(Platform::Epic),
        };
    }
    if list.dir("__installer").is_some()
        && let Some(g) = ea_game_in(dir, None)
    {
        return Some((from_folder(g), Vec::new()));
    }
    if list.has_file(".build.info") {
        let entry = UninstallEntry {
            name: file_name_of(&dir.to_string_lossy()).to_string(),
            publisher: "Blizzard Entertainment".into(),
            install_location: dir.to_string_lossy().into_owned(),
        };
        return match battlenet_games(&[entry]).pop() {
            Some(g) => Some((from_folder(g), Vec::new())),
            None => by_exe(Platform::Battlenet),
        };
    }
    if list.has_file("uplay_install.state") || list.has_file("uplay_install.manifest") {
        return by_exe(Platform::Ubisoft);
    }
    riot_game(dir).map(|g| (g, Vec::new()))
}

/// Riot games only start through the Riot Client next to them.
fn riot_game(dir: &Path) -> Option<InstalledGame> {
    let (product, name, process) = ["valorant", "league_of_legends"].iter().find_map(|p| {
        let (folder, process) = riot_product_info(p)?;
        (folder.to_lowercase() == dir_name(dir)).then_some((*p, folder, process))
    })?;
    let client = dir
        .parent()?
        .join("Riot Client")
        .join("RiotClientServices.exe");
    if !client.is_file() {
        return None;
    }
    Some(InstalledGame {
        platform_id: product.into(),
        name: name.into(),
        launch: Launch::Exe {
            path: client.to_string_lossy().into_owned(),
            args: format!("--launch-product={product} --launch-patchline=live"),
        },
        process_exe: Some(process.into()),
        ..exe_game(Platform::Riot, dir, "")
    })
}

/// A game without any store's traces.
fn plain_game(dir: &Path) -> Option<Found> {
    let exes = find_exes(dir);
    let best = exes.first()?;
    // Folders like `...\EA Games\` still hint at the store.
    let info = ShortcutInfo {
        target: Some(best.clone()),
        ..Default::default()
    };
    let (platform, _) = detect_platform(ShortcutKind::Exe, &info);
    Some((exe_game(platform, dir, best), exes))
}

// ---- Choosing the program -----------------------------------------------------

const MAX_EXE_DEPTH: usize = 5;
/// Entries looked at per game, so huge folders don't stall the scan.
const MAX_ENTRIES: usize = 5000;
const MAX_EXES: usize = 25;

/// Parts of names of programs that come with a game but are not the game.
const HELPER_EXES: &[&str] = &[
    "unins",
    "setup",
    "install",
    "redist",
    "dotnet",
    "crash",
    "bugreport",
    "errorreport",
    "helper",
    "prereq",
    "subprocess",
    "touchup",
    "cleanup",
    "updater",
    "anticheat",
    "battleye",
    "beservice",
];

const HELPER_DIRS: &[&str] = &[
    "__installer",
    "_commonredist",
    "commonredist",
    "directx",
    "directxredist",
    "dotnet",
    "easyanticheat",
    "battleye",
    "prerequisites",
    "redist",
    "redistributables",
    "support",
    "vcredist",
];

fn is_game_exe(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".exe")
        && launcher_exe_platform(&lower).is_none()
        && !HELPER_EXES.iter().any(|h| lower.contains(h))
}

/// Programs below `dir` that could be the game, best guess first. Empty for
/// the folder of a store launcher.
pub fn find_exes(dir: &Path) -> Vec<String> {
    let mut found: Vec<(i64, String)> = Vec::new();
    let mut level = vec![dir.to_path_buf()];
    let mut seen = 0;
    'walk: for depth in 0..=MAX_EXE_DEPTH {
        let mut next = Vec::new();
        for d in level {
            let Ok(entries) = std::fs::read_dir(&d) else {
                continue;
            };
            for entry in entries.flatten() {
                seen += 1;
                if seen > MAX_ENTRIES {
                    break 'walk;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                // Links are not followed, they could lead in circles.
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    let lower = name.to_lowercase();
                    if !lower.starts_with('.') && !HELPER_DIRS.contains(&lower.as_str()) {
                        next.push(entry.path());
                    }
                } else if launcher_exe_platform(&name).is_some() {
                    return Vec::new();
                } else if is_game_exe(&name) {
                    let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    found.push((
                        exe_score(dir, &name, depth, size),
                        entry.path().to_string_lossy().into_owned(),
                    ));
                }
            }
        }
        level = next;
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    found.truncate(MAX_EXES);
    found.into_iter().map(|(_, path)| path).collect()
}

/// How likely a program is the one to start.
fn exe_score(game_dir: &Path, name: &str, depth: usize, size: u64) -> i64 {
    let squash = |s: &str| normalize_name(s).replace(' ', "");
    let stem = name[..name.len() - ".exe".len()].to_lowercase();
    let exe = squash(&stem);
    let folder_name = dir_name(game_dir);
    let folder = squash(&folder_name);
    let initials: String = normalize_name(&folder_name)
        .split(' ')
        .filter_map(|w| w.chars().next())
        .collect();
    let mut score = -10 * depth as i64;
    if exe == folder {
        score += 100;
    } else if exe.len() >= 3 && (folder.contains(&exe) || exe.contains(&folder)) {
        score += 60;
    } else if initials.len() >= 2 && exe.starts_with(&initials) {
        score += 40;
    }
    for extra in [
        "server",
        "editor",
        "config",
        "settings",
        "benchmark",
        "tool",
    ] {
        if stem.contains(extra) {
            score -= 70;
        }
    }
    // Games are rarely tiny; the size also settles ties.
    score + (size / (1024 * 1024)).min(25) as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connectors::{match_existing, uninstalled};
    use crate::library::Library;
    use crate::model::{GamePatch, GameSource, NewGame};
    use std::fs;

    fn put(root: &Path, file: &str, text: &str) {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn acf(id: &str, name: &str) -> String {
        format!("\"appid\" \"{id}\"\n\"name\" \"{name}\"\n\"installdir\" \"{name}\"\n")
    }

    fn folder(path: &Path) -> GameFolder {
        GameFolder {
            id: 1,
            path: path.to_string_lossy().into_owned(),
            platform: None,
        }
    }

    fn scan(path: &Path) -> Vec<InstalledGame> {
        let s = scan_folder(&folder(path), &Choices::new());
        assert!(s.available);
        let mut games: Vec<_> = s.games.iter().map(FolderGame::resolve).collect();
        games.sort_by(|a, b| a.name.cmp(&b.name));
        games
    }

    fn names(games: &[InstalledGame]) -> Vec<(&str, Platform)> {
        games
            .iter()
            .map(|g| (g.name.as_str(), g.platform))
            .collect()
    }

    fn mixed(root: &Path) {
        put(
            root,
            "SteamLibrary/steamapps/appmanifest_892970.acf",
            &acf("892970", "Valheim"),
        );
        put(
            root,
            "SteamLibrary/steamapps/common/Valheim/valheim.exe",
            "",
        );
        put(
            root,
            "Epic/Hades/.egstore/A1.mancpn",
            r#"{"FormatVersion":0,"AppName":"Min","CatalogItemId":"item","CatalogNamespace":"ns"}"#,
        );
        put(root, "Epic/Hades/x64/Hades.exe", "");
        put(
            root,
            "FC 25/__Installer/installerdata.xml",
            r"<contentID>196216</contentID><filePath>[HKEY_LOCAL_MACHINE\X\Install Dir]FC25.exe</filePath>",
        );
        put(root, "FC 25/FC25.exe", "");
        put(root, "Anno 1800/uplay_install.state", "");
        put(root, "Anno 1800/Bin/Win64/Anno1800.exe", "");
        put(root, "Diablo IV/.build.info", "");
        put(root, "Riot Games/Riot Client/RiotClientServices.exe", "");
        put(root, "Riot Games/VALORANT/live/VALORANT.exe", "");
        put(root, "GOG/The Witcher 3/witcher3.exe", "");
        put(root, "GOG/The Witcher 3/galaxy.dll", "");
        put(root, "Tetris/tetris.exe", "");
        put(root, "Fotos/urlaub.jpg", "");
        put(root, "Windows/System32/notepad.exe", "");
        put(root, "loose.exe", "");
    }

    #[test]
    fn recognises_every_store_in_one_folder() {
        let tmp = tempfile::tempdir().unwrap();
        mixed(tmp.path());
        let games = scan(tmp.path());
        assert_eq!(
            names(&games),
            [
                ("Anno 1800", Platform::Ubisoft),
                ("Diablo IV", Platform::Battlenet),
                ("FC 25", Platform::Ea),
                ("Hades", Platform::Epic),
                ("Tetris", Platform::Other),
                ("The Witcher 3", Platform::Other),
                ("VALORANT", Platform::Riot),
                ("Valheim", Platform::Steam),
            ]
        );
        let get = |n: &str| games.iter().find(|g| g.name == n).unwrap();
        assert!(games.iter().all(|g| g.from_folder));
        assert_eq!(get("Hades").platform_id, "ns:item:Min");
        assert_eq!(get("FC 25").platform_id, "196216");
        assert!(
            get("Diablo IV")
                .launch_parts()
                .0
                .starts_with("battlenet://")
        );
        assert!(
            get("VALORANT")
                .launch_parts()
                .0
                .ends_with("RiotClientServices.exe")
        );
        assert!(get("Anno 1800").launch_parts().0.ends_with("Anno1800.exe"));
        assert_eq!(get("Tetris").store_id(), None);
    }

    #[test]
    fn folder_may_be_a_library_part_or_a_single_game() {
        let tmp = tempfile::tempdir().unwrap();
        mixed(tmp.path());
        for part in [
            "SteamLibrary",
            "SteamLibrary/steamapps",
            "SteamLibrary/steamapps/common",
        ] {
            assert_eq!(
                names(&scan(&tmp.path().join(part))),
                [("Valheim", Platform::Steam)]
            );
        }
        for (part, name) in [
            ("Epic/Hades", "Hades"),
            ("GOG/The Witcher 3", "The Witcher 3"),
            ("Tetris", "Tetris"),
        ] {
            let games = scan(&tmp.path().join(part));
            assert_eq!(games.len(), 1, "{part}");
            assert_eq!(games[0].name, name);
        }
    }

    #[test]
    fn suggests_the_game_exe_first() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Baldurs Gate 3");
        for f in [
            "bin/bg3.exe",
            "bin/CrashReporter.exe",
            "Launcher/Setup.exe",
            "unins000.exe",
            "_CommonRedist/vc.exe",
            "tools/bg3_server.exe",
        ] {
            put(&dir, f, "");
        }
        let exes = find_exes(&dir);
        let files: Vec<_> = exes.iter().map(|e| file_name_of(e)).collect();
        assert_eq!(files, ["bg3.exe", "bg3_server.exe"]);
    }

    #[test]
    fn corrections_for_folder_and_game() {
        let tmp = tempfile::tempdir().unwrap();
        mixed(tmp.path());
        let mut f = folder(&tmp.path().join("Epic"));
        f.platform = Some(Platform::Ubisoft);
        let s = scan_folder(&f, &Choices::new());
        let g = s.games[0].resolve();
        // The Epic id and link make no sense for another store.
        assert_eq!((g.platform, g.store_id()), (Platform::Ubisoft, None));
        assert!(g.launch_parts().0.ends_with("Hades.exe"));

        let lib = Library::open_in_memory().unwrap();
        let choice = Choice {
            platform: Some(Platform::Epic),
            exe: Some("X:/other.exe".into()),
        };
        lib.set_folder_choice(s.games[0].dir(), &choice).unwrap();
        let s = scan_folder(&f, &lib.folder_choices().unwrap());
        let g = s.games[0].resolve();
        assert_eq!(
            (g.platform, g.platform_id.as_str()),
            (Platform::Epic, "ns:item:Min")
        );
        assert_eq!(g.launch_parts().0, "X:/other.exe");
    }

    #[test]
    fn launcher_games_are_not_doubled() {
        let tmp = tempfile::tempdir().unwrap();
        mixed(tmp.path());
        let known = InstalledGame {
            from_folder: false,
            install_dir: Some(
                tmp.path()
                    .join("Riot Games/VALORANT/live")
                    .to_string_lossy()
                    .into(),
            ),
            ..exe_game(Platform::Riot, Path::new("VALORANT"), "client.exe")
        };
        let mut all = Scan {
            games: vec![known],
            ..Default::default()
        };
        // The same folder twice, once as part of the other.
        let scans = scan_folders(
            &[folder(tmp.path()), folder(&tmp.path().join("GOG"))],
            &Choices::new(),
        );
        merge(&mut all, &scans);
        assert_eq!(all.games.len(), 8);
        let valorant = all.games.iter().find(|g| g.name == "VALORANT").unwrap();
        assert!(!valorant.from_folder);
    }

    fn add(lib: &Library, g: &InstalledGame) -> i64 {
        let (target, args) = g.launch_parts();
        lib.add_game(&NewGame {
            name: g.name.clone(),
            platform: Some(g.platform),
            platform_id: g.store_id().map(Into::into),
            launch_target: Some(target),
            launch_args: args,
            install_dir: g.install_dir.clone(),
            source: GameSource::Folder,
            ..Default::default()
        })
        .unwrap()
        .id
    }

    #[test]
    fn corrected_library_games_survive_a_rescan() {
        let tmp = tempfile::tempdir().unwrap();
        mixed(tmp.path());
        let lib = Library::open_in_memory().unwrap();
        for g in scan(tmp.path()) {
            let id = add(&lib, &g);
            let patch = GamePatch {
                name: Some(format!("{} (eigener Name)", g.name)),
                platform: Some(Platform::Other),
                ..Default::default()
            };
            lib.update_game(id, &patch).unwrap();
        }
        let games = lib.games().unwrap();
        for found in scan(tmp.path()) {
            let g = match_existing(&found, &games).expect(&found.name);
            assert!(
                !lib.adopt_platform(g.id, found.platform, found.store_id())
                    .unwrap()
            );
            let filled = lib
                .fill_store_info(g.id, found.platform, found.store_id(), None, None)
                .unwrap();
            assert_eq!(filled.platform, Platform::Other);
        }
    }

    #[test]
    fn missing_games_and_unreachable_folders() {
        let tmp = tempfile::tempdir().unwrap();
        mixed(tmp.path());
        let lib = Library::open_in_memory().unwrap();
        for g in scan(tmp.path()) {
            add(&lib, &g);
        }
        let games = lib.games().unwrap();
        let gone = |folders: &[GameFolder]| -> Vec<String> {
            let mut all = Scan::default();
            merge(&mut all, &scan_folders(folders, &Choices::new()));
            uninstalled(&all, &games)
                .iter()
                .map(|g| g.name.clone())
                .collect()
        };
        let root = tmp.path().to_path_buf();
        assert!(gone(&[folder(&root)]).is_empty());
        // Off the list, but still there.
        assert!(gone(&[]).is_empty());

        fs::remove_dir_all(root.join("Tetris")).unwrap();
        // Steam leaves the folder behind.
        fs::remove_file(root.join("SteamLibrary/steamapps/appmanifest_892970.acf")).unwrap();
        assert_eq!(gone(&[folder(&root)]), ["Tetris", "Valheim"]);

        // "Unplugged": the whole folder is away.
        fs::rename(&root, root.with_extension("away")).unwrap();
        let s = scan_folder(&folder(&root), &Choices::new());
        assert!(!s.available && s.games.is_empty());
        assert!(gone(&[folder(&root)]).is_empty());
        fs::rename(root.with_extension("away"), &root).unwrap();
    }

    #[test]
    fn folders_are_stored() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, db) = (tmp.path().join("Games"), tmp.path().join("library.db"));
        fs::create_dir(&dir).unwrap();
        let path = dir.to_string_lossy().into_owned();
        let lib = Library::open(&db).unwrap();
        lib.add_game_folder(&path).unwrap();
        assert!(lib.add_game_folder(&format!("{path}/")).is_err());
        assert!(lib.add_game_folder(&format!("{path}-missing")).is_err());
        let id = lib.game_folders().unwrap()[0].id;
        lib.set_game_folder_platform(id, Some(Platform::Ea))
            .unwrap();
        drop(lib);
        let lib = Library::open(&db).unwrap();
        let folders = lib.game_folders().unwrap();
        assert_eq!(folders.len(), 1);
        assert_eq!(
            (&folders[0].path, folders[0].platform),
            (&path, Some(Platform::Ea))
        );
        lib.remove_game_folder(id).unwrap();
        assert!(lib.game_folders().unwrap().is_empty());
    }
}
