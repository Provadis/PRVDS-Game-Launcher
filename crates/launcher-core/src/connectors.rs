//! Reads the installed games straight from the store launchers, without any
//! desktop shortcut: Steam, Epic, Ubisoft Connect, EA App, Battle.net, Riot.
//!
//! Every launcher is read from its own files or registry keys, never through
//! a login. Parsing is split from the file system access so it can be tested
//! on any OS; the registry parts only run on Windows.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::epic::{self, EpicPaths};
use crate::locate::{riot_product_info, steam_roots, vdf_values};
use crate::model::{Game, GameSource, Platform};
use crate::scanner::{ShortcutInfo, ShortcutKind, detect_platform};
use crate::util::{file_name_of, normalize_name, path_key, path_starts_with};

/// How a connector game is started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Launch {
    /// A store URL such as `steam://rungameid/570`.
    Url { url: String },
    /// An executable with arguments.
    Exe { path: String, args: String },
}

/// A game found in a launcher's install data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledGame {
    pub platform: Platform,
    /// Store id (Steam AppID, Epic app name, Ubisoft id, Riot product, ...).
    /// Empty if unknown, which only happens for games from the user's folders.
    pub platform_id: String,
    pub name: String,
    pub install_dir: Option<String>,
    pub launch: Launch,
    /// Game process for the playtime tracker, if known.
    pub process_exe: Option<String>,
    /// Found in a folder the user added, not reported by a launcher.
    #[serde(default)]
    pub from_folder: bool,
}

impl InstalledGame {
    /// The store id, if known.
    pub fn store_id(&self) -> Option<&str> {
        Some(self.platform_id.as_str()).filter(|id| !id.is_empty())
    }

    /// `(launch_target, launch_args)` as stored in the library.
    pub fn launch_parts(&self) -> (String, Option<String>) {
        match &self.launch {
            Launch::Url { url } => (url.clone(), None),
            Launch::Exe { path, args } => (
                path.clone(),
                (!args.trim().is_empty()).then(|| args.clone()),
            ),
        }
    }
}

/// The launchers this module can read.
pub const CONNECTOR_PLATFORMS: [Platform; 6] = [
    Platform::Steam,
    Platform::Epic,
    Platform::Ubisoft,
    Platform::Ea,
    Platform::Battlenet,
    Platform::Riot,
];

/// What the launchers have installed.
#[derive(Debug, Clone, Default)]
pub struct Scan {
    /// Sorted by name.
    pub games: Vec<InstalledGame>,
    /// Launchers whose data is missing or damaged. That a game of theirs is
    /// not in `games` says nothing about whether it is installed.
    pub unreadable: Vec<Platform>,
    /// The user's folders that were searched.
    pub folders: Vec<String>,
    /// The user's folders that can't be reached right now.
    pub offline: Vec<String>,
}

/// All installed games of the given launchers.
pub fn scan(platforms: &[Platform]) -> Scan {
    let want = |p: Platform| platforms.contains(&p);
    let mut out = Vec::new();
    let mut unreadable = Vec::new();
    if want(Platform::Steam) {
        out.extend(steam_games(&steam_roots()));
    }
    if want(Platform::Epic) {
        let epic = epic::installs(&EpicPaths::system());
        out.extend(epic.games);
        if !epic.complete {
            unreadable.push(Platform::Epic);
        }
    }
    if want(Platform::Riot) {
        out.extend(riot_games(&program_data().join("Riot Games")));
    }
    let uninstall = if want(Platform::Ea) || want(Platform::Battlenet) {
        os::uninstall_entries()
    } else {
        Vec::new()
    };
    if want(Platform::Ubisoft) {
        out.extend(os::ubisoft_games());
    }
    if want(Platform::Ea) {
        out.extend(ea_games(&uninstall));
    }
    if want(Platform::Battlenet) {
        out.extend(battlenet_games(&uninstall));
    }
    // One entry per store id.
    let mut seen = HashSet::new();
    out.retain(|g| seen.insert((g.platform, g.platform_id.to_lowercase())));
    let mut out = drop_store_duplicates(out);
    out.sort_by_key(|g| g.name.to_lowercase());
    Scan {
        games: out,
        unreadable,
        ..Default::default()
    }
}

