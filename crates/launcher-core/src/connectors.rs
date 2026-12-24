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
use crate::error::{Error, Result};
use crate::folders::{Choice, GameFolder, process_exe_of, scan_folder};
use crate::locate::{riot_product_info, steam_roots, vdf_values};
use crate::model::{Game, GameSource, Platform};
use crate::msg;
use crate::util::{file_name_of, normalize_name, path_starts_with};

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
    /// The service it was detected as, if `platform` was corrected.
    #[serde(default)]
    pub store_platform: Option<Platform>,
    /// Store id (Steam AppID, Epic app name, Ubisoft id, Riot product, ...),
    /// or `dir:<folder>` for a game from a folder without one.
    pub platform_id: String,
    pub name: String,
    pub install_dir: Option<String>,
    pub launch: Launch,
    /// Game process for the playtime tracker, if known.
    pub process_exe: Option<String>,
    /// Exes to choose from, for games found by looking through a folder.
    #[serde(default)]
    pub exes: Vec<String>,
}

/// A found game to import, with what the user corrected.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pick {
    /// [`InstalledGame::key`] of the find.
    pub id: String,
    pub platform: Option<Platform>,
    pub exe: Option<String>,
}

impl InstalledGame {
    /// Identifies the game among everything a scan finds.
    pub fn key(&self) -> String {
        format!("{}:{}", self.store().as_str(), self.platform_id)
    }

    pub fn dir_id(dir: &str) -> String {
        let dir = dir.replace('/', "\\");
        format!("dir:{}", dir.trim_end_matches('\\').to_lowercase())
    }

    /// The id the store knows the game by, if any.
    pub fn store_id(&self) -> Option<&str> {
        (!self.platform_id.starts_with("dir:")).then_some(self.platform_id.as_str())
    }

    /// The service `platform_id` belongs to, whatever the user changed.
    pub fn store(&self) -> Platform {
        self.store_platform.unwrap_or(self.platform)
    }

    /// Whether no launcher vouches for it: it was found in one of the user's
    /// folders and starts through an exe.
    pub fn is_loose(&self) -> bool {
        !self.exes.is_empty()
    }

    /// Takes over what the user picked for the library game it belongs to, so
    /// importing it again changes nothing by itself.
    pub fn adopt(&mut self, known: &Game) {
        if !self.is_loose() || known.source != GameSource::Connector {
            return;
        }
        self.relabel(known.platform);
        if let (Some(exe), Some(dir)) = (&known.launch_target, &self.install_dir)
            && path_starts_with(exe, dir)
            && Path::new(exe).is_file()
        {
            self.pick_exe(exe);
            self.process_exe = known.process_exe.clone();
            if let Launch::Exe { args, .. } = &mut self.launch {
                *args = known.launch_args.clone().unwrap_or_default();
            }
        }
    }

    fn pick_exe(&mut self, exe: &str) {
        if !self.exes.iter().any(|e| e == exe) {
            self.exes.push(exe.to_string());
        }
        self.process_exe = process_exe_of(exe);
        self.launch = Launch::Exe {
            path: exe.to_string(),
            args: String::new(),
        };
    }

    /// Applies what the user corrected for a game that is not imported yet.
    pub fn choose(&mut self, choice: &Choice) {
        if let Some(platform) = choice.platform {
            self.relabel(platform);
        }
        let current = self.launch_parts().0;
        if let Some(exe) = choice.exe.as_deref()
            && exe != current
            && is_exe(exe)
        {
            self.pick_exe(exe);
        }
    }

