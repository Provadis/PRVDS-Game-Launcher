//! Changing many games at once, with undo.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::library::Library;
use crate::model::{Game, Status};
use crate::msg;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BulkAction {
    AddTag { tag: String },
    RemoveTag { tag: String },
    AddToCollection { collection_id: i64 },
    RemoveFromCollection { collection_id: i64 },
    Favorite { on: bool },
    Hidden { on: bool },
    Status { status: Status },
}

/// One change to some games.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkStep {
    pub ids: Vec<i64>,
    pub action: BulkAction,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkResult {
    /// All games the steps were about, as they are now.
    pub games: Vec<Game>,
    /// Steps that bring back exactly the state before. Empty if every game
    /// was that way already.
    pub undo: Vec<BulkStep>,
}

impl Library {
    /// Runs all steps, or none if one fails.
    pub fn bulk_edit(&self, steps: &[BulkStep]) -> Result<BulkResult> {
        let tx = self.conn().unchecked_transaction()?;
        let mut undo = Vec::new();
        for step in steps {
            undo.extend(run(&tx, step)?);
        }
        tx.commit()?;
        undo.reverse();
        let games = self
            .games()?
            .into_iter()
            .filter(|g| steps.iter().any(|s| s.ids.contains(&g.id)))
            .collect();
        Ok(BulkResult { games, undo })
    }
}

/// Applies a step and returns what takes it back: only for games it changed.
fn run(conn: &Connection, step: &BulkStep) -> Result<Vec<BulkStep>> {
    let mut exists = conn.prepare("SELECT 1 FROM games WHERE id = ?1")?;
    for id in &step.ids {
        if !exists.exists([id])? {
            return Err(Error::NotFound(
                msg!("Dieses Spiel gibt es nicht mehr").detail(id),
            ));
        }
    }
    let link = |sql: &str, other: i64| -> Result<Vec<i64>> {
        let mut stmt = conn.prepare(sql)?;
        let mut changed = Vec::new();
        for &id in &step.ids {
            if stmt.execute([id, other])? > 0 {
                changed.push(id);
            }
        }
        Ok(changed)
    };
    let set = |column: &str, on: bool| -> Result<Vec<i64>> {
        link(
            &format!("UPDATE games SET {column} = ?2 WHERE id = ?1 AND {column} <> ?2"),
            on.into(),
        )
    };
    let undo = match &step.action {
        BulkAction::AddTag { tag } => {
            let tag = tag.trim();
            if tag.is_empty() {
                return Err(Error::Reason(msg!("Leerer Tag")));
            }
            conn.execute("INSERT OR IGNORE INTO tags (name) VALUES (?1)", [tag])?;
            let id = tag_id(conn, tag)?.unwrap_or_default();
            let changed = link(
                "INSERT OR IGNORE INTO game_tags (game_id, tag_id) VALUES (?1, ?2)",
                id,
            )?;
            let tag = tag.to_string();
            vec![(changed, BulkAction::RemoveTag { tag })]
        }
        BulkAction::RemoveTag { tag } => {
            let changed = match tag_id(conn, tag.trim())? {
                Some(id) => link(
                    "DELETE FROM game_tags WHERE game_id = ?1 AND tag_id = ?2",
                    id,
                )?,
                None => Vec::new(),
            };
            let tag = tag.clone();
            vec![(changed, BulkAction::AddTag { tag })]
        }
        &BulkAction::AddToCollection { collection_id } => vec![(
            link(
                "INSERT OR IGNORE INTO collection_games (game_id, collection_id) VALUES (?1, ?2)",
                collection_id,
            )?,
            BulkAction::RemoveFromCollection { collection_id },
        )],
        &BulkAction::RemoveFromCollection { collection_id } => vec![(
            link(
                "DELETE FROM collection_games WHERE game_id = ?1 AND collection_id = ?2",
                collection_id,
            )?,
            BulkAction::AddToCollection { collection_id },
        )],
        &BulkAction::Favorite { on } => {
            vec![(set("favorite", on)?, BulkAction::Favorite { on: !on })]
        }
        &BulkAction::Hidden { on } => vec![(set("hidden", on)?, BulkAction::Hidden { on: !on })],
        &BulkAction::Status { status } => {
            // The games may have had different ones: one step back for each.
            let mut before: Vec<(Vec<i64>, BulkAction)> = Vec::new();
            for &id in &step.ids {
                let old: String =
                    conn.query_row("SELECT status FROM games WHERE id = ?1", [id], |r| r.get(0))?;
                let old = BulkAction::Status {
                    status: Status::parse(&old),
                };
                if old == step.action {
                    continue;
                }
                match before.iter_mut().find(|(_, a)| *a == old) {
                    Some((ids, _)) => ids.push(id),
                    None => before.push((vec![id], old)),
                }
                conn.execute(
                    "UPDATE games SET status = ?1 WHERE id = ?2",
                    params![status.as_str(), id],
                )?;
            }
            before
        }
    };
    Ok(undo
        .into_iter()
        .filter(|(ids, _)| !ids.is_empty())
        .map(|(ids, action)| BulkStep { ids, action })
        .collect())
}