/// Games bought on Steam or Epic that need a publisher launcher (EA App,
/// Ubisoft Connect) show up in both. The store copy wins: it starts the
/// publisher launcher itself. Matched by install folder, else by name.
pub fn drop_store_duplicates(games: Vec<InstalledGame>) -> Vec<InstalledGame> {
    let is_store = |p: Platform| matches!(p, Platform::Steam | Platform::Epic);
    let is_publisher = |p: Platform| matches!(p, Platform::Ea | Platform::Ubisoft);
    let dir_key = |g: &InstalledGame| g.install_dir.as_deref().map(path_key);
    let (mut stores, rest): (Vec<_>, Vec<_>) =
        games.into_iter().partition(|g| is_store(g.platform));
    let mut out = Vec::new();
    for g in rest {
        if !is_publisher(g.platform) {
            out.push(g);
            continue;
        }
        let dir = dir_key(&g);
        let name = normalize_name(&g.name);
        let twin = stores
            .iter_mut()
            .find(|s| (dir.is_some() && dir_key(s) == dir) || normalize_name(&s.name) == name);
        match twin {
            // Keep what only the publisher knows, e.g. the game exe.
            Some(s) => {
                if s.process_exe.is_none() {
                    s.process_exe = g.process_exe;
                }
            }
            None => out.push(g),
        }
    }
    stores.extend(out);
    stores
}

/// Whether a desktop shortcut starts this (launcher) game: same store id,
/// else the same name.
pub fn shortcut_matches(c: &crate::scanner::Candidate, g: &Game) -> bool {
    let same_id = c.platform == g.platform
        && matches!((&c.platform_id, &g.platform_id), (Some(a), Some(b)) if a.eq_ignore_ascii_case(b));
    same_id || (c.likely_game && normalize_name(&c.title) == normalize_name(&g.name))
}

fn program_data() -> PathBuf {
    std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"))
}

// ---- Steam --------------------------------------------------------------------

/// Runtimes and tools Steam installs like games.
const STEAM_TOOL_PREFIXES: &[&str] = &[
    "proton",
    "steam linux runtime",
    "steamworks common redistributables",
    "steamvr",
    "steam audio",
];

pub fn steam_games(roots: &[PathBuf]) -> Vec<InstalledGame> {
    let mut libraries: Vec<PathBuf> = Vec::new();
    for root in roots {
        libraries.push(root.clone());
        if let Ok(text) = std::fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf"))
        {
            libraries.extend(vdf_values(&text, "path").into_iter().map(PathBuf::from));
        }
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for lib in libraries {
        let games = steam_library_games(&lib.join("steamapps"));
        out.extend(
            games
                .into_iter()
                .filter(|g| seen.insert(g.platform_id.clone())),
        );
    }
    out
}

/// The games of a single Steam library.
pub fn steam_library_games(steamapps: &Path) -> Vec<InstalledGame> {
    let Ok(dir) = std::fs::read_dir(steamapps) else {
        return Vec::new();
    };
    dir.flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            name.starts_with("appmanifest_") && name.ends_with(".acf")
        })
        .filter_map(|entry| {
            let text = std::fs::read_to_string(entry.path()).ok()?;
            parse_appmanifest(&text, steamapps)
        })
        .collect()
}

/// One `appmanifest_<id>.acf`. Only fully installed games, no tools.
pub fn parse_appmanifest(text: &str, steamapps: &Path) -> Option<InstalledGame> {
    let first = |key: &str| vdf_values(text, key).into_iter().next();
    let appid = first("appid")?;
    let name = first("name")?;
    let installdir = first("installdir")?;
    // StateFlags bit 4 = fully installed.
    let flags: u32 = first("StateFlags")
        .and_then(|f| f.parse().ok())
        .unwrap_or(4);
    let lower = name.to_lowercase();
    if flags & 4 == 0
        || appid == "228980"
        || STEAM_TOOL_PREFIXES.iter().any(|p| lower.starts_with(p))
    {
        return None;
    }
    Some(InstalledGame {
        platform: Platform::Steam,
        launch: Launch::Url {
            url: format!("steam://rungameid/{appid}"),
        },
        platform_id: appid,
        name,
        install_dir: Some(
            steamapps
                .join("common")
                .join(installdir)
                .to_string_lossy()
                .into_owned(),
        ),
        process_exe: None,
        from_folder: false,
    })
}

