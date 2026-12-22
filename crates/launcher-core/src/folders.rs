//! Folders the user keeps games in, besides what the launchers report.
//!
//! A folder can be a Steam library, a collection of game folders (of any
//! launcher or none) or a single game. The service is told by the traces each
//! store leaves in its games, and can be corrected per folder and per game.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::connectors::{
    InstalledGame, Launch, battlenet_code, ea_content_id, ea_exe_from_installerdata,
    steam_library_games,
};
use crate::locate::riot_product_info;
use crate::model::Platform;
use crate::scanner::launcher_exe_platform;
use crate::util::{file_name_of, normalize_name, path_starts_with};

/// A folder set up by the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameFolder {
    pub id: i64,
    pub path: String,
    /// Service picked by the user; `None` = detect it.
    pub platform: Option<Platform>,
}

/// What the user corrected for one found game before importing it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choice {
    pub platform: Option<Platform>,
    pub exe: Option<String>,
}

/// What a folder contains.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderScan {
    pub games: Vec<InstalledGame>,
    /// Detected services, the most common one first.
    pub detected: Vec<Platform>,
}

/// Scans one folder. `None` when it cannot be read, e.g. because its drive is
/// not connected.
pub fn scan_folder(folder: &GameFolder) -> Option<FolderScan> {
    let root = Path::new(&folder.path);
    std::fs::read_dir(root).ok()?;
    let mut games = Vec::new();
    let mut steam_library = false;
    // Picked inside a Steam library: `steamapps`, `common` or a single game.
    if let Some(steamapps) = root.ancestors().find(|p| is_named(p, "steamapps")) {
        steam_library = true;
        games = steam_library_games(steamapps);
        games.retain(|g| {
            g.install_dir
                .as_deref()
                .is_some_and(|d| path_starts_with(d, &folder.path) || root == steamapps)
        });
    } else if is_single_game(root) {
        games.extend(read_game(root));
    } else {
        steam_library |= root.join("steamapps").is_dir();
        collect(root, 0, &mut games);
    }

    let mut counts: Vec<(Platform, usize)> = Vec::new();
    if steam_library {
        counts.push((Platform::Steam, 0));
    }
    for g in &games {
        match counts.iter_mut().find(|(p, _)| *p == g.platform) {
            Some((_, n)) => *n += 1,
            None => counts.push((g.platform, 1)),
        }
    }
    counts.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    if let Some(platform) = folder.platform {
        for g in &mut games {
            g.relabel(platform);
        }
    }
    Some(FolderScan {
        games,
        detected: counts.into_iter().map(|(p, _)| p).collect(),
    })
}

// ---- Telling games and folders of games apart -----------------------------------

/// Levels of folders between the picked folder and its games, as in
/// `D:\Games\Epic\Hades`.
const MAX_NESTING: usize = 2;

/// Folders that belong to a game or to Windows but are never a game.
const PART_NAMES: &[&str] = &[
    "bin",
    "bin32",
    "bin64",
    "binaries",
    "x64",
    "x86",
    "win32",
    "win64",
    "engine",
    "game",
    "system",
    "data",
    "support",
    "tools",
    "launcher",
    "common",
    "lib",
    "libs",
    "plugins",
    "mods",
    "runtime",
    "jre",
    "resources",
    "retail",
    "live",
    "_retail_",
    "_classic_",
    "_classic_era_",
    "riot client",
    "steamapps",
    "system volume information",
    "windowsapps",
    "windows",
    "windows.old",
    "users",
    "programdata",
    "program files",
    "program files (x86)",
    "recovery",
    "perflogs",
];

fn is_part(dir: &Path) -> bool {
    let name = name_of(dir).to_lowercase();
    PART_NAMES.contains(&name.as_str()) || is_ignored(&name)
}

/// Folders not worth looking into, given in lower case.
fn is_ignored(name: &str) -> bool {
    name.starts_with(['.', '$'])
        || name.contains("redist")
        || name.contains("directx")
        || name == "__installer"
}

