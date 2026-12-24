//! Whether the backend understands what the interface sends. The interface's
//! tests write its calls to `tests/contract/commands.json`.

use std::collections::{BTreeMap, BTreeSet};

use launcher_core::artwork::{ArtKind, ArtworkKeys};
use launcher_core::boards::Board;
use launcher_core::bookmarks::BookmarkInput;
use launcher_core::bulk::{BulkAction, BulkStep};
use launcher_core::connectors::{InstalledGame, Launch, Pick};
use launcher_core::library::Library;
use launcher_core::model::{GamePatch, Platform};
use launcher_core::query::{GameQuery, ViewDefinition};
use serde::de::DeserializeOwned;
use serde_json::Value;

/// Declares what each command takes. That this is what the commands really
/// take is checked against their source below.
macro_rules! commands {
    ($($cmd:ident { $($arg:ident: $ty:ty),* })*) => {
        /// Reads the arguments of a call like Tauri does.
        fn read(cmd: &str, args: &Value) {
            match cmd {
                $(stringify!($cmd) => {
                    let known: &[&str] = &[$(stringify!($arg)),*];
                    only_known(cmd, args, known);
                    $(argument::<$ty>(cmd, args, stringify!($arg));)*
                })*
                _ => panic!("{cmd} is not listed in this test"),
            }
        }

        fn declared() -> BTreeMap<&'static str, Vec<(&'static str, &'static str)>> {
            BTreeMap::from([$((stringify!($cmd), vec![$((stringify!($arg), stringify!($ty))),*])),*])
        }
    };
}

commands! {
    list_backups {}
    create_backup {}
    restore_backup { name: String }
    startup_problem {}
    journal_notice {}
    reopen_library { fresh: bool }
    get_prefs {}
    set_pref { key: String, value: Option<String> }
    check_art {}
    art_options { id: i64, kind: ArtKind }
    art_history { id: i64, kind: ArtKind }
    restore_art { id: i64, art_id: i64 }
    set_art_auto { id: i64, kind: ArtKind, auto: bool }
    set_art_from_url { id: i64, kind: ArtKind, url: String, source: String }
    set_art_from_file { id: i64, kind: ArtKind, path: String }
    set_cover_from_bytes {}
    reload_art { id: i64 }
    refresh_metadata { id: i64 }
    list_games {}
    query_games { query: GameQuery }
    get_game { id: i64 }
    update_game { id: i64, patch: GamePatch }
    suggestions { seed: u32 }
    bulk_edit { steps: Vec<BulkStep> }
    sessions { id: i64 }
    list_tags {}
    add_tag { id: i64, tag: String }
    remove_tag { id: i64, tag: String }
    list_collections {}
    create_collection { name: String }
    rename_collection { id: i64, name: String }
    delete_collection { id: i64 }
    set_in_collection { collection_id: i64, game_id: i64, member: bool }
    launch_game { id: i64, with_bookmarks: Option<bool> }
    cancel_launch {}
    running_games {}
    save_bookmark { game_id: i64, id: Option<i64>, bookmark: BookmarkInput }
    delete_bookmark { game_id: i64, id: i64 }
    open_bookmark { game_id: i64, id: i64 }
    scan_launchers { platforms: Vec<Platform> }
    import_launcher_games { picks: Vec<Pick> }
    sync_launchers {}
    list_game_folders {}
    add_game_folders { paths: Vec<String> }
    remove_game_folder { id: i64 }
    save_folder_choice { game: String, platform: Option<Platform>, exe: Option<String> }
    set_folder_platform { id: i64, platform: Option<Platform> }
    get_settings {}
    save_keys { keys: ArtworkKeys }
    open_data_folder {}
    scan_desktop {}
    import_shortcuts { paths: Vec<String> }
    orphaned_shortcuts {}
    adopt_shortcuts { ids: Vec<String> }
    return_shortcuts { ids: Vec<String> }
    tidy_desktop {}
    undo_import { id: i64 }
    can_put_back { id: i64 }
    remove_game { id: i64, without_shortcut: bool }
    restore_all {}
    list_views {}
    save_view { id: Option<i64>, name: String, definition: ViewDefinition }
    delete_view { id: i64 }
    list_boards {}
    create_board { name: String }
    save_board { board: Board }
    delete_board { id: i64 }
    import_background { path: String }
    log_ui { level: String, message: String }
    is_log_verbose {}
    set_log_verbose { on: bool }
    open_logs {}
    storage_report {}
    recheck_sizes {}
    open_install_dir { id: i64 }
    open_store { id: i64 }
    hide_window {}
    quit_app {}
    set_tray_texts { open: String, quit: String }
    get_autostart {}
    set_autostart { on: bool }
    check_update { channel: String }
    install_update {}
}