// ---- Uninstall registry (EA, Battle.net) --------------------------------------

/// One "Programs and Features" entry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UninstallEntry {
    pub name: String,
    pub publisher: String,
    pub install_location: String,
}

// ---- EA -----------------------------------------------------------------------

/// EA games ship `__Installer\installerdata.xml`, which names the game exe.
pub fn ea_games(entries: &[UninstallEntry]) -> Vec<InstalledGame> {
    entries
        .iter()
        .filter(|e| e.publisher.to_lowercase().contains("electronic arts"))
        .filter_map(|e| ea_game_in(Path::new(&e.install_location), Some(&e.name)))
        .collect()
}

/// The EA game installed in `dir`. Without a name the folder's is used.
pub fn ea_game_in(dir: &Path, name: Option<&str>) -> Option<InstalledGame> {
    let xml = std::fs::read_to_string(dir.join("__Installer").join("installerdata.xml")).ok()?;
    let exe = ea_exe_from_installerdata(&xml)?;
    let install_dir = dir.to_string_lossy().into_owned();
    let name = name
        .unwrap_or_else(|| file_name_of(&install_dir))
        .to_string();
    Some(InstalledGame {
        platform: Platform::Ea,
        platform_id: ea_content_id(&xml).unwrap_or_else(|| normalize_name(&name)),
        name,
        process_exe: Some(file_name_of(&exe).to_string()),
        launch: Launch::Exe {
            path: dir.join(&exe).to_string_lossy().into_owned(),
            args: String::new(),
        },
        install_dir: Some(install_dir),
        from_folder: false,
    })
}

/// `<filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\...\Install Dir]bf6.exe</filePath>` → `bf6.exe`.
pub fn ea_exe_from_installerdata(xml: &str) -> Option<String> {
    let mut rest = xml;
    while let Some(start) = rest.find("<filePath>") {
        let after = &rest[start + "<filePath>".len()..];
        let end = after.find("</filePath>")?;
        let value = after[..end].trim();
        let exe = value.rsplit(']').next().unwrap_or(value).trim();
        let exe = exe.trim_start_matches(['\\', '/']);
        if exe.to_lowercase().ends_with(".exe") && !exe.to_lowercase().contains("installer") {
            return Some(exe.to_string());
        }
        rest = &after[end..];
    }
    None
}

fn ea_content_id(xml: &str) -> Option<String> {
    let start = xml.find("<contentID>")? + "<contentID>".len();
    let end = xml[start..].find("</contentID>")? + start;
    let id = xml[start..end].trim();
    (!id.is_empty()).then(|| id.to_string())
}

// ---- Battle.net ---------------------------------------------------------------

/// Battle.net launch codes (`battlenet://<code>`) of Blizzard's games.
pub fn battlenet_code(name: &str) -> Option<&'static str> {
    let n = normalize_name(name);
    let codes: &[(&str, &str)] = &[
        ("diablo iv", "Fen"),
        ("diablo iii", "D3"),
        ("diablo ii resurrected", "OSI"),
        ("world of warcraft", "WoW"),
        ("overwatch", "Pro"),
        ("overwatch 2", "Pro"),
        ("hearthstone", "WTCG"),
        ("heroes of the storm", "Hero"),
        ("starcraft ii", "S2"),
        ("starcraft", "S1"),
        ("warcraft iii reforged", "W3"),
    ];
    codes
        .iter()
        .find(|(k, _)| normalize_name(k) == n)
        .map(|(_, c)| *c)
}

