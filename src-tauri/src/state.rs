use std::path::PathBuf;
use std::sync::Mutex;

use launcher_core::artwork::ArtClient;
use launcher_core::backup::Backups;
use launcher_core::bookmarks::LaunchGate;
use launcher_core::covers::CoverStore;
use launcher_core::importer::Importer;
use launcher_core::library::Library;
use launcher_core::playtime::Tracker;
use launcher_core::secrets::SecretStore;

pub struct AppState {
    pub lib: Mutex<Library>,
    pub importer: Importer,
    pub art: ArtClient,
    pub secrets: SecretStore,
    pub tracker: Mutex<Tracker>,
    pub launches: LaunchGate,
    pub backups: Backups,
    /// Why the library could not be opened. While set, `lib` is an empty
    /// stand-in and the interface only offers to restore a backup.
    pub problem: Mutex<Option<String>>,
    pub data_dir: PathBuf,
}

impl AppState {
    pub fn init(version: &str) -> Result<Self, Box<dyn std::error::Error>> {
        // %APPDATA%\PRVDS\GameLauncher on Windows.
        let data_dir = dirs::data_dir()
            .ok_or("Kein Datenordner gefunden")?
            .join("PRVDS")
            .join("GameLauncher");
        std::fs::create_dir_all(data_dir.join("covers"))?;
        crate::logs::init(data_dir.join("logs"), version);
        let importer = Importer::new(data_dir.join("Shortcuts"), data_dir.join("journal.json"))?;
        let report = importer.recover()?;
        if !report.completed.is_empty() || !report.rolled_back.is_empty() {
            log::info!(
                "Import-Journal repariert: {} abgeschlossen, {} zurückgenommen",
                report.completed.len(),
                report.rolled_back.len()
            );
        }
        let backups = Backups::new(data_dir.join("backups"));
        let (lib, problem) =
            match Library::open_backed_up(&data_dir.join("library.db"), Some(&backups)) {
                Ok(lib) => (lib, None),
                Err(e) => {
                    log::error!("Bibliothek lässt sich nicht öffnen: {e}");
                    (Library::open_in_memory()?, Some(e.to_string()))
                }
            };
        let mut tracker = Tracker::new();
        tracker.resume(lib.open_sessions()?);
        let secrets = SecretStore::new(&data_dir);
        let keys = secrets.load();
        crate::logs::hide_keys(&keys);
        let art = ArtClient::new(keys);
        Ok(Self {
            lib: Mutex::new(lib),
            importer,
            art,
            secrets,
            tracker: Mutex::new(tracker),
            launches: LaunchGate::default(),
            backups,
            problem: Mutex::new(problem),
            data_dir,
        })
    }

    pub fn library_path(&self) -> PathBuf {
        self.data_dir.join("library.db")
    }

    pub fn covers(&self) -> CoverStore<'_> {
        CoverStore {
            lib: &self.lib,
            dir: self.covers_dir(),
        }
    }

    pub fn covers_dir(&self) -> PathBuf {
        self.data_dir.join("covers")
    }

    pub fn backgrounds_dir(&self) -> PathBuf {
        self.data_dir.join("backgrounds")
    }
}