/// Tauri expects the names of arguments in camel case.
fn camel(name: &str) -> String {
    let mut parts = name.split('_');
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |name, part| {
        name + &part[..1].to_uppercase() + &part[1..]
    })
}

fn only_known(cmd: &str, args: &Value, known: &[&str]) {
    let known: Vec<String> = known.iter().map(|a| camel(a)).collect();
    // The bytes of an image are the body itself.
    for name in args.as_object().into_iter().flat_map(|o| o.keys()) {
        assert!(known.contains(name), "{cmd} takes no argument {name}");
    }
}

fn argument<T: DeserializeOwned>(cmd: &str, args: &Value, name: &str) -> T {
    let value = args.get(camel(name)).cloned().unwrap_or(Value::Null);
    let mut ignored = Vec::new();
    let read = serde_ignored::deserialize(value, |path| ignored.push(path.to_string()));
    assert!(ignored.is_empty(), "{cmd}: unknown {ignored:?} in {name}");
    read.unwrap_or_else(|e| panic!("{cmd}: {name} is not understood: {e}"))
}

fn calls() -> BTreeMap<String, Vec<Value>> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../tests/contract/commands.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The argument of one of the calls the interface makes.
fn sent<T: DeserializeOwned>(cmd: &str, call: usize, name: &str) -> (T, Value) {
    let args = &calls()[cmd][call];
    (argument(cmd, args, name), args[camel(name)].clone())
}

#[test]
fn every_call_is_understood() {
    for (cmd, calls) in calls() {
        for args in calls {
            read(&cmd, &args);
        }
    }
}

#[test]
fn the_interface_calls_exactly_the_commands_there_are() {
    let lib = include_str!("../src/lib.rs");
    let list = lib.split("generate_handler![").nth(1).unwrap();
    let registered: BTreeSet<&str> = list[..list.find(']').unwrap()]
        .split(',')
        .filter_map(|c| c.trim().rsplit("::").next())
        .filter(|c| !c.is_empty())
        .collect();
    let calls = calls();
    let called: BTreeSet<&str> = calls.keys().map(String::as_str).collect();
    assert_eq!(called, registered);
    assert_eq!(declared().into_keys().collect::<BTreeSet<_>>(), registered);
}

/// Finds the commands in the source files, with their arguments.
fn in_source(dir: &std::path::Path, found: &mut BTreeMap<String, Vec<(String, String)>>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            in_source(&path, found);
            continue;
        }
        // Windows may have checked the files out with its own line ends.
        let source = std::fs::read_to_string(&path).unwrap().replace('\r', "");
        for command in source.split("#[tauri::command]").skip(1) {
            let head = &command[command.find("fn ").unwrap() + 3..command.find('{').unwrap()];
            let (name, rest) = head.split_once('(').unwrap();
            let args = rest.split("->").next().unwrap().trim();
            let args = args.trim_end_matches(')');
            let given_by_tauri = ["AppHandle", "State<", "Request<"];
            let args = args
                .split(", ")
                .flat_map(|a| a.split(",\n"))
                .filter_map(|a| a.trim().trim_end_matches(',').split_once(": "))
                .filter(|(_, ty)| !given_by_tauri.iter().any(|g| ty.starts_with(g)))
                .map(|(name, ty)| (name.to_owned(), ty.to_owned()))
                .collect();
            found.insert(name.to_owned(), args);
        }
    }
}