pub fn battlenet_games(entries: &[UninstallEntry]) -> Vec<InstalledGame> {
    entries
        .iter()
        .filter(|e| e.publisher.to_lowercase().contains("blizzard"))
        .filter(|e| !e.name.to_lowercase().starts_with("battle.net"))
        .filter_map(|e| {
            let dir = Path::new(&e.install_location);
            let launcher = dir.join(format!("{} Launcher.exe", e.name));
            let launch = match battlenet_code(&e.name) {
                Some(code) => Launch::Url {
                    url: format!("battlenet://{code}"),
                },
                None if launcher.is_file() => Launch::Exe {
                    path: launcher.to_string_lossy().into_owned(),
                    args: String::new(),
                },
                None => return None,
            };
            Some(InstalledGame {
                platform: Platform::Battlenet,
                platform_id: battlenet_code(&e.name)
                    .map(str::to_string)
                    .unwrap_or_else(|| normalize_name(&e.name)),
                name: e.name.clone(),
                install_dir: Some(e.install_location.clone()),
                launch,
                process_exe: None,
                from_folder: false,
            })
        })
        .collect()
}

// ---- Riot ---------------------------------------------------------------------

/// `ProgramData\Riot Games`: `Metadata\<product>.live\<product>.live.product_settings.yaml`
/// says where a game lives, `RiotClientInstalls.json` where the Riot Client is.
pub fn riot_games(riot_data: &Path) -> Vec<InstalledGame> {
    let Some(client) = std::fs::read_to_string(riot_data.join("RiotClientInstalls.json"))
        .ok()
        .and_then(|t| riot_client_path(&t))
    else {
        return Vec::new();
    };
    let Ok(dir) = std::fs::read_dir(riot_data.join("Metadata")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in dir.flatten() {
        let folder = entry.file_name().to_string_lossy().into_owned();
        let Some((product, patchline)) = folder.split_once('.') else {
            continue;
        };
        if product.eq_ignore_ascii_case("riot_client") {
            continue;
        }
        let settings = entry.path().join(format!("{folder}.product_settings.yaml"));
        let Some(install) = std::fs::read_to_string(settings)
            .ok()
            .and_then(|t| riot_install_path(&t))
        else {
            continue;
        };
        if !Path::new(&install).exists() {
            continue;
        }
        out.push(InstalledGame {
            platform: Platform::Riot,
            platform_id: product.to_string(),
            name: riot_name(product),
            install_dir: Some(install),
            from_folder: false,
            process_exe: riot_product_info(product).map(|(_, exe)| exe.to_string()),
            launch: Launch::Exe {
                path: client.clone(),
                args: format!("--launch-product={product} --launch-patchline={patchline}"),
            },
        });
    }
    out
}

/// `"rc_default": "C:/Riot Games/Riot Client/RiotClientServices.exe"`.
pub fn riot_client_path(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    ["rc_default", "rc_live"]
        .iter()
        .find_map(|k| v[*k].as_str())
        .map(native_path)
}

/// Riot writes paths with forward slashes; show them the Windows way.
fn native_path(p: &str) -> String {
    if cfg!(windows) {
        p.replace('/', "\\")
    } else {
        p.to_string()
    }
}

/// `product_install_full_path: "C:/Riot Games/VALORANT/live"`.
pub fn riot_install_path(yaml: &str) -> Option<String> {
    yaml.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("product_install_full_path:")?;
        let p = rest.trim().trim_matches('"').trim_matches('\'');
        (!p.is_empty()).then(|| native_path(p))
    })
}

