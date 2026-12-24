//! Launches and playtime.

use rusqlite::{OptionalExtension, params};

use super::{Library, ProcessHint};
use crate::error::Result;
use crate::model::Session;
use crate::playtime::{OpenSession, TrackerEvent};

impl Library {
    /// What the tracker needs to recognise each game.
    pub fn process_hints(&self) -> Result<Vec<ProcessHint>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, install_dir, process_exe FROM games WHERE away_since IS NULL")?;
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
    pub(super) fn save_open_session(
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
}
