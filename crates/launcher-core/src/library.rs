//! SQLite backed game library.

mod art;
mod bookmarks;
mod folders;
mod games;
mod groups;
mod schema;
mod sessions;
#[cfg(test)]
mod tests;
mod views;

use std::collections::HashMap;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

use crate::backup::{Backups, Reason, open_read_only};
use crate::error::{Error, Result};
use crate::msg;
use crate::util::now;

use schema::MIGRATIONS;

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

fn schema_version(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
}

fn refuse_newer(version: i64) -> Result<()> {
    if version > SCHEMA_VERSION {
        return Err(Error::Reason(msg!(
            "Diese Bibliothek stammt aus einer neueren Version der App. Installiere die neueste Version oder stelle eine Sicherung wieder her."
        )));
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
            return Err(Error::Reason(msg!(
                "Datenbank beschädigt: {error}",
                error = state
            )));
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
}
