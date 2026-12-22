//! Reads what the Epic Games Launcher has installed.
//!
//! There are two launchers with different data:
//! - the classic one keeps a JSON manifest (`.item`) per install in
//!   `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests`,
//! - the rewritten one (`eglv2`) appends every change to
//!   `%LOCALAPPDATA%\com.epicgames.eglv2\installations.jsonl` and removes the
//!   classic launcher with its folder when it is set up.
//!
//! The ids (`namespace:catalogItem:appName`) are the same in both.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use crate::connectors::{InstalledGame, Launch};
use crate::model::Platform;
use crate::util::file_name_of;

/// Where the launchers keep their data.
#[derive(Debug, Clone, Default)]
pub struct EpicPaths {
    /// Data folder of the classic launcher.
    pub classic: Option<PathBuf>,
    /// Data folder of the rewritten launcher.
    pub v2: Option<PathBuf>,
}

impl EpicPaths {
    /// The folders on this PC. Empty on anything but Windows.
    pub fn system() -> Self {
        if !cfg!(windows) {
            return Self::default();
        }
        let program_data = std::env::var_os("ProgramData")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        Self {
            classic: Some(program_data.join(r"Epic\EpicGamesLauncher\Data")),
            v2: dirs::data_local_dir().map(|d| d.join("com.epicgames.eglv2")),
        }
    }

    /// Catalog caches with names and store art, the rewritten launcher first.
    pub fn catalogs(&self) -> Vec<PathBuf> {
        let v2 = self.v2.as_ref().map(|d| v2_catalog(d));
        let classic = self
            .classic
            .as_ref()
            .map(|d| d.join("Catalog").join("catcache.bin"));
        v2.into_iter().chain(classic).collect()
    }
}

fn v2_catalog(dir: &Path) -> PathBuf {
    dir.join("cache").join("prod").join("catalog-cache.json")
}

/// The installed games of both launchers.
#[derive(Debug, Clone, Default)]
pub struct EpicInstalls {
    pub games: Vec<InstalledGame>,
    /// Whether the list can be trusted to be complete. If not, a game missing
    /// from `games` may well be installed.
    pub complete: bool,
}

pub fn installs(paths: &EpicPaths) -> EpicInstalls {
    let log = paths
        .v2
        .as_ref()
        .map_or(Log::Missing, |d| read_log(&d.join("installations.jsonl")));
    let (records, log_ok) = match log {
        Log::Missing => (HashMap::new(), None),
        Log::Read { records, intact } => (records, Some(intact)),
    };

    let mut games = Vec::new();
    if records.values().any(Record::is_installed_game) {
        let catalog = paths
            .v2
            .as_ref()
            .map(|d| read_catalog(&v2_catalog(d)))
            .unwrap_or_default();
        games.extend(records.values().filter_map(|r| r.to_game(&catalog)));
    }

    // Manifests the classic launcher left behind can be outdated: whatever
    // the log knows about an install (also that it is gone) wins.
    let mut classic_found = false;
    if let Some(dir) = paths.classic.as_ref().map(|d| d.join("Manifests"))
        && let Ok(entries) = std::fs::read_dir(dir)
    {
        classic_found = true;
        for entry in entries.flatten() {
            if entry.path().extension().is_none_or(|x| x != "item") {
                continue;
            }
            if let Ok(bytes) = std::fs::read(entry.path())
                && let Ok(item) = serde_json::from_slice::<Item>(&bytes)
                && !records.contains_key(&item.installation_guid.to_uppercase())
            {
                games.extend(item.to_game());
            }
        }
    }

    games.sort_by(|a, b| a.platform_id.cmp(&b.platform_id));
    games.dedup_by(|a, b| a.platform_id.eq_ignore_ascii_case(&b.platform_id));
    EpicInstalls {
        games,
        complete: log_ok.unwrap_or(classic_found),
    }
}

fn game(id: [&str; 3], name: String, dir: &str, exe: &str) -> InstalledGame {
    let id = id.join(":");
    let url = format!(
        "com.epicgames.launcher://apps/{}?action=launch&silent=true",
        id.replace(':', "%3A")
    );
    InstalledGame {
        platform: Platform::Epic,
        platform_id: id,
        name,
        install_dir: Some(dir.to_string()),
        launch: Launch::Url { url },
        process_exe: (!exe.is_empty()).then(|| file_name_of(exe).to_string()),
        from_folder: false,
    }
}

