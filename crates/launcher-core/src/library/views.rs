//! Saved views and boards.

use std::collections::HashSet;

use rusqlite::{OptionalExtension, params};

use super::Library;
use crate::boards::{
    Board, BoardField, BoardLayout, keep_places, normalize_background, normalize_fields,
};
use crate::error::{Error, Result};
use crate::msg;
use crate::query::{SavedView, ViewDefinition};

impl Library {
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
            return Err(Error::Reason(msg!("Der Name darf nicht leer sein")));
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

    fn game_ids(&self, condition: &str) -> Result<HashSet<i64>> {
        let sql = format!("SELECT id FROM games WHERE {condition}");
        let mut stmt = self.conn.prepare(&sql)?;
        let ids = stmt
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(ids)
    }

    /// All boards. Games that are away are left out, but keep their place.
    pub fn boards(&self) -> Result<Vec<Board>> {
        let ids = self.game_ids("away_since IS NULL")?;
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
            .ok_or_else(|| Error::Reason(msg!("Board nicht gefunden")))
    }

    /// A new board with one empty field, so there is something to fill.
    pub fn create_board(&self, name: &str) -> Result<Board> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::Reason(msg!("Der Name darf nicht leer sein")));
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

    /// Takes deleted games off the boards.
    pub(super) fn forget_on_boards(&self) -> Result<()> {
        let ids = self.game_ids("TRUE")?;
        let mut stmt = self.conn.prepare("SELECT id, layout FROM boards")?;
        let rows: Vec<(i64, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (id, json) in rows {
            let Ok(mut layout) = serde_json::from_str::<BoardLayout>(&json) else {
                continue;
            };
            layout.fields = normalize_fields(layout.fields, |g| ids.contains(&g));
            self.conn.execute(
                "UPDATE boards SET layout = ?1 WHERE id = ?2",
                params![serde_json::to_string(&layout)?, id],
            )?;
        }
        Ok(())
    }

    /// Saves name and fields of an existing board (as cleaned up by
    /// [`normalize_fields`]) and returns what was stored. Games that are away
    /// keep their places, unless something else is there now.
    pub fn save_board(&self, board: &Board) -> Result<Board> {
        let name = board.name.trim();
        if name.is_empty() {
            return Err(Error::Reason(msg!("Der Name darf nicht leer sein")));
        }
        let here = self.game_ids("away_since IS NULL")?;
        let away = self.game_ids("away_since IS NOT NULL")?;
        let stored: Option<String> = self
            .conn
            .query_row("SELECT layout FROM boards WHERE id = ?1", [board.id], |r| {
                r.get(0)
            })
            .optional()?;
        let stored: BoardLayout = stored
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default();
        let mut fields = normalize_fields(board.fields.clone(), |g| here.contains(&g));
        keep_places(&mut fields, &stored.fields, |g| away.contains(&g));
        let layout = BoardLayout {
            fields,
            background: normalize_background(board.background.clone()),
            follow_game: board.follow_game,
        };
        let changed = self.conn.execute(
            "UPDATE boards SET name = ?1, layout = ?2 WHERE id = ?3",
            params![name, serde_json::to_string(&layout)?, board.id],
        )?;
        if changed == 0 {
            return Err(Error::Reason(msg!("Board nicht gefunden")));
        }
        self.board(board.id)
    }

    pub fn delete_board(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM boards WHERE id = ?1", [id])?;
        Ok(())
    }
}