fn collect(dir: &Path, depth: usize, out: &mut Vec<InstalledGame>) {
    let steamapps = dir.join("steamapps");
    if steamapps.is_dir() {
        out.extend(steam_library_games(&steamapps));
    }
    if is_store_launcher(dir) {
        // Ubisoft Connect keeps its games in a folder of its own.
        let games = dir.join("games");
        if depth < MAX_NESTING && games.is_dir() {
            collect(&games, depth + 1, out);
        }
        return;
    }
    for sub in subdirs(dir) {
        let steam_library = sub.join("steamapps").is_dir();
        if is_part(&sub) && !steam_library {
            continue;
        }
        let nested = depth < MAX_NESTING
            && (steam_library
                || is_store_launcher(&sub)
                || (!looks_like_game(&sub) && holds_games(&sub)));
        if nested {
            collect(&sub, depth + 1, out);
        } else {
            out.extend(read_game(&sub));
        }
    }
}

/// Whether a store's own launcher is installed here.
fn is_store_launcher(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|e| launcher_exe_platform(&e.file_name().to_string_lossy()).is_some())
    })
}

fn is_single_game(dir: &Path) -> bool {
    !dir.join("steamapps").is_dir()
        && !is_store_launcher(dir)
        && (marker(dir).is_some() || (looks_like_game(dir) && !holds_games(dir)))
}

fn looks_like_game(dir: &Path) -> bool {
    marker(dir).is_some() || !game_exes(dir).is_empty()
}

fn holds_games(dir: &Path) -> bool {
    // `Riot Games` has the Riot Client next to the games.
    subdirs(dir)
        .iter()
        .any(|d| is_store_launcher(d) || (!is_part(d) && looks_like_game(d)))
}

/// The store whose traces lie in a game's folder. Epic comes before EA and
/// Ubisoft: their games keep the publisher's files when sold there.
fn marker(dir: &Path) -> Option<Platform> {
    if dir.join(".egstore").is_dir() {
        Some(Platform::Epic)
    } else if installerdata(dir).is_file() {
        Some(Platform::Ea)
    } else if ["uplay_install.state", "uplay_install.manifest"]
        .iter()
        .any(|f| dir.join(f).is_file())
    {
        Some(Platform::Ubisoft)
    } else if dir.join(".build.info").is_file() {
        Some(Platform::Battlenet)
    } else {
        None
    }
}

fn installerdata(dir: &Path) -> PathBuf {
    dir.join("__Installer").join("installerdata.xml")
}

// ---- Reading one game -------------------------------------------------------------

fn read_game(dir: &Path) -> Option<InstalledGame> {
    let name = name_of(dir);
    let in_riot_folder = || dir.ancestors().any(|p| is_named(p, "riot games"));
    let platform = marker(dir)
        .or_else(|| in_riot_folder().then_some(Platform::Riot))
        .unwrap_or(Platform::Other);
    let install_dir = dir.to_string_lossy().into_owned();
    if platform == Platform::Riot
        && let Some(game) = riot_game(dir)
    {
        return Some(game);
    }

    if platform == Platform::Battlenet
        && let Some(code) = battlenet_code(&name)
    {
        return Some(InstalledGame {
            platform,
            store_platform: None,
            platform_id: code.to_string(),
            name,
            install_dir: Some(install_dir),
            launch: Launch::Url {
                url: format!("battlenet://{code}"),
            },
            process_exe: None,
            exes: Vec::new(),
        });
    }

    let mut exes = find_exes(dir, &name);
    let mut id = None;
    match platform {
        Platform::Epic => id = epic_id(dir),
        Platform::Ea => {
            let xml = std::fs::read_to_string(installerdata(dir)).unwrap_or_default();
            id = ea_content_id(&xml);
            // The store knows best which exe starts the game.
            if let Some(exe) = ea_exe_from_installerdata(&xml).map(|e| dir.join(native(&e)))
                && exe.is_file()
            {
                let exe = exe.to_string_lossy().into_owned();
                exes.retain(|e| !e.eq_ignore_ascii_case(&exe));
                exes.insert(0, exe);
            }
        }
        _ => {}
    }
    let path = exes.first()?.clone();
    Some(InstalledGame {
        platform,
        store_platform: None,
        platform_id: id.unwrap_or_else(|| InstalledGame::dir_id(&install_dir)),
        name,
        install_dir: Some(install_dir),
        process_exe: process_exe_of(&path),
        launch: Launch::Exe {
            path,
            args: String::new(),
        },
        exes,
    })
}