    /// Shows the game under another service, keeping where it came from.
    pub fn relabel(&mut self, platform: Platform) {
        let store = self.store();
        self.platform = platform;
        self.store_platform = (store != platform).then_some(store);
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

fn is_exe(path: &str) -> bool {
    let path = Path::new(path);
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        && path.is_file()
}

/// The picked games as the last scan found them. Service and exe can only be
/// corrected for games from a folder, everything else comes from the scan.
pub fn picked(found: &[InstalledGame], picks: &[Pick]) -> Result<Vec<InstalledGame>> {
    let pick = |p: &Pick| {
        let mut game = found.iter().find(|g| g.key() == p.id)?.clone();
        if game.is_loose() {
            game.choose(&Choice {
                platform: p.platform,
                exe: p.exe.clone(),
            });
        }
        Some(game)
    };
    picks
        .iter()
        .map(|p| pick(p).ok_or_else(|| Error::Reason(msg!("Bitte die Launcher neu einlesen"))))
        .collect()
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
    /// Folders of the user that can't be read right now, e.g. on a drive that
    /// is not connected. The same goes for games in there.
    pub unreachable: Vec<String>,
}

/// All installed games of the given launchers and in the user's folders.
pub fn scan(platforms: &[Platform], folders: &[GameFolder]) -> Scan {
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
        uninstall_entries()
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
    let unreachable = add_folder_games(&mut out, folders);
    // One entry per store id.
    let mut seen = HashSet::new();
    out.retain(|g| seen.insert((g.store(), g.platform_id.to_lowercase())));
    let mut out = drop_store_duplicates(out);
    out.sort_by_key(|g| g.name.to_lowercase());
    Scan {
        games: out,
        unreadable,
        unreachable,
    }
}

/// Adds the games in the user's folders that are not in `games` yet. Returns
/// the folders that could not be read.
fn add_folder_games(games: &mut Vec<InstalledGame>, folders: &[GameFolder]) -> Vec<String> {
    let mut unreachable = Vec::new();
    // Folders may be nested: the settings of the inner one count.
    let mut folders: Vec<&GameFolder> = folders.iter().collect();
    folders.sort_by_key(|f| std::cmp::Reverse(f.path.len()));
    for folder in folders {
        let Some(found) = scan_folder(folder) else {
            unreachable.push(folder.path.clone());
            continue;
        };
        for g in found.games {
            let known = g.is_loose()
                && games
                    .iter()
                    .any(|k| match (&k.install_dir, &g.install_dir) {
                        (Some(a), Some(b)) => path_starts_with(a, b) || path_starts_with(b, a),
                        _ => false,
                    });
            if !known {
                games.push(g);
            }
        }
    }
    unreachable
}

/// Games bought on Steam or Epic that need a publisher launcher (EA App,
/// Ubisoft Connect) show up in both. The store copy wins: it starts the
/// publisher launcher itself. Matched by install folder, else by name.
pub fn drop_store_duplicates(games: Vec<InstalledGame>) -> Vec<InstalledGame> {
    let is_store = |p: Platform| matches!(p, Platform::Steam | Platform::Epic);
    let is_publisher = |p: Platform| matches!(p, Platform::Ea | Platform::Ubisoft);
    let dir_key = |g: &InstalledGame| {
        g.install_dir
            .as_deref()
            .map(|d| d.replace('/', "\\").trim_end_matches('\\').to_lowercase())
    };
    let (mut stores, rest): (Vec<_>, Vec<_>) = games.into_iter().partition(|g| is_store(g.store()));
    let mut out = Vec::new();
    for g in rest {
        if !is_publisher(g.store()) {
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
    let same_id = c.platform == g.store()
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
        out.extend(
            steam_library_games(&lib.join("steamapps"))
                .into_iter()
                .filter(|g| seen.insert(g.platform_id.clone())),
        );
    }
    out
}

/// The games of one library, given its `steamapps` folder.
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
        store_platform: None,
        exes: Vec::new(),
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
        .filter_map(|e| {
            let dir = Path::new(&e.install_location);
            let xml =
                std::fs::read_to_string(dir.join("__Installer").join("installerdata.xml")).ok()?;
            let exe = ea_exe_from_installerdata(&xml)?;
            let path = dir.join(&exe);
            Some(InstalledGame {
                platform: Platform::Ea,
                store_platform: None,
                exes: Vec::new(),
                platform_id: ea_content_id(&xml).unwrap_or_else(|| normalize_name(&e.name)),
                name: e.name.clone(),
                install_dir: Some(e.install_location.clone()),
                process_exe: Some(file_name_of(&exe).to_string()),
                launch: Launch::Exe {
                    path: path.to_string_lossy().into_owned(),
                    args: String::new(),
                },
            })
        })
        .collect()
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

pub fn ea_content_id(xml: &str) -> Option<String> {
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
                store_platform: None,
                exes: Vec::new(),
                platform_id: battlenet_code(&e.name)
                    .map(str::to_string)
                    .unwrap_or_else(|| normalize_name(&e.name)),
                name: e.name.clone(),
                install_dir: Some(e.install_location.clone()),
                launch,
                process_exe: None,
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
            store_platform: None,
            exes: Vec::new(),
            platform_id: product.to_string(),
            name: riot_name(product),
            install_dir: Some(install),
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

/// The library game a found game belongs to: same store id, same folder (if
/// one of them has no launcher to tell), or same platform and name (desktop
/// imports without id). A corrected platform makes no difference.
pub fn match_existing<'a>(found: &InstalledGame, games: &'a [Game]) -> Option<&'a Game> {
    games
        .iter()
        .find(|g| {
            g.store() == found.store()
                && matches!((g.platform_id.as_deref(), found.store_id()),
                    (Some(a), Some(b)) if a.eq_ignore_ascii_case(b))
        })
        .or_else(|| {
            let dir = found.install_dir.as_deref()?;
            games.iter().find(|g| {
                let loose = g.source == GameSource::Connector && g.platform_id.is_none();
                (loose || found.is_loose())
                    && g.install_dir
                        .as_deref()
                        .is_some_and(|d| path_starts_with(d, dir))
            })
        })
        .or_else(|| {
            let wanted = normalize_name(&found.name);
            games.iter().find(|g| {
                (g.store() == found.store() || g.store() == Platform::Other)
                    && normalize_name(&g.name) == wanted
            })
        })
}

/// Launcher games in the library that are no longer installed. Games of a
/// launcher or folder that could not be read are left alone.
pub fn uninstalled<'a>(scan: &Scan, games: &'a [Game]) -> Vec<&'a Game> {
    let seen: HashSet<i64> = scan
        .games
        .iter()
        .filter_map(|f| match_existing(f, games))
        .map(|g| g.id)
        .collect();
    games
        .iter()
        .filter(|g| g.source == GameSource::Connector && g.installed)
        .filter(|g| !seen.contains(&g.id) && !scan.unreadable.contains(&g.store()))
        .filter(|g| {
            let dir = g.install_dir.as_deref().unwrap_or_default();
            !scan.unreachable.iter().any(|f| path_starts_with(dir, f))
        })
        .filter(|g| !starts_from_own_folder(g))
        .collect()
}

