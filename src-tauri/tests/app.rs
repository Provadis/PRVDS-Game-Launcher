//! The state behind the commands, without a window: what a start does with the
//! files it finds, and commands called like the interface does.

use std::path::Path;

use launcher_core::backup::Reason;
use launcher_core::connectors::{InstalledGame, Launch};
use launcher_core::library::Library;
use launcher_core::model::{GamePatch, Platform};
use launcher_core::playtime::{Matcher, ProcInfo, TrackerEvent};
use launcher_core::query::GameQuery;
use launcher_core::util::now;
use prvds_game_launcher_lib::commands::{games, launch};
use prvds_game_launcher_lib::state::{AppState, JournalNotice};
use prvds_game_launcher_lib::{backups, updates};
use tauri::Manager;
use tauri::test::{MockRuntime, mock_app};

fn start(dir: &Path) -> tauri::App<MockRuntime> {
    let app = mock_app();
    app.manage(AppState::open(dir.to_owned()).unwrap());
    app
}

/// Adds a game as if it had been imported from a launcher.
fn add_game(app: &tauri::App<MockRuntime>, name: &str) -> i64 {
    let found = InstalledGame {
        platform: Platform::Steam,
        store_platform: None,
        platform_id: name.into(),
        name: name.into(),
        install_dir: None,
        launch: Launch::Url {
            url: format!("steam://rungameid/{name}"),
        },
        process_exe: None,
        exes: Vec::new(),
    };
    let state = app.state::<AppState>();
    let lib = state.lib.lock().unwrap();
    lib.import_found(&[found]).unwrap()[0].0.id
}

#[test]
fn a_first_start_makes_its_folders_and_an_empty_library() {
    let dir = tempfile::tempdir().unwrap();
    let app = start(dir.path());
    assert!(dir.path().join("library.db").exists());
    assert!(dir.path().join("covers").is_dir());
    assert!(games::list_games(app.state()).unwrap().is_empty());
    assert_eq!(backups::startup_problem(app.state()), None);
    assert!(backups::journal_notice(app.state()).is_none());
}

#[test]
fn games_are_still_there_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let app = start(dir.path());
    let id = add_game(&app, "Ori");
    drop(app);
    let app = start(dir.path());
    assert_eq!(games::get_game(app.state(), id).unwrap().name, "Ori");
}

#[test]
fn a_broken_library_is_reported_and_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("library.db");
    std::fs::write(&file, "das ist keine Datenbank, nur etwas Text".repeat(200)).unwrap();
    let before = std::fs::read(&file).unwrap();
    let app = start(dir.path());
    assert!(backups::startup_problem(app.state()).is_some());
    assert!(games::list_games(app.state()).unwrap().is_empty());
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

#[test]
fn a_damaged_journal_is_mentioned_once() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("journal.json"), "{ kaputt").unwrap();
    let app = start(dir.path());
    let notice = backups::journal_notice(app.state());
    assert!(matches!(notice, Some(JournalNotice::Lost)));
    assert!(backups::journal_notice(app.state()).is_none());
}

#[test]
fn a_running_session_goes_on_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let app = start(dir.path());
    let game_id = add_game(&app, "Ori");
    let started = TrackerEvent::Started {
        game_id,
        at: now(),
        detected: false,
        resumed: false,
        duration_secs: 0,
    };
    app.state::<AppState>()
        .lib
        .lock()
        .unwrap()
        .track(&started)
        .unwrap();
    drop(app);
    let app = start(dir.path());
    let state = app.state::<AppState>();
    let mut tracker = state.tracker.lock().unwrap();
    let matcher = Matcher {
        install_dir: None,
        exe_name: Some("ori.exe".into()),
    };
    tracker.set_library([(game_id, matcher)]);
    let process = ProcInfo {
        pid: 7,
        name: "ori.exe".into(),
        exe: None,
        started: None,
    };
    let events = tracker.tick(&[process], now());
    assert!(matches!(
        events[..],
        [TrackerEvent::Started { resumed: true, .. }]
    ));
}

#[test]
fn commands_change_and_find_games() {
    let dir = tempfile::tempdir().unwrap();
    let app = start(dir.path());
    let (ori, abzu) = (add_game(&app, "Ori"), add_game(&app, "Abzu"));
    let patch = GamePatch {
        install_dir: Some(Some("C:\\Ori".into())),
        favorite: Some(true),
        ..Default::default()
    };
    assert!(
        games::update_game(app.state(), ori, patch)
            .unwrap()
            .favorite
    );
    let empty = GamePatch {
        install_dir: Some(None),
        ..Default::default()
    };
    let game = games::update_game(app.state(), ori, empty).unwrap();
    assert_eq!(game.install_dir, None);
    assert!(game.favorite);

    let all = games::query_games(app.state(), GameQuery::default()).unwrap();
    assert_eq!(all, [abzu, ori]);
    let favorites = GameQuery {
        favorites_only: true,
        ..Default::default()
    };
    assert_eq!(games::query_games(app.state(), favorites).unwrap(), [ori]);
    assert!(games::get_game(app.state(), 999).is_err());
    assert!(!launch::cancel_launch(app.state()));
}

#[test]
fn settings_are_kept_and_go_into_backups() {
    let dir = tempfile::tempdir().unwrap();
    let app = start(dir.path());
    backups::set_pref(app.state(), "lang".into(), Some("en".into())).unwrap();
    let state = app.state::<AppState>();
    let made = state
        .backups
        .create_beside(&state.library_path(), Reason::Manual, now())
        .unwrap();
    backups::set_pref(app.state(), "lang".into(), None).unwrap();
    assert!(backups::get_prefs(app.state()).unwrap().is_empty());
    assert_eq!(backups::list_backups(app.state()).len(), 1);

    let mut lib = state.lib.lock().unwrap();
    state.backups.restore(&mut lib, &made.name, now()).unwrap();
    assert_eq!(lib.setting("lang").unwrap().as_deref(), Some("en"));
}

#[test]
fn each_update_channel_has_its_own_address() {
    assert!(updates::endpoint("dev").contains("/dev-latest/"));
    assert!(updates::endpoint("stable").contains("/releases/latest/"));
    // An unknown channel must never lead to test builds.
    assert_eq!(updates::endpoint("x"), updates::endpoint("stable"));
}

#[test]
fn the_empty_stand_in_is_never_written_to_disk() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("library.db"), vec![7; 8192]).unwrap();
    let app = start(dir.path());
    add_game(&app, "Ori");
    assert!(Library::open(&dir.path().join("library.db")).is_err());
}
