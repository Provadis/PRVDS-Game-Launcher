//! What to play next: a mix of games for the stage on the start page. All
//! from what the library knows, nothing is asked online.

use std::collections::HashMap;

use serde::Serialize;

use crate::model::{Game, Status};

const DAY: i64 = 86_400;
/// Not played for this long counts as "long ago".
const LONG_AGO: i64 = 60 * DAY;
const NEW: i64 = 21 * DAY;
/// A favourite genre is no reason to suggest what was just played.
const JUST_PLAYED: i64 = 7 * DAY;
const TOP_GENRES: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Reason {
    /// The user put it on the list.
    Planned,
    NeverPlayed,
    LongAgo,
    New,
    /// One of the most played genres.
    Genre {
        genre: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub game_id: i64,
    pub reason: Reason,
}

/// Up to `limit` games, taken in turn from each kind of reason. The same
/// `seed` gives the same ones. Leaves out the game played last, which the
/// stage shows anyway.
pub fn suggest(games: &[Game], seed: u64, limit: usize, now: i64) -> Vec<Suggestion> {
    let last = games
        .iter()
        .filter(|g| !g.hidden)
        .max_by_key(|g| g.last_played)
        .filter(|g| g.last_played.is_some())
        .map(|g| g.id);
    let mut pool: Vec<&Game> = games
        .iter()
        .filter(|g| g.installed && !g.hidden && Some(g.id) != last)
        .filter(|g| !matches!(g.status, Status::Dropped | Status::Finished))
        .collect();
    shuffle(&mut pool, seed);

    let top = top_genres(games);
    let mut kinds: Vec<Vec<Suggestion>> = vec![Vec::new(); 5];
    for g in &pool {
        let played = g.last_played.is_some() || g.playtime_secs > 0;
        let since = g.last_played.map(|t| now - t);
        let mut add = |kind: usize, reason| {
            kinds[kind].push(Suggestion {
                game_id: g.id,
                reason,
            });
        };
        if g.status == Status::Planned {
            add(0, Reason::Planned);
        }
        if !played {
            add(1, Reason::NeverPlayed);
        }
        if since.is_some_and(|s| s >= LONG_AGO) {
            add(2, Reason::LongAgo);
        }
        if now - g.added_at < NEW && !played {
            add(3, Reason::New);
        }
        if since.is_none_or(|s| s >= JUST_PLAYED)
            && let Some(genre) = top.iter().find(|t| genres(g).any(|x| same(x, t)))
        {
            let genre = genre.clone();
            add(4, Reason::Genre { genre });
        }
    }
    // Right after the import everything is new, which says nothing.
    if kinds[3].len() * 2 > pool.len() {
        kinds[3].clear();
    }
    shuffle(&mut kinds, seed ^ 0x5eed);

    let mut out: Vec<Suggestion> = Vec::new();
    let mut kinds: Vec<_> = kinds.into_iter().map(Vec::into_iter).collect();
    while out.len() < limit {
        let before = out.len();
        for kind in &mut kinds {
            if out.len() < limit
                && let Some(s) = kind.find(|s| out.iter().all(|o| o.game_id != s.game_id))
            {
                out.push(s);
            }
        }
        if out.len() == before {
            break;
        }
    }
    out
}

fn genres(g: &Game) -> impl Iterator<Item = &str> {
    let all = g.genre.as_deref().unwrap_or_default().split(',');
    all.map(str::trim).filter(|x| !x.is_empty())
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// The genres with the most playtime.
fn top_genres(games: &[Game]) -> Vec<String> {
    let mut time: HashMap<String, (i64, &str)> = HashMap::new();
    for g in games.iter().filter(|g| g.playtime_secs > 0) {
        for genre in genres(g) {
            time.entry(genre.to_lowercase()).or_insert((0, genre)).0 += g.playtime_secs;
        }
    }
    let mut out: Vec<_> = time.into_values().collect();
    out.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
    let top = out.into_iter().take(TOP_GENRES);
    top.map(|(_, genre)| genre.to_string()).collect()
}

/// Fisher-Yates with SplitMix64: good enough for shuffling, no dependency.
fn shuffle<T>(items: &mut [T], mut seed: u64) {
    for i in (1..items.len()).rev() {
        seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = seed;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        items.swap(i, ((x ^ (x >> 31)) % (i as u64 + 1)) as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Library;
    use crate::model::NewGame;

    const NOW: i64 = 1_800_000_000;

    /// Old, installed, never played games.
    fn games(n: usize) -> Vec<Game> {
        let lib = Library::open_in_memory().unwrap();
        for i in 0..n {
            let game = NewGame {
                name: format!("Spiel {i}"),
                ..Default::default()
            };
            lib.add_game(&game).unwrap();
        }
        let mut games = lib.games().unwrap();
        for g in &mut games {
            g.added_at = NOW - 200 * DAY;
        }
        games
    }

    fn played(g: &mut Game, days_ago: i64, hours: i64) {
        g.last_played = Some(NOW - days_ago * DAY);
        g.playtime_secs = hours * 3600;
    }

    #[test]
    fn mixes_reasons_without_repeating() {
        let mut g = games(20);
        played(&mut g[0], 0, 50);
        g[0].genre = Some("RPG, Action".into());
        for x in &mut g[1..6] {
            played(x, 90, 1);
        }
        g[6].added_at = NOW - DAY;
        g[7].genre = Some("rpg".into());
        g[8].status = Status::Planned;
        for seed in 0..50 {
            let out = suggest(&g, seed, 5, NOW);
            assert_eq!(out.len(), 5);
            let mut ids: Vec<_> = out.iter().map(|s| s.game_id).collect();
            ids.sort();
            ids.dedup();
            assert_eq!(ids.len(), 5);
            assert!(!ids.contains(&g[0].id));
            assert!(out.iter().any(|s| s.reason == Reason::LongAgo));
            assert_eq!(out, suggest(&g, seed, 5, NOW));
        }
        assert_ne!(suggest(&g, 1, 5, NOW), suggest(&g, 2, 5, NOW));
        // The genre as written where it was played most.
        let all: Vec<_> = (0..50).flat_map(|s| suggest(&g, s, 5, NOW)).collect();
        let genre = "RPG".to_string();
        assert!(all.iter().any(|s| s.reason
            == Reason::Genre {
                genre: genre.clone()
            }));
    }

    #[test]
    fn leaves_out_what_does_not_fit() {
        let mut g = games(5);
        g[0].hidden = true;
        g[1].installed = false;
        g[2].status = Status::Dropped;
        g[3].status = Status::Finished;
        let out = suggest(&g, 7, 5, NOW);
        assert_eq!(out.iter().map(|s| s.game_id).collect::<Vec<_>>(), [g[4].id]);
        // Everything played this week: nothing to suggest.
        for x in &mut g {
            played(x, 2, 3);
        }
        assert!(suggest(&g, 7, 5, NOW).is_empty());
        assert!(suggest(&[], 7, 5, NOW).is_empty());
    }

    #[test]
    fn a_fresh_import_is_not_called_new() {
        let mut g = games(10);
        for x in &mut g {
            x.added_at = NOW;
        }
        let out = suggest(&g, 3, 5, NOW);
        assert_eq!(out.len(), 5);
        assert!(out.iter().all(|s| s.reason == Reason::NeverPlayed));
    }
}