/// Riot games only start through the Riot Client installed next to them.
fn riot_game(dir: &Path) -> Option<InstalledGame> {
    let (product, process) = ["valorant", "league_of_legends"].iter().find_map(|p| {
        let (folder, process) = riot_product_info(p)?;
        is_named(dir, folder).then_some((*p, process))
    })?;
    let client = dir.parent()?.join("Riot Client/RiotClientServices.exe");
    client.is_file().then(|| InstalledGame {
        platform: Platform::Riot,
        store_platform: None,
        platform_id: product.to_string(),
        name: name_of(dir),
        install_dir: Some(dir.to_string_lossy().into_owned()),
        launch: Launch::Exe {
            path: native(&client.to_string_lossy().replace('/', "\\")),
            args: format!("--launch-product={product} --launch-patchline=live"),
        },
        process_exe: Some(process.to_string()),
        exes: Vec::new(),
    })
}

/// The process to watch for an exe. A launcher starts another one, which is
/// then found through the install folder.
pub fn process_exe_of(path: &str) -> Option<String> {
    let exe = file_name_of(path);
    (!exe.to_lowercase().contains("launcher")).then(|| exe.to_string())
}

/// `namespace:catalogItem:appName` from the manifest Epic keeps in the game.
fn epic_id(dir: &Path) -> Option<String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Manifest {
        app_name: String,
        catalog_item_id: String,
        catalog_namespace: String,
    }
    let entries = std::fs::read_dir(dir.join(".egstore")).ok()?;
    entries.flatten().find_map(|e| {
        if e.path().extension().is_none_or(|x| x != "mancpn") {
            return None;
        }
        let m: Manifest = serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok()?;
        let parts = [m.catalog_namespace, m.catalog_item_id, m.app_name];
        parts.iter().all(|p| !p.is_empty()).then(|| parts.join(":"))
    })
}

// ---- Finding the exe ----------------------------------------------------------------

/// How deep below the game's folder its exe may lie.
const MAX_EXE_DEPTH: usize = 4;
/// Upper limit of folders to look through per game.
const MAX_EXE_DIRS: usize = 1500;
const MAX_EXES: usize = 12;

/// Parts of the names of programs that come with games but don't start them.
const HELPER_EXES: &[&str] = &[
    "unins",
    "setup",
    "install",
    "redist",
    "prereq",
    "dotnet",
    "directx",
    "crash",
    "report",
    "helper",
    "easyanticheat",
    "battleye",
    "beservice",
    "be_service",
    "updater",
    "touchup",
    "cleanup",
    "activation",
    "subprocess",
    "quicksfv",
    "dedicatedserver",
];

/// Exes that may start the game, best guess first. Only the topmost level that
/// has any is looked at.
fn find_exes(dir: &Path, title: &str) -> Vec<String> {
    let mut level = vec![dir.to_path_buf()];
    let mut visited = 0;
    for _ in 0..=MAX_EXE_DEPTH {
        let mut found: Vec<(PathBuf, u64)> = level.iter().flat_map(|d| game_exes(d)).collect();
        if !found.is_empty() {
            found.sort_by_key(|(p, size)| {
                let score = exe_score(&stem_of(p), title);
                (std::cmp::Reverse((score, *size)), p.clone())
            });
            found.truncate(MAX_EXES);
            return found
                .into_iter()
                .map(|(p, _)| p.to_string_lossy().into_owned())
                .collect();
        }
        visited += level.len();
        level = level
            .iter()
            .flat_map(|d| subdirs(d))
            .filter(|d| !is_ignored(&name_of(d).to_lowercase()))
            .take(MAX_EXE_DIRS.saturating_sub(visited))
            .collect();
    }
    Vec::new()
}

/// How well an exe's name fits the game's.
fn exe_score(stem: &str, title: &str) -> i32 {
    let compact = |s: &str| normalize_name(s).replace(' ', "");
    let exe = compact(stem).replace("win64shipping", "");
    let game = compact(title);
    let initials: String = normalize_name(title)
        .split(' ')
        .filter_map(|w| w.chars().next())
        .collect();
    let mut score = if exe == game {
        100
    } else if exe.len() > 2 && (game.contains(&exe) || exe.contains(&game)) {
        60
    } else if initials.len() > 1 && exe == initials {
        50
    } else if strsim::jaro_winkler(&exe, &game) > 0.8 {
        40
    } else {
        0
    };
    if ["launcher", "config", "settings", "editor", "benchmark"]
        .iter()
        .any(|w| exe.contains(w))
    {
        score -= 70;
    }
    score
}