/// `.egstore\<installation>.mancpn`, which the launcher puts into the
/// folder of an install.
#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Component {
    app_name: String,
    catalog_item_id: String,
    catalog_namespace: String,
}

/// The game installed in `dir`, going by its `.egstore` folder. The files in
/// there have no name, so that is the folder's.
pub fn game_in(dir: &Path, egstore: &Path) -> Option<InstalledGame> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(egstore)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "mancpn"))
        .collect();
    // Add-ons live in the same folder; the game was there first.
    files.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    let c = files.iter().find_map(|p| {
        let c: Component = serde_json::from_slice(&std::fs::read(p).ok()?).ok()?;
        (!c.app_name.is_empty() && !c.catalog_namespace.is_empty()).then_some(c)
    })?;
    let dir = dir.to_string_lossy();
    Some(game(
        [&c.catalog_namespace, &c.catalog_item_id, &c.app_name],
        file_name_of(&dir).to_string(),
        &dir,
        "",
    ))
}

// ---- Classic launcher ---------------------------------------------------------

/// One `.item` manifest.
#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Item {
    installation_guid: String,
    app_name: String,
    display_name: String,
    install_location: String,
    launch_executable: String,
    catalog_namespace: String,
    catalog_item_id: String,
    main_game_app_name: String,
    app_categories: Vec<String>,
    #[serde(rename = "bIsIncompleteInstall")]
    incomplete: bool,
}

impl Item {
    /// Skips DLCs, engines/tools and broken installs.
    fn to_game(&self) -> Option<InstalledGame> {
        let is_game =
            self.app_categories.is_empty() || self.app_categories.iter().any(|c| c == "games");
        let is_dlc =
            !self.main_game_app_name.is_empty() && self.main_game_app_name != self.app_name;
        if self.incomplete
            || !is_game
            || is_dlc
            || self.app_name.is_empty()
            || self.install_location.is_empty()
        {
            return None;
        }
        let name = if self.display_name.is_empty() {
            &self.app_name
        } else {
            &self.display_name
        };
        Some(game(
            [
                &self.catalog_namespace,
                &self.catalog_item_id,
                &self.app_name,
            ],
            name.clone(),
            &self.install_location,
            &self.launch_executable,
        ))
    }
}

// ---- Rewritten launcher -------------------------------------------------------

/// One line of `installations.jsonl`: the state of an install after a change.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Record {
    /// Missing in the header line only.
    installation_id: Option<String>,
    /// Set on add-ons, which are installed into their game.
    parent_installation_id: Option<String>,
    deleted: bool,
    complete: bool,
    /// The installed version; missing until the first download is done.
    /// (In the header line it is the format's version, a number.)
    version: Option<Value>,
    dir: String,
    namespace: String,
    item_id: String,
    artifact_id: String,
    launch_executable: String,
}

impl Record {
    fn is_installed_game(&self) -> bool {
        // `complete` is also false while an installed game is being updated.
        let installed = !self.deleted && (self.complete || self.version.is_some());
        installed
            && self.parent_installation_id.is_none()
            && !self.artifact_id.is_empty()
            && !self.dir.is_empty()
    }

    fn to_game(&self, catalog: &HashMap<String, CatalogEntry>) -> Option<InstalledGame> {
        if !self.is_installed_game() {
            return None;
        }
        let entry = catalog.get(&self.item_id);
        if entry.is_some_and(|e| !e.is_game) {
            return None;
        }
        // The log has no names. Without the catalog the folder is the best guess.
        let name = entry
            .map(|e| e.title.as_str())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| file_name_of(self.dir.trim_end_matches(['\\', '/'])));
        Some(game(
            [&self.namespace, &self.item_id, &self.artifact_id],
            name.to_string(),
            &self.dir,
            &self.launch_executable,
        ))
    }
}

enum Log {
    Missing,
    Read {
        /// Last record per (uppercase) installation id.
        records: HashMap<String, Record>,
        /// Whether every line could be read.
        intact: bool,
    },
}

