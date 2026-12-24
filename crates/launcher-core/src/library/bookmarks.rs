//! Links, files and programs that belong to a game.

use rusqlite::{Row, params};

use super::Library;
use crate::bookmarks::{Bookmark, BookmarkInput, BookmarkKind};
use crate::error::{Error, Result};
use crate::model::Game;
use crate::msg;

pub(super) const BOOKMARK_COLUMNS: &str = "id, name, kind, target, args, enabled";

pub(super) fn bookmark_from_row(row: &Row) -> rusqlite::Result<Bookmark> {
    Ok(Bookmark {
        id: row.get(0)?,
        name: row.get(1)?,
        kind: BookmarkKind::parse(&row.get::<_, String>(2)?),
        target: row.get(3)?,
        args: row.get(4)?,
        enabled: row.get(5)?,
    })
}

impl Library {
    pub(super) fn bookmarks_of(&self, game_id: i64) -> Result<Vec<Bookmark>> {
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
                    return Err(Error::NotFound(msg!("Bookmark nicht gefunden").detail(id)));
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
}
