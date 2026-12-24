use std::path::Path;

use rusqlite::Connection;

use super::*;
use crate::artwork::ArtKind;
use crate::backup::{Backups, Reason};
use crate::boards::BoardField;
use crate::bookmarks::{BookmarkInput, BookmarkKind};
use crate::connectors::{InstalledGame, match_existing};
use crate::model::{ArtOrigin, GamePatch, GameSource, NewGame, Platform, Status};
use crate::query::ViewDefinition;
use crate::query::{GameQuery, SortField};

fn new_game(name: &str) -> NewGame {
    NewGame {
        name: name.into(),
        platform: Some(Platform::Steam),
        platform_id: Some("1".into()),
        shortcut_path: format!("C:/lib/{name}.url"),
        ..Default::default()
    }
}

#[test]
fn connector_games() {
    let lib = Library::open_in_memory().unwrap();
    let riot = lib
        .add_game(&NewGame {
            name: "VALORANT".into(),
            platform: Some(Platform::Riot),
            platform_id: Some("valorant".into()),
            launch_target: Some("C:/Riot Games/Riot Client/RiotClientServices.exe".into()),
            launch_args: Some("--launch-product=valorant --launch-patchline=live".into()),
            source: GameSource::Connector,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(riot.source, GameSource::Connector);
    assert!(riot.installed && riot.shortcut_path.is_empty());
    assert!(riot.launch_args.unwrap().contains("valorant"));
    lib.set_installed(riot.id, false).unwrap();
    assert!(!lib.game(riot.id).unwrap().installed);

    // A desktop import without store data gets it filled in, nothing overwritten.
    let desk = lib
        .add_game(&NewGame {
            name: "Diablo IV".into(),
            shortcut_path: "C:/lib/Diablo IV.lnk".into(),
            install_dir: Some("D:/Games/Diablo IV".into()),
            ..Default::default()
        })
        .unwrap();
    let filled = lib
        .fill_store_info(
            desk.id,
            Platform::Battlenet,
            Some("Fen"),
            Some("C:/other"),
            Some("Diablo IV.exe"),
        )
        .unwrap();
    assert_eq!(filled.platform, Platform::Battlenet);
    assert_eq!(filled.platform_id.as_deref(), Some("Fen"));
    assert_eq!(filled.install_dir.as_deref(), Some("D:/Games/Diablo IV"));
    assert_eq!(filled.process_exe.as_deref(), Some("Diablo IV.exe"));
    assert_eq!(filled.source, GameSource::Desktop);
}

#[test]
fn migrates_a_v1_database() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(&format!("{} PRAGMA user_version = 1;", MIGRATIONS[0]))
        .unwrap();
    conn.execute(
        "INSERT INTO games (name, platform, shortcut_path, added_at) VALUES ('Old', 'steam', 'x.url', 1)",
        [],
    )
    .unwrap();
    let lib = Library::init(conn, None).unwrap();
    let g = &lib.games().unwrap()[0];
    assert_eq!(g.source, GameSource::Desktop);
    assert!(g.installed && g.launch_args.is_none());
    assert!(g.bookmarks.is_empty() && !g.launch_with_bookmarks);
}

#[test]
fn backs_up_before_changing_the_structure() {
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("library.db");
    let old = Connection::open(&db).unwrap();
    old.execute_batch(&format!("{} PRAGMA user_version = 1;", MIGRATIONS[0]))
        .unwrap();
    old.execute(
        "INSERT INTO games (name, platform, shortcut_path, added_at) VALUES ('Old', 'steam', 'x.url', 1)",
        [],
    )
    .unwrap();
    drop(old);
    let version = |p: &Path| -> i64 {
        let conn = Connection::open(p).unwrap();
        conn.query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap()
    };

    // No backup possible (a file is in the way): nothing changes.
    let blocked = tmp.path().join("blocked");
    std::fs::write(&blocked, "").unwrap();
    assert!(Library::open_backed_up(&db, Some(&Backups::new(&blocked))).is_err());
    assert_eq!(version(&db), 1);

    let backups = Backups::new(tmp.path().join("backups"));
    let lib = Library::open_backed_up(&db, Some(&backups)).unwrap();
    assert_eq!(lib.games().unwrap()[0].name, "Old");
    drop(lib);
    assert_eq!(version(&db), SCHEMA_VERSION);
    let made = backups.list();
    assert_eq!((made.len(), made[0].reason), (1, Reason::Upgrade));
    assert_eq!(version(&backups.dir().join(&made[0].name)), 1);

    // Up to date: no further backup. And the old one can be restored.
    let mut lib = Library::open_backed_up(&db, Some(&backups)).unwrap();
    assert_eq!(backups.list().len(), 1);
    lib.delete_game(1).unwrap();
    backups.restore(&mut lib, &made[0].name, 5).unwrap();
    assert_eq!(lib.games().unwrap()[0].name, "Old");
}

#[test]
fn a_failed_upgrade_loses_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("library.db");
    let old = Connection::open(&db).unwrap();
    // The table of a later step is already there, so that step fails.
    old.execute_batch(&format!(
        "{} CREATE TABLE boards (x); PRAGMA user_version = 1; \
         INSERT INTO games (name, platform, shortcut_path, added_at) VALUES ('Old', 'steam', 'x', 1);",
        MIGRATIONS[0]
    ))
    .unwrap();
    drop(old);
    let backups = Backups::new(tmp.path().join("backups"));
    assert!(Library::open_backed_up(&db, Some(&backups)).is_err());
    let conn = Connection::open(&db).unwrap();
    let name: String = conn
        .query_row("SELECT name FROM games", [], |r| r.get(0))
        .unwrap();
    assert_eq!(name, "Old");
    assert_eq!(backups.list().len(), 1);
}