fn read_log(path: &Path) -> Log {
    match std::fs::read(path) {
        Ok(bytes) => parse_log(&String::from_utf8_lossy(&bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Log::Missing,
        Err(_) => Log::Read {
            records: HashMap::new(),
            intact: false,
        },
    }
}

fn parse_log(text: &str) -> Log {
    let mut records = HashMap::new();
    let mut lines = 0;
    let mut intact = true;
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        match serde_json::from_str::<Record>(line) {
            Ok(r) => {
                if let Some(id) = &r.installation_id {
                    records.insert(id.to_uppercase(), r);
                } else if lines > 0 {
                    intact = false;
                }
            }
            Err(_) => intact = false,
        }
        lines += 1;
    }
    Log::Read {
        records,
        // Even without any installs the launcher writes a header line.
        intact: intact && lines > 0,
    }
}

struct CatalogEntry {
    title: String,
    is_game: bool,
}

/// Names and kinds from `catalog-cache.json`, by catalog item id.
fn read_catalog(path: &Path) -> HashMap<String, CatalogEntry> {
    let json: Value = std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let Some(items) = json["items"].as_object() else {
        return HashMap::new();
    };
    items
        .iter()
        .map(|(id, entry)| {
            let item = &entry["item"];
            let is_dlc = item["mainGameItem"]["id"].as_str().is_some_and(|m| m != id);
            let is_game = item["categories"]
                .as_array()
                .is_none_or(|c| c.is_empty() || c.iter().any(|c| c["path"] == "games"));
            let entry = CatalogEntry {
                title: item["title"].as_str().unwrap_or_default().to_string(),
                is_game: is_game && !is_dlc,
            };
            (id.clone(), entry)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Fixture {
        _tmp: tempfile::TempDir,
        paths: EpicPaths,
    }

    impl Fixture {
        fn new() -> Self {
            let tmp = tempfile::tempdir().unwrap();
            let paths = EpicPaths {
                classic: Some(tmp.path().join("classic")),
                v2: Some(tmp.path().join("v2")),
            };
            Self { _tmp: tmp, paths }
        }

        fn log(&self, lines: &[Value]) {
            let mut text = json!({"version": 1, "entries": 0}).to_string() + "\n";
            for l in lines {
                text += &format!("{l}\n");
            }
            self.raw_log(&text);
        }

        fn raw_log(&self, text: &str) {
            let dir = self.paths.v2.as_ref().unwrap();
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join("installations.jsonl"), text).unwrap();
        }

        fn catalog(&self, items: Value) {
            let path = v2_catalog(self.paths.v2.as_ref().unwrap());
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, json!({"items": items}).to_string()).unwrap();
        }

        fn item(&self, guid: &str, item: &Value) {
            let dir = self.paths.classic.as_ref().unwrap().join("Manifests");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(format!("{guid}.item")), item.to_string()).unwrap();
        }

        fn names(&self) -> Vec<String> {
            let mut n: Vec<_> = installs(&self.paths)
                .games
                .into_iter()
                .map(|g| g.name)
                .collect();
            n.sort();
            n
        }
    }

    fn record(id: &str, name: &str) -> Value {
        json!({
            "installationId": id, "complete": true, "version": "1.0",
            "dir": format!("E:\\Games\\{name}"), "namespace": "ns",
            "itemId": format!("item-{name}"), "artifactId": name,
            "launchExecutable": format!("Bin/Win64/{name}.exe"),
        })
    }

    fn with(mut v: Value, changes: Value) -> Value {
        for (k, c) in changes.as_object().unwrap() {
            v[k] = c.clone();
        }
        v
    }

    fn manifest(guid: &str, name: &str) -> Value {
        json!({
            "InstallationGuid": guid, "AppName": name, "DisplayName": name,
            "InstallLocation": format!("E:\\Games\\{name}"),
            "LaunchExecutable": format!("Bin/Win64/{name}.exe"),
            "CatalogNamespace": "ns", "CatalogItemId": format!("item-{name}"),
            "AppCategories": ["public", "games", "applications"],
            "bIsIncompleteInstall": false
        })
    }

    #[test]
    fn both_launchers_give_the_same_game() {
        let old = Fixture::new();
        old.item("A1", &manifest("A1", "Alpha"));
        let new = Fixture::new();
        new.log(&[record("A1", "Alpha")]);
        let (old, new) = (installs(&old.paths), installs(&new.paths));
        assert!(old.complete && new.complete);
        assert_eq!(old.games, new.games);
        let g = &new.games[0];
        assert_eq!(g.platform_id, "ns:item-Alpha:Alpha");
        assert_eq!(g.process_exe.as_deref(), Some("Alpha.exe"));
        assert_eq!(
            g.launch,
            Launch::Url {
                url: "com.epicgames.launcher://apps/ns%3Aitem-Alpha%3AAlpha?action=launch&silent=true"
                    .into()
            }
        );
    }

    #[test]
    fn classic_manifests_skip_what_is_no_game() {
        let f = Fixture::new();
        let m = |guid| manifest(guid, guid);
        f.item("Game", &m("Game"));
        f.item(
            "Engine",
            &with(m("Engine"), json!({"AppCategories": ["engines"]})),
        );
        f.item("Dlc", &with(m("Dlc"), json!({"MainGameAppName": "Game"})));
        f.item(
            "Broken",
            &with(m("Broken"), json!({"bIsIncompleteInstall": true})),
        );
        assert_eq!(f.names(), ["Game"]);
    }

    #[test]
    fn last_log_line_wins() {
        let f = Fixture::new();
        let update = json!({"complete": false, "pendingVersion": "2.0"});
        let download = json!({"complete": false, "version": null, "pendingVersion": "1.0"});
        f.log(&[
            record("A1", "Kept"),
            record("B2", "Removed"),
            record("C3", "Updating"),
            with(record("D4", "Downloading"), download),
            with(record("E5", "Addon"), json!({"parentInstallationId": "A1"})),
            json!({"installationId": "B2", "deleted": true}),
            with(record("C3", "Updating"), update),
        ]);
        assert_eq!(f.names(), ["Kept", "Updating"]);
        assert!(installs(&f.paths).complete);
    }

    #[test]
    fn catalog_gives_names_and_kinds() {
        let f = Fixture::new();
        f.log(&[
            record("A1", "a1b2"),
            record("B2", "UE"),
            record("C3", "Addon"),
            record("D4", "Unknown"),
        ]);
        f.catalog(json!({
            "item-a1b2": {"item": {"title": "Alpha", "categories": [{"path": "games"}], "mainGameItem": null}},
            "item-UE": {"item": {"title": "Unreal Engine", "categories": [{"path": "engines"}]}},
            "item-Addon": {"item": {"title": "Addon", "categories": [{"path": "games"}],
                "mainGameItem": {"id": "item-a1b2"}}},
        }));
        assert_eq!(f.names(), ["Alpha", "Unknown"]);
    }

    #[test]
    fn log_wins_over_leftover_manifests() {
        let f = Fixture::new();
        f.item("A1", &manifest("A1", "Removed"));
        f.item("B2", &manifest("B2", "Both"));
        f.item("C3", &manifest("C3", "ClassicOnly"));
        f.log(&[
            json!({"installationId": "a1", "deleted": true}),
            record("B2", "Both"),
        ]);
        assert_eq!(f.names(), ["Both", "ClassicOnly"]);
    }

    #[test]
    fn unreadable_data_is_not_an_empty_library() {
        // No launcher data at all.
        let f = Fixture::new();
        assert!(!installs(&f.paths).complete);
        assert!(!installs(&EpicPaths::default()).complete);
        // Everything uninstalled: the header alone is a valid answer.
        f.log(&[]);
        assert!(installs(&f.paths).complete);
        f.raw_log("");
        assert!(!installs(&f.paths).complete);
        // A cut off line: the rest still counts.
        f.raw_log(&format!(
            "{{\"version\":1}}\n{}\n{{\"installationId\":\"B2\",",
            record("A1", "Alpha")
        ));
        let found = installs(&f.paths);
        assert_eq!(found.games.len(), 1);
        assert!(!found.complete);
    }
}