fn tag_id(conn: &Connection, tag: &str) -> Result<Option<i64>> {
    Ok(conn
        .query_row("SELECT id FROM tags WHERE name = ?1", [tag], |r| r.get(0))
        .optional()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{GamePatch, NewGame};

    fn library(n: usize) -> (Library, Vec<i64>) {
        let lib = Library::open_in_memory().unwrap();
        let ids = (0..n)
            .map(|i| {
                let game = NewGame {
                    name: format!("Spiel {i:03}"),
                    ..Default::default()
                };
                lib.add_game(&game).unwrap().id
            })
            .collect();
        (lib, ids)
    }

    #[test]
    fn undo_brings_back_the_exact_state() {
        let (lib, ids) = library(6);
        let c = lib.create_collection("Koop").unwrap().id;
        // Some games are that way already.
        lib.add_tag(ids[0], "Souls").unwrap();
        lib.set_in_collection(c, ids[1], true).unwrap();
        for (id, status) in [(ids[2], Status::Playing), (ids[3], Status::Finished)] {
            let patch = GamePatch {
                status: Some(status),
                favorite: Some(true),
                hidden: Some(true),
                ..Default::default()
            };
            lib.update_game(id, &patch).unwrap();
        }
        let before = lib.games().unwrap();
        for action in [
            BulkAction::AddTag {
                tag: " souls ".into(),
            },
            BulkAction::AddTag { tag: "Neu".into() },
            BulkAction::RemoveTag {
                tag: "Souls".into(),
            },
            BulkAction::RemoveTag {
                tag: "Gibt es nicht".into(),
            },
            BulkAction::AddToCollection { collection_id: c },
            BulkAction::RemoveFromCollection { collection_id: c },
            BulkAction::Favorite { on: true },
            BulkAction::Favorite { on: false },
            BulkAction::Hidden { on: true },
            BulkAction::Status {
                status: Status::Playing,
            },
            BulkAction::Status {
                status: Status::None,
            },
        ] {
            let step = BulkStep {
                ids: ids[..5].to_vec(),
                action,
            };
            let done = lib.bulk_edit(std::slice::from_ref(&step)).unwrap();
            assert_eq!(done.games.len(), 5);
            assert_eq!(
                lib.games().unwrap() != before,
                !done.undo.is_empty(),
                "{step:?}"
            );
            // Doing it twice changes nothing more.
            assert!(lib.bulk_edit(&[step]).unwrap().undo.is_empty());
            lib.bulk_edit(&done.undo).unwrap();
            assert_eq!(lib.games().unwrap(), before);
        }
    }

    #[test]
    fn all_or_nothing() {
        let (lib, mut ids) = library(3);
        let before = lib.games().unwrap();
        ids.push(999);
        let step = |ids: &[i64], action| BulkStep {
            ids: ids.to_vec(),
            action,
        };
        let favorite = BulkAction::Favorite { on: true };
        assert!(lib.bulk_edit(&[step(&ids, favorite.clone())]).is_err());
        // Also when only a later step fails.
        let missing = BulkAction::AddToCollection { collection_id: 77 };
        let steps = [step(&ids[..3], favorite), step(&ids[..3], missing)];
        assert!(lib.bulk_edit(&steps).is_err());
        let empty = BulkAction::AddTag { tag: " ".into() };
        assert!(lib.bulk_edit(&[step(&ids[..3], empty)]).is_err());
        assert_eq!(lib.games().unwrap(), before);
    }

    #[test]
    fn many_games_are_quick() {
        let (lib, ids) = library(500);
        let start = std::time::Instant::now();
        let action = BulkAction::AddTag { tag: "Alle".into() };
        let done = lib.bulk_edit(&[BulkStep { ids, action }]).unwrap();
        assert_eq!(done.undo[0].ids.len(), 500);
        assert!(start.elapsed().as_millis() < 1500, "{:?}", start.elapsed());
    }
}