#[test]
fn a_session_survives_a_restart_of_the_app() {
    use crate::playtime::{Matcher, ProcInfo, Tracker};
    let lib = Library::open_in_memory().unwrap();
    let g = lib.add_game(&new_game("Valheim")).unwrap();
    let matcher = Matcher {
        install_dir: None,
        exe_name: Some("valheim.exe".into()),
    };
    let game = [ProcInfo {
        pid: 1,
        exe: None,
        name: "valheim.exe".into(),
        started: Some(1000),
    }];
    let run = |t: &mut Tracker, procs: &[ProcInfo], from: i64, to: i64| {
        t.set_library([(g.id, matcher.clone())]);
        for now in (from..=to).step_by(5) {
            for e in t.tick(procs, now) {
                lib.track(&e).unwrap();
            }
        }
    };
    let mut t = Tracker::new();
    run(&mut t, &game, 1000, 2000);
    // Killed without a word: at most five minutes are missing.
    let saved = lib.game(g.id).unwrap();
    assert!(saved.playtime_secs >= 700, "{}", saved.playtime_secs);
    assert_eq!(saved.play_count, 1);

    // Restarted during the game: the same session, no further start.
    let mut t = Tracker::new();
    t.resume(lib.open_sessions().unwrap());
    run(&mut t, &game, 2100, 3000);
    for e in t.progress() {
        lib.track(&e).unwrap();
    }
    let now = lib.game(g.id).unwrap();
    assert_eq!((now.playtime_secs, now.play_count), (2000, 1));

    // Closed properly, reopened after the game ended.
    let mut t = Tracker::new();
    t.resume(lib.open_sessions().unwrap());
    run(&mut t, &[], 9000, 9050);
    assert!(lib.open_sessions().unwrap().is_empty());
    let sessions = lib.sessions(g.id).unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!((sessions[0].started_at, sessions[0].ended_at), (1000, 3000));
    let after = lib.game(g.id).unwrap();
    assert_eq!((after.playtime_secs, after.play_count), (2000, 1));
    assert_eq!(after.last_played, Some(3000));

    // Deleted while it runs: nothing to write, nothing breaks.
    let mut t = Tracker::new();
    run(&mut t, &game, 10_000, 10_010);
    lib.delete_game(g.id).unwrap();
    for e in t.progress() {
        assert!(!lib.track(&e).unwrap());
    }
}