fn riot_name(product: &str) -> String {
    match product.to_ascii_lowercase().as_str() {
        "valorant" => "VALORANT".into(),
        "league_of_legends" => "League of Legends".into(),
        "bacon" => "Legends of Runeterra".into(),
        other => other
            .split('_')
            .map(|w| {
                let mut c = w.chars();
                c.next()
                    .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

// ---- Matching with the library ------------------------------------------------

/// The library game a found game belongs to: same store id, else the same
/// folder, else (for desktop imports without id) same platform and name.
pub fn match_existing<'a>(found: &InstalledGame, games: &'a [Game]) -> Option<&'a Game> {
    let wanted = normalize_name(&found.name);
    let same_id = |g: &Game| match (g.platform_id.as_deref(), found.store_id()) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        _ => false,
    };
    let same_dir = |g: &Game| match (g.install_dir.as_deref(), found.install_dir.as_deref()) {
        // A desktop import may only know the subfolder of the exe.
        (Some(a), Some(b)) if found.from_folder => path_starts_with(a, b),
        (Some(a), Some(b)) => !b.is_empty() && path_key(a) == path_key(b),
        _ => false,
    };
    // Some stores install several games into one folder.
    let other_id = |g: &Game| {
        g.platform == found.platform
            && g.platform_id.is_some()
            && found.store_id().is_some()
            && !same_id(g)
    };
    games
        .iter()
        .find(|g| g.platform == found.platform && same_id(g))
        .or_else(|| games.iter().find(|g| same_dir(g) && !other_id(g)))
        .or_else(|| {
            games.iter().find(|g| {
                // Also with an id, for games whose platform the user corrected.
                normalize_name(&g.name) == wanted
                    && (g.platform == found.platform || g.platform == Platform::Other || same_id(g))
            })
        })
}

/// Games found by a scan that are no longer installed. Games of a launcher
/// or on a drive that could not be read are left alone.
pub fn uninstalled<'a>(scan: &Scan, games: &'a [Game]) -> Vec<&'a Game> {
    let seen: HashSet<i64> = scan
        .games
        .iter()
        .filter_map(|f| match_existing(f, games))
        .map(|g| g.id)
        .collect();
    let within = |g: &Game, dirs: &[String]| {
        g.install_dir
            .as_deref()
            .is_some_and(|d| dirs.iter().any(|f| path_starts_with(d, f)))
    };
    games
        .iter()
        .filter(|g| g.source != GameSource::Desktop && g.installed)
        .filter(|g| !seen.contains(&g.id) && !within(g, &scan.offline))
        .filter(|g| match g.source {
            GameSource::Folder => {
                let by_store = g
                    .launch_target
                    .as_deref()
                    .is_some_and(|t| t.contains("://"));
                // Launchers may leave the folder behind when they uninstall.
                is_dir_gone(g) || (by_store && within(g, &scan.folders))
            }
            _ => !scan.unreadable.contains(&store_of(g)),
        })
        .collect()
}

/// Whether the game's folder is gone while its drive is there. Holds for
/// games whose folder the user took off the list, too.
fn is_dir_gone(g: &Game) -> bool {
    let Some(dir) = g.install_dir.as_deref().map(Path::new) else {
        return false;
    };
    !dir.exists() && dir.ancestors().last().is_some_and(Path::exists)
}

/// The launcher a game starts through, also if the user corrected the platform.
fn store_of(g: &Game) -> Platform {
    let info = ShortcutInfo {
        target: g.launch_target.clone().filter(|t| t.contains("://")),
        ..Default::default()
    };
    match detect_platform(ShortcutKind::Url, &info) {
        (Platform::Other, _) => g.platform,
        (store, _) => store,
    }
}

// ---- Windows registry -------------------------------------------------------

#[cfg(windows)]
mod os {
    use super::{InstalledGame, Launch, UninstallEntry};
    use crate::model::Platform;
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    pub fn uninstall_entries() -> Vec<UninstallEntry> {
        let roots = [
            (
                HKEY_LOCAL_MACHINE,
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            ),
            (
                HKEY_LOCAL_MACHINE,
                r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
            ),
            (
                HKEY_CURRENT_USER,
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            ),
        ];
        let mut out = Vec::new();
        for (hive, path) in roots {
            let Ok(key) = RegKey::predef(hive).open_subkey(path) else {
                continue;
            };
            for sub in key.enum_keys().flatten() {
                let Ok(app) = key.open_subkey(&sub) else {
                    continue;
                };
                let get = |v: &str| {
                    app.get_value::<String, _>(v)
                        .map(|s| s.trim().trim_matches('"').to_string())
                        .unwrap_or_default()
                };
                let entry = UninstallEntry {
                    name: get("DisplayName"),
                    publisher: get("Publisher"),
                    install_location: get("InstallLocation"),
                };
                if !entry.name.is_empty() && !entry.install_location.is_empty() {
                    out.push(entry);
                }
            }
        }
        out
    }