/// Whether the game's own exe is still there. Such a game can be played even
/// if its folder is no longer in the settings.
fn starts_from_own_folder(g: &Game) -> bool {
    match (&g.launch_target, &g.install_dir) {
        (Some(exe), Some(dir)) => path_starts_with(exe, dir) && Path::new(exe).is_file(),
        _ => false,
    }
}

// ---- Windows registry -------------------------------------------------------

pub(crate) use os::uninstall_entries;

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
                    store_platform: None,
                    exes: Vec::new(),
                    launch: Launch::Url {
                        url: format!("uplay://launch/{id}/0"),
                    },
                    platform_id: id,
                    name,
                    install_dir: Some(dir),
                    process_exe: None,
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
            store_platform: None,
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
            status: Default::default(),
            notes: String::new(),
            size_bytes: None,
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
            store_platform: None,
            exes: Vec::new(),
            platform_id: id.into(),
            name: name.into(),
            install_dir: Some(dir.into()),
            launch: Launch::Url { url: String::new() },
            process_exe: exe.map(Into::into),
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
            store_platform: None,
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
            status: Default::default(),
            notes: String::new(),
            size_bytes: None,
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
            unreachable: Vec::new(),
        };
        let ids =
            |scan: &Scan| -> Vec<i64> { uninstalled(scan, &games).iter().map(|g| g.id).collect() };
        assert_eq!(ids(&scan), [2]);
        scan.unreadable.clear();
        assert_eq!(ids(&scan), [2, 3]);
    }

    /// A folder with one game, `Foo`, that no launcher knows.
    fn foo_folder() -> (tempfile::TempDir, GameFolder) {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("Foo")).unwrap();
        std::fs::write(tmp.path().join("Foo/Foo.exe"), "x").unwrap();
        let folder = GameFolder {
            id: 1,
            path: tmp.path().to_string_lossy().into_owned(),
            platform: None,
        };
        (tmp, folder)
    }

    #[test]
    fn folder_games_join_the_scan_once() {
        let (_tmp, folder) = foo_folder();
        let inner = GameFolder {
            id: 2,
            path: format!("{}/Foo", folder.path),
            platform: Some(Platform::Epic),
        };
        let s = scan(&[], &[folder.clone(), inner.clone()]);
        assert_eq!(s.games.len(), 1);
        // The inner folder's service counts.
        assert_eq!(s.games[0].platform, Platform::Epic);

        // A game a launcher reports is not listed again.
        let mut games = vec![parse_appmanifest(ACF, Path::new("x")).unwrap()];
        games[0].install_dir = Some(inner.path.to_uppercase());
        assert!(add_folder_games(&mut games, &[folder]).is_empty());
        assert_eq!(games.len(), 1);
    }

    #[test]
    fn choices_made_before_the_import_are_applied() {
        let (tmp, folder) = foo_folder();
        let other = tmp
            .path()
            .join("Foo/bar.exe")
            .to_string_lossy()
            .into_owned();
        let lib = crate::library::Library::open_in_memory().unwrap();
        let mut g = scan(&[], &[folder]).games.remove(0);
        // Picked one after the other: neither resets the other.
        std::fs::write(&other, "x").unwrap();
        lib.save_folder_choice(&g.platform_id, Some(Platform::Ea), None)
            .unwrap();
        lib.save_folder_choice(&g.platform_id, None, Some(&other))
            .unwrap();
        g.choose(&lib.folder_choices().unwrap()[&g.platform_id]);
        assert_eq!(g.platform, Platform::Ea);
        assert_eq!(g.store(), Platform::Other);
        assert_eq!(g.launch_parts().0, other);
        assert_eq!(g.process_exe.as_deref(), Some("bar.exe"));
        assert_eq!(g.exes.len(), 2);
    }

    #[test]
    fn imports_only_what_was_found() {
        let (tmp, folder) = foo_folder();
        let steam = parse_appmanifest(ACF, Path::new("x")).unwrap();
        let mut found = scan(&[], &[folder]).games;
        found.push(steam.clone());
        let pick = |g: &InstalledGame, exe: &Path| Pick {
            id: g.key(),
            platform: Some(Platform::Ea),
            exe: Some(exe.to_string_lossy().into_owned()),
        };
        let exe = tmp.path().join("Foo/other.exe");
        std::fs::write(&exe, "x").unwrap();
        let script = tmp.path().join("Foo/other.bat");
        std::fs::write(&script, "x").unwrap();

        let games = picked(&found, &[pick(&found[0], &exe), pick(&steam, &exe)]).unwrap();
        assert_eq!(games[0].platform, Platform::Ea);
        assert_eq!(games[0].launch_parts().0, exe.to_string_lossy());
        // Steam knows its games better.
        assert_eq!(games[1], steam);
        for path in [&script, &tmp.path().join("missing.exe")] {
            let game = picked(&found, &[pick(&found[0], path)]).unwrap().remove(0);
            assert_eq!(game.launch, found[0].launch);
        }
        assert!(picked(&found, &[Pick::default()]).is_err());
    }

    #[test]
    fn games_on_a_missing_drive_stay_installed() {
        let (tmp, folder) = foo_folder();
        let found = scan(&[], std::slice::from_ref(&folder)).games.remove(0);
        let (target, _) = found.launch_parts();
        let foo = Game {
            source: GameSource::Connector,
            install_dir: found.install_dir.clone(),
            launch_target: Some(target),
            ..game(1, "Renamed", Platform::Steam, None)
        };
        let games = vec![foo];
        assert_eq!(match_existing(&found, &games).map(|g| g.id), Some(1));
        // Folder taken out of the settings, game still there.
        assert!(uninstalled(&scan(&[], &[]), &games).is_empty());
        std::fs::remove_dir_all(tmp.path().join("Foo")).unwrap();
        assert_eq!(
            uninstalled(&scan(&[], std::slice::from_ref(&folder)), &games).len(),
            1
        );
        drop(tmp);
        let s = scan(&[], std::slice::from_ref(&folder));
        assert_eq!(s.unreachable, [folder.path]);
        assert!(uninstalled(&s, &games).is_empty());
    }

    #[test]
    fn a_corrected_service_does_not_lose_the_launcher() {
        let found = parse_appmanifest(ACF, Path::new("x")).unwrap();
        let games = vec![Game {
            platform: Platform::Epic,
            store_platform: Some(Platform::Steam),
            source: GameSource::Connector,
            ..game(1, "BG3", Platform::Steam, Some("1086940"))
        }];
        assert_eq!(match_existing(&found, &games).map(|g| g.id), Some(1));
    }
}