#[test]
fn status_and_notes_stay() {
    let lib = Library::open_in_memory().unwrap();
    let g = lib.add_game(&new_game("Hades II")).unwrap();
    assert_eq!((g.status, g.notes.as_str()), (Status::None, ""));
    let patch = GamePatch {
        status: Some(Status::Planned),
        notes: Some("Zeile 1\nZeile 2".into()),
        ..Default::default()
    };
    lib.update_game(g.id, &patch).unwrap();
    lib.set_installed(g.id, false).unwrap();
    let g = lib.game(g.id).unwrap();
    assert_eq!(
        (g.status, g.notes.as_str()),
        (Status::Planned, "Zeile 1\nZeile 2")
    );

    // Only a planned game moves on by itself.
    lib.record_launch(g.id, 100).unwrap();
    assert_eq!(lib.game(g.id).unwrap().status, Status::Playing);
    let done = GamePatch {
        status: Some(Status::Finished),
        ..Default::default()
    };
    lib.update_game(g.id, &done).unwrap();
    lib.record_launch(g.id, 200).unwrap();
    assert_eq!(lib.game(g.id).unwrap().status, Status::Finished);
}

#[test]
fn forgets_images_whose_file_is_gone() {
    let tmp = tempfile::tempdir().unwrap();
    let lib = Library::open_in_memory().unwrap();
    let g = lib.add_game(&new_game("Hades II")).unwrap();
    let there = tmp.path().join("hero.jpg");
    std::fs::write(&there, "x").unwrap();
    let there = there.to_string_lossy().into_owned();
    let origin = ArtOrigin::default();
    lib.add_art(g.id, ArtKind::Cover, "/gone.jpg", &origin, false)
        .unwrap();
    lib.add_art(g.id, ArtKind::Hero, &there, &origin, false)
        .unwrap();
    assert_eq!(lib.forget_missing_art().unwrap(), [g.id]);
    let g = lib.game(g.id).unwrap();
    assert_eq!((g.cover_path, g.hero_path), (None, Some(there)));
    assert!(lib.forget_missing_art().unwrap().is_empty());
}

#[test]
fn migration_keeps_existing_covers() {
    let art = MIGRATIONS
        .iter()
        .position(|m| m.contains("CREATE TABLE art "))
        .unwrap();
    let conn = Connection::open_in_memory().unwrap();
    for sql in &MIGRATIONS[..art] {
        conn.execute_batch(sql).unwrap();
    }
    conn.execute_batch(&format!(
        "PRAGMA user_version = {art}; \
         INSERT INTO games (name, platform, shortcut_path, added_at, cover_path) \
         VALUES ('Old', 'steam', 'x.url', 1, '1-cover-1.jpg');"
    ))
    .unwrap();
    let lib = Library::init(conn, None).unwrap();
    let cover = lib.current_art(1, ArtKind::Cover).unwrap().unwrap();
    assert_eq!(cover.path, "1-cover-1.jpg");
    assert!(!cover.chosen && cover.source.is_none());
    assert!(lib.current_art(1, ArtKind::Hero).unwrap().is_none());

    // Never checked, so due right away; then not until later.
    assert_eq!(lib.art_check_due(100).unwrap(), [1]);
    lib.set_art_checked(1, 100).unwrap();
    assert!(lib.art_check_due(100).unwrap().is_empty());
    assert_eq!(lib.art_check_due(101).unwrap(), [1]);
}

#[test]
fn bookmarks_belong_to_a_game() {
    let lib = Library::open_in_memory().unwrap();
    let g = lib.add_game(&new_game("Elden Ring")).unwrap();
    let other = lib.add_game(&new_game("Hades II")).unwrap();
    assert!(!g.launch_with_bookmarks);
    let link = BookmarkInput {
        name: "Wiki".into(),
        kind: BookmarkKind::Link,
        target: "wiki.example.com".into(),
        args: None,
        enabled: true,
    };
    let tool = BookmarkInput {
        name: String::new(),
        kind: BookmarkKind::Program,
        target: r"C:\Tools\Map.exe".into(),
        args: Some("--fullscreen".into()),
        enabled: true,
    };
    lib.save_bookmark(g.id, None, link.clone()).unwrap();
    let g = lib.save_bookmark(g.id, None, tool).unwrap();
    assert_eq!(g.bookmarks.len(), 2);
    assert_eq!(g.bookmarks[1].name, "Map");
    assert_eq!(lib.bookmark_programs().unwrap(), [r"C:\Tools\Map.exe"]);

    let id = g.bookmarks[0].id;
    let off = BookmarkInput {
        enabled: false,
        ..link.clone()
    };
    let g = lib.save_bookmark(g.id, Some(id), off).unwrap();
    assert!(!g.bookmarks[0].enabled);
    // Not through another game.
    assert!(lib.save_bookmark(other.id, Some(id), link).is_err());
    lib.delete_bookmark(other.id, id).unwrap();

    let on = GamePatch {
        launch_with_bookmarks: Some(true),
        ..Default::default()
    };
    let g = lib.update_game(g.id, &on).unwrap();
    assert!(g.launch_with_bookmarks);
    let listed = lib.games().unwrap();
    assert_eq!(listed.iter().find(|x| x.id == g.id), Some(&g));

    assert_eq!(lib.delete_bookmark(g.id, id).unwrap().bookmarks.len(), 1);
    lib.delete_game(g.id).unwrap();
    assert!(lib.bookmark_programs().unwrap().is_empty());
}

