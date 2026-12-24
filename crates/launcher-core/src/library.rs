//! SQLite backed game library.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::artwork::ArtKind;
use crate::backup::{Backups, Reason, open_read_only};
use crate::boards::{Board, BoardField, BoardLayout, normalize_background, normalize_fields};
use crate::bookmarks::{Bookmark, BookmarkInput, BookmarkKind};
use crate::connectors::{InstalledGame, match_existing};
use crate::error::{Error, Result};
use crate::folders::{Choice, GameFolder, process_exe_of};
use crate::model::{
    ArtOrigin, ArtVersion, Collection, Game, GamePatch, GameSource, NewGame, Platform, Session,
    Status,
};
use crate::playtime::{OpenSession, TrackerEvent};
use crate::query::{SavedView, ViewDefinition};
use crate::util::{now, path_starts_with};

const MIGRATIONS: &[&str] = &[
    r#"
CREATE TABLE games (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    platform TEXT NOT NULL,
    platform_id TEXT,
    shortcut_path TEXT NOT NULL,
    original_path TEXT,
    journal_id TEXT,
    launch_target TEXT,
    install_dir TEXT,
    process_exe TEXT,
    cover_path TEXT,
    hero_path TEXT,
    added_at INTEGER NOT NULL,
    last_played INTEGER,
    play_count INTEGER NOT NULL DEFAULT 0,
    playtime_secs INTEGER NOT NULL DEFAULT 0,
    favorite INTEGER NOT NULL DEFAULT 0,
    hidden INTEGER NOT NULL DEFAULT 0,
    genre TEXT,
    release_year INTEGER,
    developer TEXT,
    summary TEXT
);
CREATE TABLE tags (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);
CREATE TABLE game_tags (
    game_id INTEGER NOT NULL REFERENCES games(id) ON DELETE CASCADE,
    tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (game_id, tag_id)
);
CREATE TABLE collections (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    position INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE collection_games (
    collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    game_id INTEGER NOT NULL REFERENCES games(id) ON DELETE CASCADE,
    PRIMARY KEY (collection_id, game_id)
);
CREATE TABLE views (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    definition TEXT NOT NULL,
    position INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE sessions (
    id INTEGER PRIMARY KEY,
    game_id INTEGER NOT NULL REFERENCES games(id) ON DELETE CASCADE,
    started_at INTEGER NOT NULL,
    ended_at INTEGER NOT NULL,
    duration_secs INTEGER NOT NULL
);
CREATE INDEX sessions_game ON sessions(game_id, started_at);
"#,
    // 0.4: games read straight from the launchers.
    r#"
ALTER TABLE games ADD COLUMN launch_args TEXT;
ALTER TABLE games ADD COLUMN source TEXT NOT NULL DEFAULT 'desktop';
ALTER TABLE games ADD COLUMN installed INTEGER NOT NULL DEFAULT 1;
"#,
    // 0.5: boards (hand-arranged views), stored as one JSON layout each.
    r#"
CREATE TABLE boards (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    layout TEXT NOT NULL DEFAULT '{}',
    position INTEGER NOT NULL DEFAULT 0
);
"#,
    // 0.6: links and programs to open before a game.
    r#"
CREATE TABLE bookmarks (
    id INTEGER PRIMARY KEY,
    game_id INTEGER NOT NULL REFERENCES games(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    target TEXT NOT NULL,
    args TEXT,
    enabled INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX bookmarks_game ON bookmarks(game_id);
ALTER TABLE games ADD COLUMN launch_with_bookmarks INTEGER NOT NULL DEFAULT 0;
"#,
    // 0.6: current and earlier covers and hero images.
    r#"
CREATE TABLE art (
    id INTEGER PRIMARY KEY,
    game_id INTEGER NOT NULL REFERENCES games(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    path TEXT NOT NULL,
    source TEXT,
    url TEXT,
    etag TEXT,
    chosen INTEGER NOT NULL DEFAULT 0,
    replaced_at INTEGER
);
CREATE INDEX art_game ON art(game_id, kind);
INSERT INTO art (game_id, kind, path) SELECT id, 'cover', cover_path FROM games WHERE cover_path IS NOT NULL;
INSERT INTO art (game_id, kind, path) SELECT id, 'hero', hero_path FROM games WHERE hero_path IS NOT NULL;
ALTER TABLE games ADD COLUMN art_checked_at INTEGER;
"#,
    // 0.6: the user's own game folders and corrected services.
    r#"
CREATE TABLE game_folders (
    id INTEGER PRIMARY KEY,
    path TEXT NOT NULL,
    platform TEXT
);
CREATE TABLE folder_choices (
    game TEXT PRIMARY KEY,
    platform TEXT,
    exe TEXT
);
ALTER TABLE games ADD COLUMN store_platform TEXT;
"#,
    // 0.6: the interface's settings, so they are part of a backup.
    r#"
CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#,
    // 0.6: sessions are saved while they run; at most one per game is open.
    r#"
ALTER TABLE sessions ADD COLUMN open INTEGER NOT NULL DEFAULT 0;
CREATE UNIQUE INDEX sessions_open ON sessions(game_id) WHERE open;
"#,
    // 0.6: how far the user is with a game, and notes.
    r#"
ALTER TABLE games ADD COLUMN status TEXT NOT NULL DEFAULT 'none';
ALTER TABLE games ADD COLUMN notes TEXT NOT NULL DEFAULT '';
"#,
    // 0.6: how much space a game takes. Void once it moves, due once it is back.
    r#"
ALTER TABLE games ADD COLUMN size_bytes INTEGER;
ALTER TABLE games ADD COLUMN size_checked_at INTEGER;
CREATE TRIGGER games_moved AFTER UPDATE OF install_dir ON games
WHEN old.install_dir IS NOT new.install_dir
BEGIN
    UPDATE games SET size_bytes = NULL, size_checked_at = NULL WHERE id = new.id;
END;
CREATE TRIGGER games_back AFTER UPDATE OF installed ON games
WHEN new.installed AND NOT old.installed
BEGIN
    UPDATE games SET size_checked_at = NULL WHERE id = new.id;
END;
"#,
];

/// Version of the database structure this app writes.
pub const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

/// How many replaced images are kept per game, separately for covers and heroes.
pub const KEEP_PREVIOUS: usize = 10;

/// A game's id with the clues for spotting its process.
#[derive(Debug, Clone)]
pub struct ProcessHint {
    pub id: i64,
    pub install_dir: Option<String>,
    pub process_exe: Option<String>,
}

pub struct Library {
    conn: Connection,
}

const GAME_COLUMNS: &str = "id, name, platform, platform_id, shortcut_path, original_path, journal_id, \
    launch_target, install_dir, process_exe, cover_path, hero_path, added_at, last_played, play_count, \
    playtime_secs, favorite, hidden, genre, release_year, developer, summary, launch_args, source, installed, \
    launch_with_bookmarks, store_platform, status, notes, size_bytes";

const BOOKMARK_COLUMNS: &str = "id, name, kind, target, args, enabled";

const ART_COLUMNS: &str = "id, path, source, url, etag, chosen, replaced_at";

fn art_from_row(row: &Row) -> rusqlite::Result<ArtVersion> {
    Ok(ArtVersion {
        id: row.get(0)?,
        path: row.get(1)?,
        source: row.get(2)?,
        url: row.get(3)?,
        etag: row.get(4)?,
        chosen: row.get(5)?,
        replaced_at: row.get(6)?,
    })
}

fn bookmark_from_row(row: &Row) -> rusqlite::Result<Bookmark> {
    Ok(Bookmark {
        id: row.get(0)?,
        name: row.get(1)?,
        kind: BookmarkKind::parse(&row.get::<_, String>(2)?),
        target: row.get(3)?,
        args: row.get(4)?,
        enabled: row.get(5)?,
    })
}

fn game_from_row(row: &Row) -> rusqlite::Result<Game> {
    Ok(Game {
        id: row.get(0)?,
        name: row.get(1)?,
        platform: Platform::parse(&row.get::<_, String>(2)?),
        store_platform: row
            .get::<_, Option<String>>(26)?
            .map(|p| Platform::parse(&p)),
        platform_id: row.get(3)?,
        shortcut_path: row.get(4)?,
        original_path: row.get(5)?,
        journal_id: row.get(6)?,
        launch_target: row.get(7)?,
        launch_args: row.get(22)?,
        source: GameSource::parse(&row.get::<_, String>(23)?),
        installed: row.get(24)?,
        install_dir: row.get(8)?,
        process_exe: row.get(9)?,
        cover_path: row.get(10)?,
        hero_path: row.get(11)?,
        added_at: row.get(12)?,
        last_played: row.get(13)?,
        play_count: row.get(14)?,
        playtime_secs: row.get(15)?,
        favorite: row.get(16)?,
        hidden: row.get(17)?,
        genre: row.get(18)?,
        release_year: row.get(19)?,
        developer: row.get(20)?,
        summary: row.get(21)?,
        tags: Vec::new(),
        collections: Vec::new(),
        bookmarks: Vec::new(),
        launch_with_bookmarks: row.get(25)?,
        status: Status::parse(&row.get::<_, String>(27)?),
        notes: row.get(28)?,
        size_bytes: row.get(29)?,
    })
}

fn schema_version(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
}

fn refuse_newer(version: i64) -> Result<()> {
    if version > SCHEMA_VERSION {
        return Err(Error::Other(
            "Diese Bibliothek stammt aus einer neueren Version der App. Installiere die neueste Version oder stelle eine Sicherung wieder her.".into(),
        ));
    }
    Ok(())
}

impl Library {
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_backed_up(path, None)
    }

    /// Opens the library. If its structure has to change for this version, it
    /// is backed up first; without that backup nothing is changed.
    pub fn open_backed_up(path: &Path, backups: Option<&Backups>) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| Error::Io {
                path: parent.into(),
                source,
            })?;
        }
        // Read-only first, so a file this version can't use stays untouched.
        if path.exists()
            && let Ok(version) = open_read_only(path).and_then(|c| schema_version(&c))
        {
            refuse_newer(version)?;
        }
        Self::init(Connection::open(path)?, backups)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?, None)
    }

    fn init(conn: Connection, backups: Option<&Backups>) -> Result<Self> {
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;
        let state: String = conn.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
        if state != "ok" {
            return Err(Error::Other(format!("Datenbank beschädigt: {state}")));
        }
        let version = schema_version(&conn)?;
        refuse_newer(version)?;
        if let Some(backups) = backups
            && (1..SCHEMA_VERSION).contains(&version)
        {
            backups.create_from(&conn, Reason::Upgrade, now())?;
        }
        if (1..SCHEMA_VERSION).contains(&version) {
            log::info!("Datenbank wird umgebaut: Stand {version} auf {SCHEMA_VERSION}");
        }
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            conn.execute_batch(&format!(
                "BEGIN; {sql} PRAGMA user_version = {}; COMMIT;",
                i + 1
            ))?;
        }
        Ok(Self { conn })
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    /// Takes over everything from another database of the same structure, in
    /// one step: if it fails, nothing has changed.
    pub(crate) fn replace_contents(&mut self, from: &Connection) -> Result<()> {
        let copy = rusqlite::backup::Backup::new(from, &mut self.conn)?;
        copy.run_to_completion(1000, std::time::Duration::ZERO, None)?;
        drop(copy);
        self.conn.execute_batch("PRAGMA journal_mode = WAL;")?;
        Ok(())
    }

    // ---- settings ----------------------------------------------------------

    pub fn settings(&self) -> Result<HashMap<String, String>> {
        let mut stmt = self.conn.prepare("SELECT key, value FROM settings")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    /// `None` removes the setting, so its default applies again.
    pub fn set_setting(&self, key: &str, value: Option<&str>) -> Result<()> {
        match value {
            Some(v) => self.conn.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2) \
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, v],
            )?,
            None => self
                .conn
                .execute("DELETE FROM settings WHERE key = ?1", [key])?,
        };
        Ok(())
    }

    // ---- games -------------------------------------------------------------

    pub fn add_game(&self, g: &NewGame) -> Result<Game> {
        self.conn.execute(
            "INSERT INTO games (name, platform, platform_id, shortcut_path, original_path, journal_id, \
             launch_target, install_dir, process_exe, added_at, launch_args, source, store_platform) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                g.name,
                g.platform.unwrap_or(Platform::Other).as_str(),
                g.platform_id,
                g.shortcut_path,
                g.original_path,
                g.journal_id,
                g.launch_target,
                g.install_dir,
                g.process_exe,
                now(),
                g.launch_args,
                g.source.as_str(),
                g.store_platform.map(Platform::as_str)
            ],
        )?;
        self.game(self.conn.last_insert_rowid())
    }

    /// Marks a game as (not) installed, e.g. after a launcher sync.
    pub fn set_installed(&self, id: i64, installed: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE games SET installed = ?2 WHERE id = ?1",
            params![id, installed],
        )?;
        Ok(())
    }

    /// Links (or unlinks) a launcher game with the journal entry of its
    /// desktop shortcut, so the shortcut can be put back later.
    pub fn set_desktop_shortcut(
        &self,
        id: i64,
        journal_id: Option<&str>,
        original_path: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE games SET journal_id = ?2, original_path = ?3 WHERE id = ?1",
            params![id, journal_id, original_path],
        )?;
        Ok(())
    }

    /// Fills in store data a launcher knows and the game lacks (a desktop
    /// import without platform id, say). Never overwrites what is set, nor a
    /// service the user picked.
    pub fn fill_store_info(
        &self,
        id: i64,
        platform: Platform,
        platform_id: Option<&str>,
        install_dir: Option<&str>,
        process_exe: Option<&str>,
    ) -> Result<Game> {
        self.conn.execute(
            "UPDATE games SET \
               platform = CASE WHEN platform = 'other' AND store_platform IS NULL THEN ?2 ELSE platform END, \
               store_platform = CASE WHEN store_platform = 'other' THEN NULLIF(?2, platform) ELSE store_platform END, \
               platform_id = CASE WHEN COALESCE(store_platform, platform) IN ('other', ?2) \
                 THEN COALESCE(platform_id, ?3) ELSE platform_id END, \
               install_dir = COALESCE(install_dir, ?4), \
               process_exe = COALESCE(process_exe, ?5), \
               installed = 1 \
             WHERE id = ?1",
            params![id, platform.as_str(), platform_id, install_dir, process_exe],
        )?;
        self.game(id)
    }

    /// Adds games found in launchers and folders. Games that are already there
    /// (e.g. from a desktop shortcut) only get missing store data filled in;
    /// those from a folder also take over the picked service and exe. The flag
    /// says whether a game is new. If one of them fails, none is added.
    pub fn import_found(&self, found: &[InstalledGame]) -> Result<Vec<(Game, bool)>> {
        let tx = self.conn.unchecked_transaction()?;
        let existing = self.games()?;
        let mut out = Vec::new();
        for f in found {
            let (target, args) = f.launch_parts();
            let Some(known) = match_existing(f, &existing) else {
                let added = self.add_game(&NewGame {
                    name: f.name.clone(),
                    platform: Some(f.platform),
                    store_platform: f.store_platform,
                    platform_id: f.store_id().map(Into::into),
                    launch_target: Some(target),
                    launch_args: args,
                    install_dir: f.install_dir.clone(),
                    process_exe: f.process_exe.clone(),
                    source: GameSource::Connector,
                    ..Default::default()
                })?;
                out.push((added, true));
                continue;
            };
            let mut game = self.fill_store_info(
                known.id,
                f.store(),
                f.store_id(),
                f.install_dir.as_deref(),
                f.process_exe.as_deref(),
            )?;
            let own_exe = game.source == GameSource::Connector
                && game
                    .launch_target
                    .as_deref()
                    .is_none_or(|t| !t.contains("://"));
            if f.is_loose() && own_exe {
                self.conn.execute(
                    "UPDATE games SET launch_target = ?2, launch_args = ?3, install_dir = ?4, \
                     process_exe = ?5 WHERE id = ?1",
                    params![game.id, target, args, f.install_dir, f.process_exe],
                )?;
                let patch = GamePatch {
                    platform: Some(f.platform),
                    ..Default::default()
                };
                self.apply_patch(game.id, &patch)?;
                game = self.game(game.id)?;
            }
            out.push((game, false));
        }
        tx.commit()?;
        Ok(out)
    }

    // ---- game folders ------------------------------------------------------

    pub fn game_folders(&self) -> Result<Vec<GameFolder>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, path, platform FROM game_folders ORDER BY id")?;
        let rows = stmt
            .query_map([], |r| {
                Ok(GameFolder {
                    id: r.get(0)?,
                    path: r.get(1)?,
                    platform: r.get::<_, Option<String>>(2)?.map(|p| Platform::parse(&p)),
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Adds a folder; one that is already there stays as it is.
    pub fn add_game_folder(&self, path: &str) -> Result<()> {
        let same =
            |f: &GameFolder| path_starts_with(&f.path, path) && path_starts_with(path, &f.path);
        if !self.game_folders()?.iter().any(same) {
            self.conn
                .execute("INSERT INTO game_folders (path) VALUES (?1)", [path])?;
        }
        Ok(())
    }

    /// Picks the service of a folder's games; `None` = detect it.
    pub fn set_folder_platform(&self, id: i64, platform: Option<Platform>) -> Result<()> {
        self.conn.execute(
            "UPDATE game_folders SET platform = ?2 WHERE id = ?1",
            params![id, platform.map(Platform::as_str)],
        )?;
        Ok(())
    }

    pub fn delete_game_folder(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM game_folders WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Corrections for found games that are not imported yet, by the
    /// `platform_id` of the find.
    pub fn folder_choices(&self) -> Result<HashMap<String, Choice>> {
        let mut stmt = self
            .conn
            .prepare("SELECT game, platform, exe FROM folder_choices")?;
        let rows = stmt
            .query_map([], |r| {
                let platform: Option<String> = r.get(1)?;
                let choice = Choice {
                    platform: platform.map(|p| Platform::parse(&p)),
                    exe: r.get(2)?,
                };
                Ok((r.get(0)?, choice))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Remembers a correction. `None` leaves that part as it is.
    pub fn save_folder_choice(
        &self,
        game: &str,
        platform: Option<Platform>,
        exe: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO folder_choices (game, platform, exe) VALUES (?1, ?2, ?3) \
             ON CONFLICT (game) DO UPDATE SET platform = COALESCE(?2, platform), \
             exe = COALESCE(?3, exe)",
            params![game, platform.map(Platform::as_str), exe],
        )?;
        Ok(())
    }

    /// After a folder's service changed: library games that still carry the
    /// service they had in `before` get the one in `after`. Games the user
    /// corrected one by one keep theirs.
    pub fn follow_folder_platform(
        &self,
        before: &[InstalledGame],
        after: &[InstalledGame],
    ) -> Result<Vec<Game>> {
        let games = self.games()?;
        let mut changed = Vec::new();
        for (old, new) in before.iter().zip(after) {
            if !old.is_loose() || old.platform == new.platform {
                continue;
            }
            if let Some(g) = match_existing(old, &games)
                && g.source == GameSource::Connector
                && g.platform == old.platform
            {
                let patch = GamePatch {
                    platform: Some(new.platform),
                    ..Default::default()
                };
                changed.push(self.update_game(g.id, &patch)?);
            }
        }
        Ok(changed)
    }

    pub fn game(&self, id: i64) -> Result<Game> {
        let mut game = self
            .conn
            .query_row(
                &format!("SELECT {GAME_COLUMNS} FROM games WHERE id = ?1"),
                [id],
                game_from_row,
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("Spiel {id}")))?;
        game.tags = self.tags_of(id)?;
        game.collections = self.collections_of(id)?;
        game.bookmarks = self.bookmarks_of(id)?;
        Ok(game)
    }

    pub fn games(&self) -> Result<Vec<Game>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {GAME_COLUMNS} FROM games ORDER BY name COLLATE NOCASE"
        ))?;
        let mut games: Vec<Game> = stmt
            .query_map([], game_from_row)?
            .collect::<rusqlite::Result<_>>()?;

        let mut tag_stmt = self.conn.prepare(
            "SELECT gt.game_id, t.name FROM game_tags gt JOIN tags t ON t.id = gt.tag_id ORDER BY t.name COLLATE NOCASE",
        )?;
        let tags: Vec<(i64, String)> = tag_stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut col_stmt = self
            .conn
            .prepare("SELECT game_id, collection_id FROM collection_games")?;
        let cols: Vec<(i64, i64)> = col_stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let index: std::collections::HashMap<i64, usize> =
            games.iter().enumerate().map(|(i, g)| (g.id, i)).collect();
        for (gid, name) in tags {
            if let Some(&i) = index.get(&gid) {
                games[i].tags.push(name);
            }
        }
        for (gid, cid) in cols {
            if let Some(&i) = index.get(&gid) {
                games[i].collections.push(cid);
            }
        }
        let mut mark_stmt = self.conn.prepare(&format!(
            "SELECT {BOOKMARK_COLUMNS}, game_id FROM bookmarks ORDER BY id"
        ))?;
        let marks: Vec<(i64, Bookmark)> = mark_stmt
            .query_map([], |r| Ok((r.get(6)?, bookmark_from_row(r)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (gid, mark) in marks {
            if let Some(&i) = index.get(&gid) {
                games[i].bookmarks.push(mark);
            }
        }
        Ok(games)
    }

    /// Paths of all shortcuts that came from the given original location.
    pub fn original_paths(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT original_path FROM games WHERE original_path IS NOT NULL")?;
        let rows = stmt
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn update_game(&self, id: i64, p: &GamePatch) -> Result<Game> {
        let tx = self.conn.unchecked_transaction()?;
        self.apply_patch(id, p)?;
        tx.commit()?;
        self.game(id)
    }

    /// Call within a transaction.
    fn apply_patch(&self, id: i64, p: &GamePatch) -> Result<()> {
        let tx = &self.conn;
        macro_rules! set {
            ($field:expr, $col:literal) => {
                if let Some(v) = &$field {
                    tx.execute(
                        concat!("UPDATE games SET ", $col, " = ?1 WHERE id = ?2"),
                        params![v, id],
                    )?;
                }
            };
        }
        if let Some(name) = &p.name {
            let name = name.trim();
            if name.is_empty() {
                return Err(Error::Other("Der Name darf nicht leer sein".into()));
            }
            tx.execute(
                "UPDATE games SET name = ?1 WHERE id = ?2",
                params![name, id],
            )?;
        }
        if let Some(platform) = p.platform {
            tx.execute(
                "UPDATE games SET platform = ?1, \
                 store_platform = NULLIF(COALESCE(store_platform, platform), ?1) WHERE id = ?2",
                params![platform.as_str(), id],
            )?;
        }
        if let Some(exe) = &p.launch_exe {
            tx.execute(
                "UPDATE games SET launch_target = ?1, launch_args = NULL, process_exe = ?2 \
                 WHERE id = ?3 AND shortcut_path = ''",
                params![exe, process_exe_of(exe), id],
            )?;
        }
        set!(p.favorite, "favorite");
        set!(p.hidden, "hidden");
        set!(p.install_dir, "install_dir");
        set!(p.process_exe, "process_exe");
        set!(p.genre, "genre");
        set!(p.release_year, "release_year");
        set!(p.developer, "developer");
        set!(p.summary, "summary");
        set!(p.launch_with_bookmarks, "launch_with_bookmarks");
        set!(p.status.map(Status::as_str), "status");
        set!(p.notes, "notes");
        Ok(())
    }

    /// Deletes a game and returns its image files, which are no longer needed.
    pub fn delete_game(&self, id: i64) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT path FROM art WHERE game_id = ?1")?;
        let files = stmt
            .query_map([id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        self.conn.execute("DELETE FROM games WHERE id = ?1", [id])?;
        Ok(files)
    }

    // ---- covers and hero images ----------------------------------------------

    /// The current image, then the earlier ones, last replaced first.
    pub fn art_versions(&self, game_id: i64, kind: ArtKind) -> Result<Vec<ArtVersion>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {ART_COLUMNS} FROM art WHERE game_id = ?1 AND kind = ?2 \
             ORDER BY replaced_at IS NOT NULL, replaced_at DESC, id DESC"
        ))?;
        let rows = stmt
            .query_map(params![game_id, kind.as_str()], art_from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn current_art(&self, game_id: i64, kind: ArtKind) -> Result<Option<ArtVersion>> {
        Ok(self
            .art_versions(game_id, kind)?
            .into_iter()
            .find(|v| v.replaced_at.is_none()))
    }

    /// One of the game's own images.
    pub fn art_version(&self, game_id: i64, art_id: i64) -> Result<ArtVersion> {
        self.conn
            .query_row(
                &format!("SELECT {ART_COLUMNS} FROM art WHERE id = ?1 AND game_id = ?2"),
                [art_id, game_id],
                art_from_row,
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("Bild {art_id}")))
    }

    /// Adds an image and makes it the current one. Also returns the files of
    /// images that are now too old to keep.
    pub fn add_art(
        &self,
        game_id: i64,
        kind: ArtKind,
        path: &str,
        origin: &ArtOrigin,
        chosen: bool,
    ) -> Result<(Game, Vec<String>)> {
        let tx = self.conn.unchecked_transaction()?;
        // Not current yet: `make_current` takes over from the old one.
        tx.execute(
            "INSERT INTO art (game_id, kind, path, source, url, etag, replaced_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)",
            params![
                game_id,
                kind.as_str(),
                path,
                origin.source,
                origin.url,
                origin.etag
            ],
        )?;
        self.make_current(game_id, tx.last_insert_rowid(), chosen)?;
        let mut dropped = Vec::new();
        for old in self
            .art_versions(game_id, kind)?
            .into_iter()
            .skip(KEEP_PREVIOUS + 1)
        {
            tx.execute("DELETE FROM art WHERE id = ?1", [old.id])?;
            dropped.push(old.path);
        }
        tx.commit()?;
        Ok((self.game(game_id)?, dropped))
    }

    /// Makes an image the game already has the current one. `origin` updates
    /// where it came from.
    pub fn use_art(
        &self,
        game_id: i64,
        art_id: i64,
        chosen: bool,
        origin: Option<&ArtOrigin>,
    ) -> Result<Game> {
        let tx = self.conn.unchecked_transaction()?;
        self.make_current(game_id, art_id, chosen)?;
        if let Some(o) = origin {
            tx.execute(
                "UPDATE art SET source = ?1, url = ?2, etag = ?3 WHERE id = ?4",
                params![o.source, o.url, o.etag, art_id],
            )?;
        }
        tx.commit()?;
        self.game(game_id)
    }

    /// Call within a transaction.
    fn make_current(&self, game_id: i64, art_id: i64, chosen: bool) -> Result<()> {
        let (kind, path): (String, String) = self
            .conn
            .query_row(
                "SELECT kind, path FROM art WHERE id = ?1 AND game_id = ?2",
                [art_id, game_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("Bild {art_id}")))?;
        self.conn.execute(
            "UPDATE art SET replaced_at = ?1 \
             WHERE game_id = ?2 AND kind = ?3 AND replaced_at IS NULL AND id <> ?4",
            params![now(), game_id, kind, art_id],
        )?;
        self.conn.execute(
            "UPDATE art SET replaced_at = NULL, chosen = ?1 WHERE id = ?2",
            params![chosen, art_id],
        )?;
        let column = if kind == ArtKind::Hero.as_str() {
            "hero_path"
        } else {
            "cover_path"
        };
        self.conn.execute(
            &format!("UPDATE games SET {column} = ?1 WHERE id = ?2"),
            params![path, game_id],
        )?;
        Ok(())
    }

    /// Lets the background check replace the current image, or keeps it.
    pub fn set_art_chosen(&self, game_id: i64, kind: ArtKind, chosen: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE art SET chosen = ?1 WHERE game_id = ?2 AND kind = ?3 AND replaced_at IS NULL",
            params![chosen, game_id, kind.as_str()],
        )?;
        Ok(())
    }

    /// Games whose images were last checked before `before`, longest ago first.
    /// Forgets images whose file is gone (after restoring a backup), so they
    /// are looked up again. Returns the games that lost their current one.
    pub fn forget_missing_art(&self) -> Result<Vec<i64>> {
        let rows: Vec<(i64, i64, String, String)> = self
            .conn
            .prepare("SELECT id, game_id, kind, path FROM art")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let tx = self.conn.unchecked_transaction()?;
        let mut games = Vec::new();
        for (id, game_id, kind, path) in rows {
            if Path::new(&path).is_file() {
                continue;
            }
            tx.execute("DELETE FROM art WHERE id = ?1", [id])?;
            let column = if kind == "hero" {
                "hero_path"
            } else {
                "cover_path"
            };
            let n = tx.execute(
                &format!("UPDATE games SET {column} = NULL WHERE id = ?1 AND {column} = ?2"),
                params![game_id, path],
            )?;
            if n > 0 && !games.contains(&game_id) {
                games.push(game_id);
            }
        }
        tx.commit()?;
        Ok(games)
    }

    pub fn art_check_due(&self, before: i64) -> Result<Vec<i64>> {
        let mut stmt = self.conn.prepare(
            "SELECT id FROM games WHERE COALESCE(art_checked_at, 0) < ?1 \
             ORDER BY COALESCE(art_checked_at, 0), id",
        )?;
        let ids = stmt
            .query_map([before], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(ids)
    }

    pub fn set_art_checked(&self, game_id: i64, at: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE games SET art_checked_at = ?1 WHERE id = ?2",
            [at, game_id],
        )?;
        Ok(())
    }

    // ---- bookmarks -------------------------------------------------------------

    fn bookmarks_of(&self, game_id: i64) -> Result<Vec<Bookmark>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {BOOKMARK_COLUMNS} FROM bookmarks WHERE game_id = ?1 ORDER BY id"
        ))?;
        let rows = stmt
            .query_map([game_id], bookmark_from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Adds a bookmark (`id` is `None`) or changes one of the game's own.
    pub fn save_bookmark(
        &self,
        game_id: i64,
        id: Option<i64>,
        input: BookmarkInput,
    ) -> Result<Game> {
        let b = input.normalized()?;
        let kind = b.kind.as_str();
        match id {
            None => {
                self.conn.execute(
                    "INSERT INTO bookmarks (game_id, name, kind, target, args, enabled) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![game_id, b.name, kind, b.target, b.args, b.enabled],
                )?;
            }
            Some(id) => {
                let changed = self.conn.execute(
                    "UPDATE bookmarks SET name = ?1, kind = ?2, target = ?3, args = ?4, enabled = ?5 \
                     WHERE id = ?6 AND game_id = ?7",
                    params![b.name, kind, b.target, b.args, b.enabled, id, game_id],
                )?;
                if changed == 0 {
                    return Err(Error::NotFound(format!("Bookmark {id}")));
                }
            }
        }
        self.game(game_id)
    }

    pub fn delete_bookmark(&self, game_id: i64, id: i64) -> Result<Game> {
        self.conn.execute(
            "DELETE FROM bookmarks WHERE id = ?1 AND game_id = ?2",
            [id, game_id],
        )?;
        self.game(game_id)
    }

    /// Paths of all bookmarked programs.
    pub fn bookmark_programs(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT DISTINCT target FROM bookmarks WHERE kind = 'program'")?;
        let rows = stmt
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// What the tracker needs to recognise each game.
    pub fn process_hints(&self) -> Result<Vec<ProcessHint>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, install_dir, process_exe FROM games")?;
        let rows = stmt
            .query_map([], |r| {
                Ok(ProcessHint {
                    id: r.get(0)?,
                    install_dir: r.get(1)?,
                    process_exe: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Counts a start. A game the user planned to play is now being played.
    pub fn record_launch(&self, id: i64, at: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE games SET play_count = play_count + 1, last_played = ?1, \
             status = CASE status WHEN 'planned' THEN 'playing' ELSE status END WHERE id = ?2",
            params![at, id],
        )?;
        Ok(())
    }

    // ---- sessions ----------------------------------------------------------

    pub fn add_session(&self, game_id: i64, started_at: i64, ended_at: i64) -> Result<Session> {
        let duration = (ended_at - started_at).max(0);
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO sessions (game_id, started_at, ended_at, duration_secs) VALUES (?1, ?2, ?3, ?4)",
            params![game_id, started_at, ended_at, duration],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "UPDATE games SET playtime_secs = playtime_secs + ?1, \
             last_played = MAX(COALESCE(last_played, 0), ?2) WHERE id = ?3",
            params![duration, ended_at, game_id],
        )?;
        tx.commit()?;
        Ok(Session {
            id,
            game_id,
            started_at,
            ended_at,
            duration_secs: duration,
        })
    }

    /// Writes down what the tracker noticed. Returns whether the game changed.
    pub fn track(&self, event: &TrackerEvent) -> Result<bool> {
        match *event {
            TrackerEvent::Started {
                game_id,
                at,
                detected,
                resumed,
                duration_secs,
            } => {
                if !resumed {
                    self.conn.execute(
                        "UPDATE sessions SET open = 0 WHERE game_id = ?1 AND open",
                        [game_id],
                    )?;
                    self.conn.execute(
                        "INSERT INTO sessions (game_id, started_at, ended_at, duration_secs, open) \
                         VALUES (?1, ?2, ?2, 0, 1)",
                        params![game_id, at],
                    )?;
                    if detected {
                        self.record_launch(game_id, at)?;
                    }
                }
                self.save_open_session(game_id, at + duration_secs, duration_secs, true)
            }
            TrackerEvent::Progress {
                game_id,
                seen_at,
                duration_secs,
            } => self.save_open_session(game_id, seen_at, duration_secs, true),
            TrackerEvent::Ended {
                game_id,
                ended_at,
                duration_secs,
                ..
            } => self.save_open_session(game_id, ended_at, duration_secs, false),
            TrackerEvent::NotDetected { .. } => Ok(false),
        }
    }

    /// Brings a game's open session, and with it its playtime, up to date.
    fn save_open_session(
        &self,
        game_id: i64,
        seen_at: i64,
        duration: i64,
        open: bool,
    ) -> Result<bool> {
        let tx = self.conn.unchecked_transaction()?;
        let Some((id, before)) = tx
            .query_row(
                "SELECT id, duration_secs FROM sessions WHERE game_id = ?1 AND open",
                [game_id],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
            )
            .optional()?
        else {
            return Ok(false);
        };
        // Never less than what was already counted.
        let duration = duration.max(before);
        tx.execute(
            "UPDATE sessions SET ended_at = MAX(ended_at, ?1), duration_secs = ?2, open = ?3 WHERE id = ?4",
            params![seen_at, duration, open, id],
        )?;
        tx.execute(
            "UPDATE games SET playtime_secs = playtime_secs + ?1, \
             last_played = MAX(COALESCE(last_played, 0), ?2) WHERE id = ?3",
            params![duration - before, seen_at, game_id],
        )?;
        tx.commit()?;
        Ok(true)
    }

    /// Sessions that were not ended, because the app was closed or crashed.
    pub fn open_sessions(&self) -> Result<Vec<OpenSession>> {
        let mut stmt = self.conn.prepare(
            "SELECT game_id, started_at, ended_at, duration_secs FROM sessions WHERE open",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(OpenSession {
                game_id: r.get(0)?,
                started_at: r.get(1)?,
                seen_at: r.get(2)?,
                duration_secs: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn sessions(&self, game_id: i64) -> Result<Vec<Session>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, game_id, started_at, ended_at, duration_secs FROM sessions WHERE game_id = ?1 ORDER BY started_at DESC",
        )?;
        let rows = stmt
            .query_map([game_id], |r| {
                Ok(Session {
                    id: r.get(0)?,
                    game_id: r.get(1)?,
                    started_at: r.get(2)?,
                    ended_at: r.get(3)?,
                    duration_secs: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    // ---- tags --------------------------------------------------------------

    fn tags_of(&self, game_id: i64) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT t.name FROM game_tags gt JOIN tags t ON t.id = gt.tag_id WHERE gt.game_id = ?1 ORDER BY t.name COLLATE NOCASE",
        )?;
        let rows = stmt
            .query_map([game_id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn tags(&self) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT name FROM tags WHERE id IN (SELECT tag_id FROM game_tags) ORDER BY name COLLATE NOCASE",
        )?;
        let rows = stmt
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn add_tag(&self, game_id: i64, tag: &str) -> Result<Game> {
        let tag = tag.trim();
        if tag.is_empty() {
            return Err(Error::Other("Leerer Tag".into()));
        }
        self.conn
            .execute("INSERT OR IGNORE INTO tags (name) VALUES (?1)", [tag])?;
        self.conn.execute(
            "INSERT OR IGNORE INTO game_tags (game_id, tag_id) SELECT ?1, id FROM tags WHERE name = ?2",
            params![game_id, tag],
        )?;
        self.game(game_id)
    }

    pub fn remove_tag(&self, game_id: i64, tag: &str) -> Result<Game> {
        self.conn.execute(
            "DELETE FROM game_tags WHERE game_id = ?1 AND tag_id IN (SELECT id FROM tags WHERE name = ?2)",
            params![game_id, tag],
        )?;
        self.game(game_id)
    }

    // ---- collections -------------------------------------------------------

    fn collections_of(&self, game_id: i64) -> Result<Vec<i64>> {
        let mut stmt = self
            .conn
            .prepare("SELECT collection_id FROM collection_games WHERE game_id = ?1")?;
        let rows = stmt
            .query_map([game_id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn collections(&self) -> Result<Vec<Collection>> {
        let mut stmt = self.conn.prepare(
            "SELECT c.id, c.name, (SELECT COUNT(*) FROM collection_games cg WHERE cg.collection_id = c.id) \
             FROM collections c ORDER BY c.position, c.id",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Collection {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    game_count: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn create_collection(&self, name: &str) -> Result<Collection> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::Other("Der Name darf nicht leer sein".into()));
        }
        self.conn.execute(
            "INSERT INTO collections (name, position) VALUES (?1, (SELECT COALESCE(MAX(position), 0) + 1 FROM collections))",
            [name],
        )?;
        Ok(Collection {
            id: self.conn.last_insert_rowid(),
            name: name.into(),
            game_count: 0,
        })
    }

    pub fn rename_collection(&self, id: i64, name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::Other("Der Name darf nicht leer sein".into()));
        }
        self.conn.execute(
            "UPDATE collections SET name = ?1 WHERE id = ?2",
            params![name, id],
        )?;
        Ok(())
    }

    pub fn delete_collection(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM collections WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn set_in_collection(
        &self,
        collection_id: i64,
        game_id: i64,
        member: bool,
    ) -> Result<Game> {
        if member {
            self.conn.execute(
                "INSERT OR IGNORE INTO collection_games (collection_id, game_id) VALUES (?1, ?2)",
                params![collection_id, game_id],
            )?;
        } else {
            self.conn.execute(
                "DELETE FROM collection_games WHERE collection_id = ?1 AND game_id = ?2",
                params![collection_id, game_id],
            )?;
        }
        self.game(game_id)
    }

    // ---- saved views -------------------------------------------------------

    pub fn views(&self) -> Result<Vec<SavedView>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, definition FROM views ORDER BY position, id")?;
        let rows: Vec<(i64, String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        rows.into_iter()
            .map(|(id, name, def)| {
                Ok(SavedView {
                    id,
                    name,
                    definition: serde_json::from_str(&def)?,
                })
            })
            .collect()
    }

    /// Creates a view (`id = None`) or overwrites an existing one.
    pub fn save_view(
        &self,
        id: Option<i64>,
        name: &str,
        def: &ViewDefinition,
    ) -> Result<SavedView> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::Other("Der Name darf nicht leer sein".into()));
        }
        let json = serde_json::to_string(def)?;
        let id = match id {
            Some(id) => {
                self.conn.execute(
                    "UPDATE views SET name = ?1, definition = ?2 WHERE id = ?3",
                    params![name, json, id],
                )?;
                id
            }
            None => {
                self.conn.execute(
                    "INSERT INTO views (name, definition, position) VALUES (?1, ?2, (SELECT COALESCE(MAX(position), 0) + 1 FROM views))",
                    params![name, json],
                )?;
                self.conn.last_insert_rowid()
            }
        };
        Ok(SavedView {
            id,
            name: name.into(),
            definition: def.clone(),
        })
    }

    pub fn delete_view(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM views WHERE id = ?1", [id])?;
        Ok(())
    }

    // ---- boards --------------------------------------------------------------

    fn game_ids(&self) -> Result<HashSet<i64>> {
        let mut stmt = self.conn.prepare("SELECT id FROM games")?;
        let ids = stmt
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(ids)
    }

    /// All boards. Games deleted since a board was saved are left out.
    pub fn boards(&self) -> Result<Vec<Board>> {
        let ids = self.game_ids()?;
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, layout FROM boards ORDER BY position, id")?;
        let rows: Vec<(i64, String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        rows.into_iter()
            .map(|(id, name, layout)| {
                // A broken layout must not hide the board: show it empty.
                let layout: BoardLayout = serde_json::from_str(&layout).unwrap_or_default();
                Ok(Board {
                    id,
                    name,
                    fields: normalize_fields(layout.fields, |g| ids.contains(&g)),
                    background: normalize_background(layout.background),
                    follow_game: layout.follow_game,
                })
            })
            .collect()
    }

    pub fn board(&self, id: i64) -> Result<Board> {
        self.boards()?
            .into_iter()
            .find(|b| b.id == id)
            .ok_or_else(|| Error::Other("Board nicht gefunden".into()))
    }

    /// A new board with one empty field, so there is something to fill.
    pub fn create_board(&self, name: &str) -> Result<Board> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::Other("Der Name darf nicht leer sein".into()));
        }
        let layout = BoardLayout {
            fields: vec![BoardField {
                id: "f0".into(),
                title: "Neues Feld".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        self.conn.execute(
            "INSERT INTO boards (name, layout, position) VALUES (?1, ?2, (SELECT COALESCE(MAX(position), 0) + 1 FROM boards))",
            params![name, serde_json::to_string(&layout)?],
        )?;
        self.board(self.conn.last_insert_rowid())
    }

    /// Saves name and fields of an existing board (as cleaned up by
    /// [`normalize_fields`]) and returns what was stored.
    pub fn save_board(&self, board: &Board) -> Result<Board> {
        let name = board.name.trim();
        if name.is_empty() {
            return Err(Error::Other("Der Name darf nicht leer sein".into()));
        }
        let ids = self.game_ids()?;
        let layout = BoardLayout {
            fields: normalize_fields(board.fields.clone(), |g| ids.contains(&g)),
            background: normalize_background(board.background.clone()),
            follow_game: board.follow_game,
        };
        let changed = self.conn.execute(
            "UPDATE boards SET name = ?1, layout = ?2 WHERE id = ?3",
            params![name, serde_json::to_string(&layout)?, board.id],
        )?;
        if changed == 0 {
            return Err(Error::Other("Board nicht gefunden".into()));
        }
        self.board(board.id)
    }

    pub fn delete_board(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM boards WHERE id = ?1", [id])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
