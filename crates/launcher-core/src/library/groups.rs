//! Tags and collections.

use rusqlite::params;

use super::Library;
use crate::error::{Error, Result};
use crate::model::{Collection, Game};
use crate::msg;

impl Library {
    pub(super) fn tags_of(&self, game_id: i64) -> Result<Vec<String>> {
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
            "SELECT name FROM tags WHERE id IN (SELECT tag_id FROM game_tags JOIN games g ON g.id = game_id WHERE g.away_since IS NULL) ORDER BY name COLLATE NOCASE",
        )?;
        let rows = stmt
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn add_tag(&self, game_id: i64, tag: &str) -> Result<Game> {
        let tag = tag.trim();
        if tag.is_empty() {
            return Err(Error::Reason(msg!("Leerer Tag")));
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

    pub(super) fn collections_of(&self, game_id: i64) -> Result<Vec<i64>> {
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
            "SELECT c.id, c.name, (SELECT COUNT(*) FROM collection_games cg JOIN games g ON g.id = cg.game_id \
             WHERE cg.collection_id = c.id AND g.away_since IS NULL) \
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
            return Err(Error::Reason(msg!("Der Name darf nicht leer sein")));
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
            return Err(Error::Reason(msg!("Der Name darf nicht leer sein")));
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
}