#[test]
fn crud_and_relations() {
    let lib = Library::open_in_memory().unwrap();
    let g = lib.add_game(&new_game("Elden Ring")).unwrap();
    assert_eq!(g.platform, Platform::Steam);
    assert_eq!(g.play_count, 0);

    let g = lib
        .update_game(
            g.id,
            &GamePatch {
                favorite: Some(true),
                genre: Some(Some("RPG".into())),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(g.favorite);
    assert_eq!(g.genre.as_deref(), Some("RPG"));
    assert!(
        lib.update_game(
            g.id,
            &GamePatch {
                name: Some("  ".into()),
                ..Default::default()
            }
        )
        .is_err()
    );

    let g = lib.add_tag(g.id, "Souls").unwrap();
    let g = lib.add_tag(g.id, "souls").unwrap(); // case-insensitive duplicate
    assert_eq!(g.tags, vec!["Souls".to_string()]);
    assert_eq!(lib.tags().unwrap(), vec!["Souls".to_string()]);

    let c = lib.create_collection("Mit Freunden").unwrap();
    let g = lib.set_in_collection(c.id, g.id, true).unwrap();
    assert_eq!(g.collections, vec![c.id]);
    assert_eq!(lib.collections().unwrap()[0].game_count, 1);

    let all = lib.games().unwrap();
    assert_eq!(all[0].tags, vec!["Souls".to_string()]);
    assert_eq!(all[0].collections, vec![c.id]);

    let g = lib.remove_tag(g.id, "Souls").unwrap();
    assert!(g.tags.is_empty());
    lib.delete_collection(c.id).unwrap();
    assert!(lib.game(g.id).unwrap().collections.is_empty());
    lib.delete_game(g.id).unwrap();
    assert!(lib.game(g.id).is_err());
}

#[test]
fn sessions_update_playtime() {
    let lib = Library::open_in_memory().unwrap();
    let g = lib.add_game(&new_game("Hades II")).unwrap();
    lib.record_launch(g.id, 1_000).unwrap();
    lib.add_session(g.id, 1_000, 4_600).unwrap();
    lib.add_session(g.id, 10_000, 10_600).unwrap();
    let g = lib.game(g.id).unwrap();
    assert_eq!(g.play_count, 1);
    assert_eq!(g.playtime_secs, 4_200);
    assert_eq!(g.last_played, Some(10_600));
    let s = lib.sessions(g.id).unwrap();
    assert_eq!(s.len(), 2);
    assert_eq!(s[0].started_at, 10_000);
}

#[test]
fn saved_views_roundtrip() {
    let lib = Library::open_in_memory().unwrap();
    let def = ViewDefinition {
        query: GameQuery {
            platforms: vec![Platform::Steam],
            sort: SortField::Playtime,
            descending: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let v = lib.save_view(None, "Steam nach Spielzeit", &def).unwrap();
    let v2 = lib.save_view(Some(v.id), "Steam", &def).unwrap();
    assert_eq!(v.id, v2.id);
    let all = lib.views().unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].name, "Steam");
    assert_eq!(all[0].definition, def);
    lib.delete_view(v.id).unwrap();
    assert!(lib.views().unwrap().is_empty());
}

#[test]
fn reopening_keeps_data() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("library.db");
    {
        let lib = Library::open(&path).unwrap();
        lib.add_game(&new_game("Valheim")).unwrap();
    }
    let lib = Library::open(&path).unwrap();
    assert_eq!(lib.games().unwrap().len(), 1);
}

#[test]
fn boards_round_trip() {
    use crate::boards::BoardSlot;
    let lib = Library::open_in_memory().unwrap();
    let a = lib.add_game(&new_game("Elden Ring")).unwrap();
    let b = lib.add_game(&new_game("Hades II")).unwrap();
    let mut board = lib.create_board(" Mein Game Space ").unwrap();
    assert_eq!(board.name, "Mein Game Space");
    assert_eq!(board.fields.len(), 1);
    board.fields[0].title = "Gerade dran".into();
    board.fields[0].slots = vec![
        BoardSlot {
            col: 0,
            row: 0,
            game_id: a.id,
            ..Default::default()
        },
        BoardSlot {
            col: 2,
            row: 0,
            game_id: b.id,
            ..Default::default()
        },
    ];
    board.fields.push(BoardField {
        id: "f1".into(),
        title: "Story".into(),
        y: 2,
        slots: vec![BoardSlot {
            col: 1,
            row: 0,
            game_id: a.id,
            ..Default::default()
        }],
        ..Default::default()
    });
    let saved = lib.save_board(&board).unwrap();
    assert_eq!(saved, board);
    assert_eq!(lib.boards().unwrap(), vec![board.clone()]);

    // Deleting a game leaves a gap, nothing else moves.
    lib.delete_game(a.id).unwrap();
    let after = lib.board(board.id).unwrap();
    assert_eq!(
        after.fields[0].slots,
        vec![BoardSlot {
            col: 2,
            row: 0,
            game_id: b.id,
            ..Default::default()
        }]
    );
    assert!(after.fields[1].slots.is_empty());

    lib.delete_board(board.id).unwrap();
    assert!(lib.boards().unwrap().is_empty());
    assert!(lib.save_board(&board).is_err());
}

fn found(platform: Platform, id: &str, dir: &str, loose: bool) -> InstalledGame {
    let exe = format!("{dir}/foo.exe");
    InstalledGame {
        platform,
        store_platform: None,
        platform_id: id.into(),
        name: "Foo".into(),
        install_dir: Some(dir.into()),
        launch: crate::connectors::Launch::Exe {
            path: exe.clone(),
            args: String::new(),
        },
        process_exe: Some("foo.exe".into()),
        exes: if loose { vec![exe] } else { vec![] },
    }
}

#[test]
fn folders_and_corrections_survive_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("library.db");
    let mut g = found(Platform::Other, "dir:d:\\games\\foo", "D:/Games/Foo", true);
    {
        let lib = Library::open(&db).unwrap();
        lib.add_game_folder("D:\\Games").unwrap();
        lib.add_game_folder("d:/games/").unwrap();
        let id = lib.game_folders().unwrap()[0].id;
        lib.set_folder_platform(id, Some(Platform::Ea)).unwrap();
        g.relabel(Platform::Epic);
        let added = lib.import_found(std::slice::from_ref(&g)).unwrap();
        assert!(added[0].1);
        assert_eq!(added[0].0.platform_id, None);
    }
    let lib = Library::open(&db).unwrap();
    let folders = lib.game_folders().unwrap();
    assert_eq!(folders.len(), 1);
    assert_eq!(folders[0].platform, Some(Platform::Ea));
    // A new scan detects it as "other" again: same game, still Epic.
    let game = lib.games().unwrap().remove(0);
    assert_eq!(game.platform, Platform::Epic);
    assert_eq!(game.store(), Platform::Other);
    let rescan = found(Platform::Other, "dir:d:\\games\\foo", "D:/Games/Foo", true);
    assert_eq!(match_existing(&rescan, &[game]).map(|g| g.id), Some(1));

    // Another exe picked in a second import is taken over.
    g.launch = crate::connectors::Launch::Exe {
        path: "D:/Games/Foo/other.exe".into(),
        args: String::new(),
    };
    let again = lib.import_found(&[g]).unwrap();
    assert!(!again[0].1);
    assert_eq!(
        again[0].0.launch_target.as_deref(),
        Some("D:/Games/Foo/other.exe")
    );
    let patch = GamePatch {
        launch_exe: Some("D:/Games/Foo/third.exe".into()),
        ..Default::default()
    };
    let game = lib.update_game(again[0].0.id, &patch).unwrap();
    assert_eq!(
        game.launch_target.as_deref(),
        Some("D:/Games/Foo/third.exe")
    );
    assert_eq!(game.process_exe.as_deref(), Some("third.exe"));
    lib.delete_game_folder(folders[0].id).unwrap();
    assert!(lib.game_folders().unwrap().is_empty());
    assert_eq!(lib.games().unwrap().len(), 1);
}

