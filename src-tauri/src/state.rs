use std::path::PathBuf;
use std::sync::Mutex;

use launcher_core::artwork::ArtClient;
use launcher_core::backup::Backups;
use launcher_core::bookmarks::LaunchGate;
use launcher_core::connectors::InstalledGame;
use launcher_core::covers::CoverStore;
use launcher_core::error::Message;
use launcher_core::importer::{Importer, JournalDamage};
use launcher_core::library::Library;
use launcher_core::playtime::Tracker;
use launcher_core::scanner;
use launcher_core::secrets::SecretStore;
use launcher_core::shortcuts::Shortcuts;

/// What the user should know about the import journal after the start.
#[derive(Debug, Clone, Copy, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum JournalNotice {
    RestoredCopy,
    Lost,
    /// It could not even be read, e.g. for lack of rights.
    Unreadable,
}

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
    pub problem: Mutex<Option<Message>>,
    /// Shown once, then cleared.
    pub journal_notice: Mutex<Option<JournalNotice>>,
    /// What the last look into the launchers found, to import from.
    pub found: Mutex<Vec<InstalledGame>>,
    pub data_dir: PathBuf,
}

impl AppState {
    /// Starts logging and opens the app's data.
    pub fn init(version: &str) -> Result<Self, Box<dyn std::error::Error>> {
        // %APPDATA%\PRVDS\GameLauncher on Windows.
        let data_dir = dirs::data_dir()
            .ok_or("Kein Datenordner gefunden")?
            .join("PRVDS")
            .join("GameLauncher");
        std::fs::create_dir_all(&data_dir)?;
        crate::logs::init(data_dir.join("logs"), version);
        Self::open(data_dir)
    }

    /// A library that can't be opened or a damaged journal is no error here:
    /// the interface tells about it (`problem`, `journal_notice`).
    pub fn open(data_dir: PathBuf) -> Result<Self, Box<dyn std::error::Error>> {
        std::fs::create_dir_all(data_dir.join("covers"))?;
        let importer = Importer::new(data_dir.join("Shortcuts"), data_dir.join("journal.json"))?;
        let journal_notice = recover_journal(&importer);
        let backups = Backups::new(data_dir.join("backups"));
        let (lib, problem) =
            match Library::open_backed_up(&data_dir.join("library.db"), Some(&backups)) {
                Ok(lib) => (lib, None),
                Err(e) => {
                    log::error!("Bibliothek lässt sich nicht öffnen: {e}");
                    (Library::open_in_memory()?, Some(e.message()))
                }
            };
        let mut tracker = Tracker::new();
        tracker.resume(lib.open_sessions()?);
        let secrets = SecretStore::new(&data_dir);
        let keys = secrets.load();
        crate::logs::hide_keys(&keys);
        let art = ArtClient::new(keys);
        let state = Self {
            lib: Mutex::new(lib),
            importer,
            art,
            secrets,
            tracker: Mutex::new(tracker),
            launches: LaunchGate::default(),
            backups,
            problem: Mutex::new(problem),
            journal_notice: Mutex::new(journal_notice),
            found: Mutex::default(),
            data_dir,
        };
        if state.problem.lock().unwrap().is_none() {
            state.rebuild_journal(&state.lib.lock().unwrap());
        }
        Ok(state)
    }

    /// Makes up for journal entries that were lost. Only with the real
    /// library: its games tell which entry a shortcut belongs to.
    pub fn rebuild_journal(&self, lib: &Library) {
        let desktop = scanner::desktop_dirs().into_iter().next();
        let added = lib
            .games()
            .and_then(|games| self.importer.rebuild(&games, desktop.as_deref()));
        match added {
            Ok(0) => {}
            Ok(n) => log::warn!("Import-Journal ergänzt: {n} Einträge"),
            Err(e) => log::error!("Import-Journal konnte nicht ergänzt werden: {e}"),
        }
    }

    pub fn library_path(&self) -> PathBuf {
        self.data_dir.join("library.db")
    }

    pub fn shortcuts(&self) -> Shortcuts<'_> {
        Shortcuts {
            importer: &self.importer,
            covers: self.covers(),
        }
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

/// A journal that can't be used must not keep the app from starting.
fn recover_journal(importer: &Importer) -> Option<JournalNotice> {
    match importer.recover() {
        Ok(report) => {
            if !report.completed.is_empty() || !report.rolled_back.is_empty() {
                log::info!(
                    "Import-Journal repariert: {} abgeschlossen, {} zurückgenommen",
                    report.completed.len(),
                    report.rolled_back.len()
                );
            }
            report.damage.map(|d| match d {
                JournalDamage::RestoredCopy => JournalNotice::RestoredCopy,
                JournalDamage::Lost => JournalNotice::Lost,
            })
        }
        Err(e) => {
            log::error!("Import-Journal nicht lesbar: {e}");
            Some(JournalNotice::Unreadable)
        }
    }
}