    pub fn ubisoft_games() -> Vec<InstalledGame> {
        let Ok(installs) = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs")
        else {
            return Vec::new();
        };
        installs
            .enum_keys()
            .flatten()
            .filter_map(|id| {
                let key = installs.open_subkey(&id).ok()?;
                let dir: String = key.get_value("InstallDir").ok()?;
                let dir = dir.replace('/', "\\");
                let dir = dir.trim_end_matches('\\').to_string();
                if !std::path::Path::new(&dir).exists() {
                    return None;
                }
                let name = dir.rsplit('\\').next().unwrap_or(&dir).to_string();
                Some(InstalledGame {
                    platform: Platform::Ubisoft,
                    launch: Launch::Url {
                        url: format!("uplay://launch/{id}/0"),
                    },
                    platform_id: id,
                    name,
                    install_dir: Some(dir),
                    process_exe: None,
                    from_folder: false,
                })
            })
            .collect()
    }
}

#[cfg(not(windows))]
mod os {
    use super::{InstalledGame, UninstallEntry};

    pub fn uninstall_entries() -> Vec<UninstallEntry> {
        Vec::new()
    }

    pub fn ubisoft_games() -> Vec<InstalledGame> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACF: &str = r#""AppState"
{
	"appid"		"1086940"
	"Universe"		"1"
	"name"		"Baldur's Gate 3"
	"StateFlags"		"4"
	"installdir"		"Baldurs Gate 3"
}"#;

    #[test]
    fn steam_manifests() {
        let steamapps = Path::new("D:/SteamLibrary/steamapps");
        let g = parse_appmanifest(ACF, steamapps).unwrap();
        assert_eq!(g.platform_id, "1086940");
        assert_eq!(g.name, "Baldur's Gate 3");
        assert_eq!(
            g.launch,
            Launch::Url {
                url: "steam://rungameid/1086940".into()
            }
        );
        assert!(g.install_dir.unwrap().ends_with("Baldurs Gate 3"));

        let downloading = ACF.replace("\"StateFlags\"\t\t\"4\"", "\"StateFlags\"\t\t\"1026\"");
        assert!(parse_appmanifest(&downloading, steamapps).is_none());
        let tool = ACF
            .replace("1086940", "1493710")
            .replace("Baldur's Gate 3", "Proton Experimental");
        assert!(parse_appmanifest(&tool, steamapps).is_none());
    }

