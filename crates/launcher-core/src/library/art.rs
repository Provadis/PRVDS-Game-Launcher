//! Covers and hero images, with the ones a game had before.

use std::path::Path;

use rusqlite::{OptionalExtension, Row, params};

use super::{KEEP_PREVIOUS, Library};
use crate::artwork::ArtKind;
use crate::error::{Error, Result};
use crate::model::{ArtOrigin, ArtVersion, Game};
use crate::msg;
use crate::util::now;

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

impl Library {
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
            .ok_or_else(|| Error::NotFound(msg!("Dieses Bild gibt es nicht mehr").detail(art_id)))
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
    pub(super) fn make_current(&self, game_id: i64, art_id: i64, chosen: bool) -> Result<()> {
        let (kind, path): (String, String) = self
            .conn
            .query_row(
                "SELECT kind, path FROM art WHERE id = ?1 AND game_id = ?2",
                [art_id, game_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| {
                Error::NotFound(msg!("Dieses Bild gibt es nicht mehr").detail(art_id))
            })?;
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

    /// Games whose images were last checked before `before`, longest ago first.
    pub fn art_check_due(&self, before: i64) -> Result<Vec<i64>> {
        let mut stmt = self.conn.prepare(
            "SELECT id FROM games WHERE COALESCE(art_checked_at, 0) < ?1 AND away_since IS NULL \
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
}