#[test]
fn corrected_service_is_kept_when_a_launcher_finds_the_game() {
    let lib = Library::open_in_memory().unwrap();
    let g = found(Platform::Steam, "7", "D:/Foo", false);
    let id = lib.import_found(std::slice::from_ref(&g)).unwrap()[0].0.id;
    let to = |p| GamePatch {
        platform: Some(p),
        ..Default::default()
    };
    lib.update_game(id, &to(Platform::Epic)).unwrap();
    let game = lib.update_game(id, &to(Platform::Other)).unwrap();
    assert_eq!(game.store_platform, Some(Platform::Steam));
    let (game, new) = lib.import_found(&[g]).unwrap().remove(0);
    assert!(!new);
    assert_eq!(game.platform, Platform::Other);
    // Back to what was detected: no correction any more.
    let game = lib.update_game(id, &to(Platform::Steam)).unwrap();
    assert_eq!(game.store_platform, None);
}

#[test]
fn library_games_follow_their_folder() {
    let lib = Library::open_in_memory().unwrap();
    let foo = found(Platform::Other, "dir:d:\\foo", "D:/Foo", true);
    let mut bar = found(Platform::Other, "dir:d:\\bar", "D:/Bar", true);
    bar.name = "Bar".into();
    let before = [foo, bar];
    let ids: Vec<i64> = lib
        .import_found(&before)
        .unwrap()
        .iter()
        .map(|(g, _)| g.id)
        .collect();
    let patch = GamePatch {
        platform: Some(Platform::Ea),
        ..Default::default()
    };
    lib.update_game(ids[1], &patch).unwrap();
    let mut after = before.clone();
    after.iter_mut().for_each(|g| g.relabel(Platform::Epic));
    let changed = lib.follow_folder_platform(&before, &after).unwrap();
    assert_eq!(changed.len(), 1);
    assert_eq!(changed[0].id, ids[0]);
    assert_eq!(changed[0].platform, Platform::Epic);
    // And back to automatic.
    let changed = lib.follow_folder_platform(&after, &before).unwrap();
    assert_eq!(changed[0].platform, Platform::Other);
    assert_eq!(changed[0].store_platform, None);
}