    #[test]
    fn steam_libraries_on_disk() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Steam");
        let lib2 = tmp.path().join("Lib2");
        std::fs::create_dir_all(root.join("steamapps")).unwrap();
        std::fs::create_dir_all(lib2.join("steamapps")).unwrap();
        std::fs::write(
            root.join("steamapps/libraryfolders.vdf"),
            format!(
                "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
                // Steam escapes backslashes in its VDF files.
                lib2.display().to_string().replace('\\', "\\\\")
            ),
        )
        .unwrap();
        std::fs::write(lib2.join("steamapps/appmanifest_1086940.acf"), ACF).unwrap();
        let games = steam_games(&[root]);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].name, "Baldur's Gate 3");
    }

    #[test]
    fn desktop_shortcut_matches_launcher_game() {
        use crate::scanner::{Candidate, ShortcutInfo, ShortcutKind};
        let cand = |title: &str, platform, id: Option<&str>, likely| Candidate {
            path: format!("C:/Users/x/Desktop/{title}.url"),
            file_name: format!("{title}.url"),
            title: title.into(),
            kind: ShortcutKind::Url,
            info: ShortcutInfo::default(),
            platform,
            platform_id: id.map(Into::into),
            likely_game: likely,
        };
        let mut g = crate::model::Game {
            id: 1,
            name: "ELDEN RING".into(),
            platform: Platform::Steam,
            platform_id: Some("1245620".into()),
            shortcut_path: String::new(),
            original_path: None,
            journal_id: None,
            launch_target: None,
            launch_args: None,
            source: crate::model::GameSource::Connector,
            installed: true,
            install_dir: None,
            process_exe: None,
            cover_path: None,
            hero_path: None,
            added_at: 0,
            last_played: None,
            play_count: 0,
            playtime_secs: 0,
            favorite: false,
            hidden: false,
            genre: None,
            release_year: None,
            developer: None,
            summary: None,
            tags: vec![],
            collections: vec![],
            bookmarks: Vec::new(),
            launch_with_bookmarks: false,
        };
        assert!(shortcut_matches(
            &cand(
                "Elden Ring Shortcut",
                Platform::Steam,
                Some("1245620"),
                true
            ),
            &g
        ));
        assert!(shortcut_matches(
            &cand("Elden Ring", Platform::Other, None, true),
            &g
        ));
        assert!(!shortcut_matches(
            &cand("Elden Ring", Platform::Other, None, false),
            &g
        ));
        assert!(!shortcut_matches(
            &cand("Hades II", Platform::Steam, Some("1145350"), true),
            &g
        ));
        g.platform_id = None;
        assert!(!shortcut_matches(
            &cand("Other", Platform::Steam, Some("1245620"), true),
            &g
        ));
    }

    #[test]
    fn store_copy_beats_publisher_launcher() {
        let g = |platform, id: &str, name: &str, dir: &str, exe: Option<&str>| InstalledGame {
            platform,
            platform_id: id.into(),
            name: name.into(),
            install_dir: Some(dir.into()),
            launch: Launch::Url { url: String::new() },
            process_exe: exe.map(Into::into),
            from_folder: false,
        };
        let found = vec![
            g(
                Platform::Steam,
                "1222700",
                "A Way Out",
                r"D:\SteamLibrary\steamapps\common\A Way Out",
                None,
            ),
            g(
                Platform::Ea,
                "awo",
                "A Way Out",
                r"d:/steamlibrary/steamapps/common/a way out/",
                Some("AWayOut.exe"),
            ),
            g(
                Platform::Epic,
                "Sugar",
                "Rocket League",
                r"C:\Epic\rocketleague",
                None,
            ),
            g(
                Platform::Ubisoft,
                "13504",
                "Assassin's Creed Mirage",
                r"C:\Ubisoft\ACM",
                None,
            ),
            g(
                Platform::Ea,
                "fc25",
                "EA SPORTS FC 25",
                r"C:\EA Games\FC25",
                None,
            ),
            g(Platform::Battlenet, "Fen", "Rocket League", r"C:\x", None),
        ];
        let kept = drop_store_duplicates(found);
        let names: Vec<_> = kept.iter().map(|g| (g.platform, g.name.as_str())).collect();
        assert_eq!(kept.len(), 5);
        assert!(!names.contains(&(Platform::Ea, "A Way Out")));
        let awo = kept.iter().find(|g| g.name == "A Way Out").unwrap();
        assert_eq!(awo.platform, Platform::Steam);
        assert_eq!(awo.process_exe.as_deref(), Some("AWayOut.exe"));
        // Only EA/Ubisoft are folded into a store copy.
        assert!(names.contains(&(Platform::Battlenet, "Rocket League")));
    }

    #[test]
    fn ea_installerdata() {
        let xml = r#"<game><contentIDs><contentID>196216</contentID></contentIDs>
            <runtime><launcher><filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\EA Games\Battlefield 6\Install Dir]bf6.exe</filePath></launcher></runtime></game>"#;
        assert_eq!(ea_exe_from_installerdata(xml).as_deref(), Some("bf6.exe"));
        assert_eq!(ea_content_id(xml).as_deref(), Some("196216"));
        assert!(ea_exe_from_installerdata("<game/>").is_none());
    }

    #[test]
    fn battlenet_codes() {
        assert_eq!(battlenet_code("Diablo IV"), Some("Fen"));
        assert_eq!(battlenet_code("World of Warcraft"), Some("WoW"));
        assert_eq!(battlenet_code("Overwatch"), Some("Pro"));
        assert_eq!(battlenet_code("Some Other Game"), None);
        let entries = vec![
            UninstallEntry {
                name: "Diablo IV".into(),
                publisher: "Blizzard Entertainment".into(),
                install_location: "C:\\Program Files (x86)\\Diablo IV".into(),
            },
            UninstallEntry {
                name: "Battle.net".into(),
                publisher: "Blizzard Entertainment".into(),
                install_location: "C:\\Program Files (x86)\\Battle.net".into(),
            },
        ];
        let games = battlenet_games(&entries);
        assert_eq!(games.len(), 1);
        assert_eq!(
            games[0].launch,
            Launch::Url {
                url: "battlenet://Fen".into()
            }
        );
    }

    #[test]
    fn riot_on_disk() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        let game_dir = data.join("VALORANT/live");
        std::fs::create_dir_all(&game_dir).unwrap();
        std::fs::create_dir_all(data.join("Metadata/valorant.live")).unwrap();
        std::fs::create_dir_all(data.join("Metadata/riot_client.live")).unwrap();
        std::fs::write(
            data.join("RiotClientInstalls.json"),
            r#"{"rc_default": "C:/Riot Games/Riot Client/RiotClientServices.exe"}"#,
        )
        .unwrap();
        std::fs::write(
            data.join("Metadata/valorant.live/valorant.live.product_settings.yaml"),
            format!(
                "product_install_full_path: \"{}\"\nproduct_install_root: \"C:/Riot Games\"\n",
                game_dir.display()
            ),
        )
        .unwrap();
        let games = riot_games(data);
        assert_eq!(games.len(), 1);
        let g = &games[0];
        assert_eq!(g.name, "VALORANT");
        assert_eq!(
            g.process_exe.as_deref(),
            Some("VALORANT-Win64-Shipping.exe")
        );
        assert_eq!(
            g.launch,
            Launch::Exe {
                path: native_path("C:/Riot Games/Riot Client/RiotClientServices.exe"),
                args: "--launch-product=valorant --launch-patchline=live".into()
            }
        );
        assert_eq!(riot_name("2xko_beta"), "2xko Beta");
    }

    fn game(id: i64, name: &str, platform: Platform, pid: Option<&str>) -> Game {
        Game {
            id,
            name: name.into(),
            platform,
            platform_id: pid.map(Into::into),
            shortcut_path: String::new(),
            original_path: None,
            journal_id: None,
            launch_target: None,
            launch_args: None,
            source: crate::model::GameSource::Desktop,
            installed: true,
            install_dir: None,
            process_exe: None,
            cover_path: None,
            hero_path: None,
            added_at: 0,
            last_played: None,
            play_count: 0,
            playtime_secs: 0,
            favorite: false,
            hidden: false,
            genre: None,
            release_year: None,
            developer: None,
            summary: None,
            tags: vec![],
            collections: vec![],
            bookmarks: Vec::new(),
            launch_with_bookmarks: false,
        }
    }

    #[test]
    fn matches_library_games() {
        let found = parse_appmanifest(ACF, Path::new("x")).unwrap();
        let by_id = vec![game(1, "BG3", Platform::Steam, Some("1086940"))];
        assert_eq!(match_existing(&found, &by_id).map(|g| g.id), Some(1));
        let by_name = vec![game(2, "Baldur's Gate 3", Platform::Other, None)];
        assert_eq!(match_existing(&found, &by_name).map(|g| g.id), Some(2));
        let other = vec![game(3, "Baldur's Gate 3", Platform::Epic, Some("x"))];
        assert!(match_existing(&found, &other).is_none());
    }

    #[test]
    fn unreadable_launchers_do_not_uninstall_games() {
        let connector = |id, name: &str, platform| Game {
            source: GameSource::Connector,
            ..game(id, name, platform, Some(name))
        };
        let games = vec![
            connector(1, "1086940", Platform::Steam),
            connector(2, "2", Platform::Steam),
            connector(3, "3", Platform::Epic),
            // Imported from the desktop: not the launchers' business.
            game(4, "4", Platform::Steam, Some("4")),
        ];
        let mut scan = Scan {
            games: vec![parse_appmanifest(ACF, Path::new("x")).unwrap()],
            unreadable: vec![Platform::Epic],
            ..Default::default()
        };
        let ids =
            |scan: &Scan| -> Vec<i64> { uninstalled(scan, &games).iter().map(|g| g.id).collect() };
        assert_eq!(ids(&scan), [2]);
        scan.unreadable.clear();
        assert_eq!(ids(&scan), [2, 3]);
    }
}
