//! The user's own game folders, and corrections to what is found in them.

use std::collections::HashMap;

use rusqlite::params;

use super::Library;
use crate::connectors::{InstalledGame, match_existing};
use crate::error::Result;
use crate::folders::{Choice, GameFolder};
use crate::model::{Game, GamePatch, GameSource, Platform};
use crate::util::path_starts_with;

impl Library {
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
}