#[test]
fn this_test_knows_what_the_commands_take() {
    let mut found = BTreeMap::new();
    in_source(
        std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")),
        &mut found,
    );
    let declared: BTreeMap<String, Vec<(String, String)>> = declared()
        .into_iter()
        .map(|(cmd, args)| {
            let args = args.into_iter();
            let args = args.map(|(name, ty)| (name.to_owned(), ty.replace(' ', "")));
            (cmd.to_owned(), args.collect())
        })
        .collect();
    assert_eq!(declared, found);
}

/// "Keep" and "empty" are different things in a patch.
#[test]
fn a_patch_can_empty_a_field_or_leave_it() {
    let (full, _): (GamePatch, _) = sent("update_game", 0, "patch");
    assert_eq!(full.install_dir, Some(Some("C:\\Spiele\\Ori".into())));
    assert_eq!(full.hidden, Some(false));
    let (emptied, _): (GamePatch, _) = sent("update_game", 1, "patch");
    assert_eq!(emptied.install_dir, Some(None));
    assert_eq!(emptied.process_exe, Some(None));
    assert_eq!(emptied.name, None);
    let (nothing, _): (GamePatch, _) = sent("update_game", 2, "patch");
    assert_eq!(nothing.install_dir, None);
}

#[test]
fn a_new_filter_is_no_filter() {
    let (query, _): (GameQuery, _) = sent("query_games", 0, "query");
    assert_eq!(query, GameQuery::default());
}

#[test]
fn bulk_actions_arrive_as_meant() {
    let (steps, _): (Vec<BulkStep>, _) = sent("bulk_edit", 0, "steps");
    assert_eq!(steps[0].ids, [1, 2]);
    assert!(matches!(&steps[0].action, BulkAction::AddTag { tag } if tag == "Koop"));
    assert!(matches!(steps[5].action, BulkAction::Hidden { on: false }));
}

/// Everything the interface sent is in what it gets back.
#[track_caller]
fn assert_kept(sent: &Value, back: &Value) {
    match (sent, back) {
        (Value::Object(s), Value::Object(b)) => {
            for (key, value) in s {
                assert_kept(value, b.get(key).unwrap_or(&Value::Null));
            }
        }
        (Value::Array(s), Value::Array(b)) => {
            assert_eq!(s.len(), b.len());
            for (s, b) in s.iter().zip(b) {
                assert_kept(s, b);
            }
        }
        _ => assert_eq!(sent, back),
    }
}

fn games(count: u32) -> Vec<InstalledGame> {
    let game = |n: u32| InstalledGame {
        platform: Platform::Steam,
        store_platform: None,
        platform_id: n.to_string(),
        name: format!("Spiel {n}"),
        install_dir: None,
        launch: Launch::Url {
            url: format!("steam://rungameid/{n}"),
        },
        process_exe: None,
        exes: Vec::new(),
    };
    (1..=count).map(game).collect()
}

#[test]
fn boards_and_views_come_back_as_they_were_sent() {
    let lib = Library::open_in_memory().unwrap();
    // Boards only keep games that exist.
    lib.import_found(&games(6)).unwrap();
    let id = lib.create_board("Neu").unwrap().id;
    let (mut board, json): (Board, _) = sent("save_board", 0, "board");
    assert_eq!(board.id, id);
    board = lib.save_board(&board).unwrap();
    assert_kept(&json, &serde_json::to_value(&board).unwrap());
    assert_kept(
        &json,
        &serde_json::to_value(&lib.boards().unwrap()[0]).unwrap(),
    );

    let (definition, json): (ViewDefinition, _) = sent("save_view", 0, "definition");
    lib.save_view(None, "Offen", &definition).unwrap();
    let stored = &lib.views().unwrap()[0].definition;
    assert_kept(&json, &serde_json::to_value(stored).unwrap());
}