/// Exes directly in `dir` that are not obvious helpers, with their size.
fn game_exes(dir: &Path) -> Vec<(PathBuf, u64)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            name.ends_with(".exe")
                && launcher_exe_platform(&name).is_none()
                && !HELPER_EXES.iter().any(|h| name.contains(h))
        })
        .filter_map(|e| {
            let meta = std::fs::metadata(e.path()).ok()?;
            meta.is_file().then(|| (e.path(), meta.len()))
        })
        .collect()
}

// ---- Small helpers --------------------------------------------------------------------

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn stem_of(p: &Path) -> String {
    p.file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn is_named(p: &Path, name: &str) -> bool {
    p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name))
}

/// Store files use backslashes; elsewhere (tests) they are no separators.
fn native(p: &str) -> String {
    p.replace('\\', std::path::MAIN_SEPARATOR_STR)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tree(tempfile::TempDir);

    impl Tree {
        fn new(files: &[&str]) -> Self {
            let t = Tree(tempfile::tempdir().unwrap());
            for f in files {
                t.write(f, "x");
            }
            t
        }

        fn write(&self, file: &str, text: &str) {
            let p = self.0.path().join(file);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }

        fn path(&self, sub: &str) -> String {
            let p = self.0.path().join(sub);
            p.to_string_lossy().into_owned()
        }

        fn scan(&self, sub: &str, platform: Option<Platform>) -> FolderScan {
            scan_folder(&GameFolder {
                id: 1,
                path: self.path(sub),
                platform,
            })
            .unwrap()
        }
    }

    fn names(s: &FolderScan) -> Vec<(&str, Platform)> {
        s.games
            .iter()
            .map(|g| (g.name.as_str(), g.platform))
            .collect()
    }

    fn exe(g: &InstalledGame) -> &str {
        match &g.launch {
            Launch::Exe { path, .. } => file_name_of(path),
            Launch::Url { url } => url,
        }
    }

    const ACF: &str = "\"AppState\"\n{\n\"appid\" \"892970\"\n\"name\" \"Valheim\"\n\"StateFlags\" \"4\"\n\"installdir\" \"Valheim\"\n}";

    #[test]
    fn detects_the_service_of_each_game() {
        let t = Tree::new(&[
            "Epic/Hades/Hades.exe",
            "Epic/Hades/.egstore/ABC.manifest",
            "Epic/DirectXRedist/dxsetup.exe",
            "Battlefield/bf.exe",
            "Battlefield/other.exe",
            "Anno/anno.exe",
            "Anno/uplay_install.state",
            "Diablo IV/.build.info",
            "Diablo IV/Diablo IV Launcher.exe",
            "Witcher/bin/x64/witcher.exe",
            "Screenshots/a.png",
        ]);
        t.write(
            "Epic/Hades/.egstore/ABC.mancpn",
            r#"{"FormatVersion":0,"AppName":"Min","CatalogItemId":"item","CatalogNamespace":"min"}"#,
        );
        t.write(
            "Battlefield/__Installer/installerdata.xml",
            r"<contentID>77</contentID><filePath>[HKEY\Install Dir]other.exe</filePath>",
        );
        let s = t.scan("", None);
        assert_eq!(
            names(&s),
            [
                ("Anno", Platform::Ubisoft),
                ("Battlefield", Platform::Ea),
                ("Diablo IV", Platform::Battlenet),
                ("Hades", Platform::Epic),
                ("Witcher", Platform::Other),
            ]
        );
        assert_eq!(s.detected.len(), 5);
        let by = |n: &str| s.games.iter().find(|g| g.name == n).unwrap();
        assert_eq!(by("Hades").store_id(), Some("min:item:Min"));
        assert_eq!(by("Battlefield").store_id(), Some("77"));
        assert_eq!(exe(by("Battlefield")), "other.exe");
        assert_eq!(exe(by("Diablo IV")), "battlenet://Fen");
        assert_eq!(exe(by("Witcher")), "witcher.exe");
        assert_eq!(by("Witcher").store_id(), None);
        assert!(by("Witcher").is_loose());
    }

    #[test]
    fn reads_steam_libraries_next_to_other_games() {
        let t = Tree::new(&[
            "lib/Celeste/Celeste.exe",
            "lib/steamapps/common/Old/old.exe",
        ]);
        t.write("lib/steamapps/appmanifest_892970.acf", ACF);
        let expected = [("Valheim", Platform::Steam)];
        assert_eq!(
            names(&t.scan("lib", None)),
            [expected[0], ("Celeste", Platform::Other)]
        );
        std::fs::create_dir_all(t.path("lib/steamapps/common/Valheim")).unwrap();
        for sub in [
            "lib/steamapps",
            "lib/steamapps/common",
            "lib/steamapps/common/Valheim",
        ] {
            assert_eq!(names(&t.scan(sub, None)), expected, "{sub}");
        }
        // Found one level down as well, but games Steam removed are not.
        assert_eq!(names(&t.scan("", None)).len(), 2);
        assert!(t.scan("lib/steamapps/common/Old", None).games.is_empty());
    }

    #[test]
    fn store_launchers_and_system_folders_are_no_games() {
        let t = Tree::new(&[
            "Riot Games/Riot Client/RiotClientServices.exe",
            "Riot Games/VALORANT/live/VALORANT.exe",
            "Ubisoft Game Launcher/UbisoftConnect.exe",
            "Ubisoft Game Launcher/games/Anno/anno.exe",
            "Program Files/7-Zip/7z.exe",
            "Users/x/tool.exe",
        ]);
        let s = t.scan("", None);
        assert_eq!(
            names(&s),
            [("VALORANT", Platform::Riot), ("Anno", Platform::Other)]
        );
        assert_eq!(exe(&s.games[0]), "RiotClientServices.exe");
        assert_eq!(s.games[0].store_id(), Some("valorant"));
    }

    #[test]
    fn an_empty_steam_library_is_still_steam() {
        let t = Tree::new(&["steamapps/libraryfolder.vdf"]);
        let s = t.scan("", None);
        assert!(s.games.is_empty());
        assert_eq!(s.detected, [Platform::Steam]);
    }

    #[test]
    fn a_single_game_can_be_picked() {
        let t = Tree::new(&[
            "Hollow Knight/hollow_knight.exe",
            "Hollow Knight/UnityCrashHandler64.exe",
            "Hollow Knight/hollow_knight_Data/x.dll",
        ]);
        let s = t.scan("Hollow Knight", None);
        assert_eq!(names(&s), [("Hollow Knight", Platform::Other)]);
        assert_eq!(s.games[0].exes.len(), 1);
    }

    #[test]
    fn suggests_the_exe_that_fits_the_name() {
        let t = Tree::new(&[
            "Some Game/aaa.exe",
            "Some Game/SomeGame.exe",
            "Some Game/SomeGame Launcher.exe",
            "Some Game/unins000.exe",
        ]);
        let s = t.scan("", None);
        let g = &s.games[0];
        assert_eq!(exe(g), "SomeGame.exe");
        assert_eq!(g.process_exe.as_deref(), Some("SomeGame.exe"));
        let files: Vec<_> = g.exes.iter().map(|e| file_name_of(e)).collect();
        assert_eq!(files, ["SomeGame.exe", "aaa.exe", "SomeGame Launcher.exe"]);
        assert_eq!(process_exe_of("C:\\x\\SomeGame Launcher.exe"), None);
    }

    #[test]
    fn the_picked_service_wins_but_the_origin_is_kept() {
        let t = Tree::new(&["Foo/Foo.exe"]);
        let s = t.scan("", Some(Platform::Epic));
        assert_eq!(names(&s), [("Foo", Platform::Epic)]);
        assert_eq!(s.games[0].store(), Platform::Other);
        assert_eq!(s.detected, [Platform::Other]);
    }

    #[test]
    fn missing_folders_are_reported() {
        let t = Tree::new(&[]);
        let folder = GameFolder {
            id: 1,
            path: t.path("gone"),
            platform: None,
        };
        assert!(scan_folder(&folder).is_none());
    }
}