#[test]
fn refuses_a_library_from_a_newer_version() {
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("library.db");
    drop(Library::open(&db).unwrap());
    let newer = Connection::open(&db).unwrap();
    newer.pragma_update(None, "user_version", 999).unwrap();
    drop(newer);
    let before = std::fs::read(&db).unwrap();
    let error = Library::open(&db).err().unwrap().to_string();
    assert!(error.contains("neueren Version"), "{error}");
    assert_eq!(std::fs::read(&db).unwrap(), before);
}

#[test]
fn an_import_that_fails_adds_nothing() {
    let lib = Library::open_in_memory().unwrap();
    lib.conn
        .execute_batch(
            "CREATE TRIGGER fails BEFORE INSERT ON games WHEN new.name = 'Kaputt' \
             BEGIN SELECT RAISE(ABORT, 'nein'); END;",
        )
        .unwrap();
    let find = |name: &str| InstalledGame {
        platform: Platform::Steam,
        store_platform: None,
        platform_id: name.into(),
        name: name.into(),
        install_dir: None,
        launch: crate::connectors::Launch::Url {
            url: format!("steam://rungameid/{name}"),
        },
        process_exe: None,
        exes: Vec::new(),
    };
    let found = ["Hades II", "Kaputt", "Valheim"].map(find);
    assert!(lib.import_found(&found).is_err());
    assert!(lib.games().unwrap().is_empty());
    lib.conn.execute_batch("DROP TRIGGER fails").unwrap();
    assert_eq!(lib.import_found(&found).unwrap().len(), 3);
}
