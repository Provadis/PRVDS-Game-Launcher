//! Adding, changing and removing games.

use rusqlite::{OptionalExtension, Row, params};

use super::Library;
use super::bookmarks::{BOOKMARK_COLUMNS, bookmark_from_row};
use crate::bookmarks::Bookmark;
use crate::connectors::{InstalledGame, match_existing};
use crate::error::{Error, Result};
use crate::folders::process_exe_of;
use crate::model::{Game, GamePatch, GameSource, NewGame, Platform, Status};
use crate::msg;
use crate::util::now;

const GAME_COLUMNS: &str = "id, name, platform, platform_id, shortcut_path, original_path, journal_id, \
    launch_target, install_dir, process_exe, cover_path, hero_path, added_at, last_played, play_count, \
    playtime_secs, favorite, hidden, genre, release_year, developer, summary, launch_args, source, installed, \
    launch_with_bookmarks, store_platform, status, notes, size_bytes";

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

impl Library {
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

    /// Takes a game out of the library whose shortcut went back to the desktop.
    /// All that is known about it stays for the next import.
    pub fn put_away(&self, id: i64) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "UPDATE games SET away_since = ?2, journal_id = NULL, shortcut_path = '' WHERE id = ?1",
            params![id, now()],
        )?;
        tx.execute(
            "UPDATE sessions SET open = 0 WHERE game_id = ?1 AND open",
            [id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Gives a game the shortcut that was imported for it, and brings it back
    /// into the library if it was away. What the user set stays.
    pub fn give_shortcut(&self, id: i64, shortcut: &NewGame) -> Result<Game> {
        self.conn.execute(
            "UPDATE games SET away_since = NULL, journal_id = ?2, original_path = ?3, \
               shortcut_path = CASE source WHEN 'desktop' THEN ?4 ELSE shortcut_path END, \
               launch_target = CASE source WHEN 'desktop' THEN ?5 ELSE launch_target END, \
               platform_id = COALESCE(platform_id, ?6), \
               install_dir = COALESCE(install_dir, ?7), \
               process_exe = COALESCE(process_exe, ?8) \
             WHERE id = ?1",
            params![
                id,
                shortcut.journal_id,
                shortcut.original_path,
                shortcut.shortcut_path,
                shortcut.launch_target,
                shortcut.platform_id,
                shortcut.install_dir,
                shortcut.process_exe,
            ],
        )?;
        self.game(id)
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
        let away = self.away_games()?;
        let mut out = Vec::new();
        for f in found {
            let (target, args) = f.launch_parts();
            let back = || match_existing(f, &away);
            let Some(known) = match_existing(f, &existing).or_else(back) else {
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
            // Its shortcut is on the desktop: from now on the launcher starts it.
            self.conn.execute(
                "UPDATE games SET away_since = NULL, source = 'connector', launch_target = ?2, \
                 launch_args = ?3 WHERE id = ?1 AND away_since IS NOT NULL",
                params![known.id, target, args],
            )?;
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

    pub fn game(&self, id: i64) -> Result<Game> {
        let mut game = self
            .conn
            .query_row(
                &format!("SELECT {GAME_COLUMNS} FROM games WHERE id = ?1"),
                [id],
                game_from_row,
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(msg!("Dieses Spiel gibt es nicht mehr").detail(id)))?;
        game.tags = self.tags_of(id)?;
        game.collections = self.collections_of(id)?;
        game.bookmarks = self.bookmarks_of(id)?;
        Ok(game)
    }

    pub fn games(&self) -> Result<Vec<Game>> {
        self.games_where("away_since IS NULL")
    }

    /// Games that were put back on the desktop, see [`Self::put_away`].
    pub fn away_games(&self) -> Result<Vec<Game>> {
        self.games_where("away_since IS NOT NULL")
    }

    fn games_where(&self, condition: &str) -> Result<Vec<Game>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {GAME_COLUMNS} FROM games WHERE {condition} ORDER BY name COLLATE NOCASE"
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

    pub fn update_game(&self, id: i64, p: &GamePatch) -> Result<Game> {
        let tx = self.conn.unchecked_transaction()?;
        self.apply_patch(id, p)?;
        tx.commit()?;
        self.game(id)
    }

    /// Call within a transaction.
    pub(super) fn apply_patch(&self, id: i64, p: &GamePatch) -> Result<()> {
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
                return Err(Error::Reason(msg!("Der Name darf nicht leer sein")));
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
        // Its id may be given to a new game, which must not show up there.
        self.forget_on_boards()?;
        Ok(files)
    }
}
