//! Playtime measurement.
//!
//! After a launch the tracker waits (up to [`START_TIMEOUT`]) for a process
//! that belongs to the game: its exe name matches, or it runs from the
//! install folder. The session lasts until no such process has been seen for
//! [`END_GRACE`] (covers launchers that restart the game exe).
//!
//! Games started elsewhere (Steam, a desktop shortcut, or before the app
//! itself) are picked up too: every tick also checks the whole library, see
//! [`Tracker::set_library`].
//!
//! The tracker is pure logic fed with process snapshots, so it is testable;
//! [`SystemProcesses`] provides real snapshots via `sysinfo`.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::model::Game;
use crate::scanner::launcher_exe_platform;
use crate::util::{file_name_of, path_starts_with};

pub const START_TIMEOUT: i64 = 180;
pub const END_GRACE: i64 = 20;
/// A game that shows up this long after a launch, say because the store
/// updated it first, still belongs to that launch.
pub const LATE_START: i64 = 2 * 3600;
/// Running sessions are saved this often.
pub const SAVE_INTERVAL: i64 = 300;
/// A longer gap between two looks at the processes counts as standby.
const STANDBY_GAP: i64 = 60;
/// Process start times are only exact to the second or so.
const RESUME_SLACK: i64 = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcInfo {
    pub pid: u32,
    /// Full exe path if known.
    pub exe: Option<String>,
    pub name: String,
    /// Process start, unix seconds, if known.
    pub started: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Matcher {
    pub install_dir: Option<String>,
    pub exe_name: Option<String>,
}

impl Matcher {
    pub fn of(game: &Game) -> Self {
        Self {
            install_dir: game.install_dir.clone(),
            exe_name: game.process_exe.clone(),
        }
    }

    pub fn is_usable(&self) -> bool {
        self.install_dir.is_some() || self.exe_name.is_some()
    }

    /// For spotting games nobody launched through the app, only clues that
    /// point at one game: an exe name, or an install folder that is not a
    /// drive or a shared library folder like `Program Files`.
    fn for_detection(&self) -> Option<Matcher> {
        let install_dir = self.install_dir.clone().filter(|d| is_specific_dir(d));
        let exe_name = self.exe_name.clone().filter(|e| !e.trim().is_empty());
        let m = Matcher {
            install_dir,
            exe_name,
        };
        m.is_usable().then_some(m)
    }

    /// How well a process fits. `None` when it does not match.
    fn fit(&self, p: &ProcInfo) -> Option<Fit> {
        if !self.matches(p) {
            return None;
        }
        let exe_name = p.exe.as_deref().map(file_name_of).unwrap_or(&p.name);
        let named = self
            .exe_name
            .as_deref()
            .is_some_and(|w| exe_name.eq_ignore_ascii_case(w));
        Some(match (&self.install_dir, &p.exe) {
            (Some(dir), Some(exe)) if path_starts_with(exe, dir) => {
                if named {
                    Fit::Both(dir.len())
                } else {
                    Fit::Folder(dir.len())
                }
            }
            (Some(_), Some(_)) => Fit::NameElsewhere,
            _ => Fit::Name,
        })
    }

    pub fn matches(&self, p: &ProcInfo) -> bool {
        let exe_name = p.exe.as_deref().map(file_name_of).unwrap_or(&p.name);
        if launcher_exe_platform(exe_name).is_some() {
            return false;
        }
        // Helpers that live in game folders but are not the game.
        let lower = exe_name.to_ascii_lowercase();
        if [
            "crashreport",
            "crashhandler",
            "unitycrashhandler",
            "easyanticheat",
            "be_service",
            "vc_redist",
            "dxsetup",
        ]
        .iter()
        .any(|h| lower.contains(h))
        {
            return false;
        }
        if let Some(want) = &self.exe_name
            && exe_name.eq_ignore_ascii_case(want)
        {
            return true;
        }
        match (&self.install_dir, &p.exe) {
            (Some(dir), Some(exe)) => path_starts_with(exe, dir),
            _ => false,
        }
    }
}

/// How well a process fits a game, worst first. A deeper folder beats a
/// shallower one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    /// The right exe name, but outside the game's folder. Names like
    /// `Game.exe` are common, so any other clue is better.
    NameElsewhere,
    Folder(usize),
    /// The right exe name, and nothing known about the folder.
    Name,
    Both(usize),
}

fn path_key(path: &str) -> String {
    path.replace('/', "\\").to_lowercase()
}

/// Whether a folder names one game rather than a drive or a folder many
/// games share.
fn is_specific_dir(dir: &str) -> bool {
    let norm = dir.replace('/', "\\").to_lowercase();
    let parts: Vec<&str> = norm
        .split('\\')
        .filter(|s| !s.is_empty() && !s.ends_with(':'))
        .collect();
    let Some(last) = parts.last() else {
        return false;
    };
    const SHARED: [&str; 14] = [
        "program files",
        "program files (x86)",
        "programdata",
        "windows",
        "system32",
        "users",
        "appdata",
        "local",
        "roaming",
        "games",
        "common",
        "steamapps",
        "steamlibrary",
        "epic games",
    ];
    !SHARED.contains(last)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum TrackerEvent {
    /// `detected`: the game was not started through the app, so the start is
    /// not counted yet.
    #[serde(rename_all = "camelCase")]
    Started {
        game_id: i64,
        at: i64,
        detected: bool,
        /// The app was restarted meanwhile; its session goes on.
        resumed: bool,
        /// Seconds played so far.
        duration_secs: i64,
    },
    /// Where a running session stands, so little is lost if the app dies.
    #[serde(rename_all = "camelCase")]
    Progress {
        game_id: i64,
        seen_at: i64,
        duration_secs: i64,
    },
    #[serde(rename_all = "camelCase")]
    Ended {
        game_id: i64,
        started_at: i64,
        ended_at: i64,
        /// Seconds played, without standby.
        duration_secs: i64,
    },
    /// No game process appeared after the launch.
    #[serde(rename_all = "camelCase")]
    NotDetected { game_id: i64 },
}

#[derive(Debug)]
struct Watch {
    matcher: Matcher,
    launched_at: i64,
    started_at: Option<i64>,
    last_seen: i64,
    /// Seconds played up to `last_seen`.
    played: i64,
    /// Seconds of standby since `last_seen`.
    slept: i64,
    /// When the session was last saved.
    saved_at: i64,
}

impl Watch {
    fn new(matcher: Matcher, launched_at: i64, started_at: Option<i64>, now: i64) -> Self {
        Self {
            matcher,
            launched_at,
            started_at,
            last_seen: now,
            played: started_at.map_or(0, |at| (now - at).max(0)),
            slept: 0,
            saved_at: now,
        }
    }

    /// Seconds since the game was last seen, without standby.
    fn unseen_for(&self, now: i64) -> i64 {
        now - self.last_seen - self.slept
    }
}

/// A session the app did not get to finish, as it was last saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenSession {
    pub game_id: i64,
    pub started_at: i64,
    pub seen_at: i64,
    pub duration_secs: i64,
}

#[derive(Debug, Default)]
pub struct Tracker {
    watches: HashMap<i64, Watch>,
    /// Every game in the library, for spotting games started elsewhere.
    library: Vec<(i64, Matcher)>,
    /// Bookmarked programs (lower case paths). One that lives in a game's
    /// folder, like a mod tool, is not the game.
    helpers: HashSet<String>,
    /// Sessions from before the app was restarted, until the first look at
    /// the processes tells whether they go on.
    unfinished: Vec<OpenSession>,
    /// Launches that were given up on, with their time: the game may still
    /// show up, and was counted already.
    late: HashMap<i64, i64>,
    last_tick: Option<i64>,
}

impl Tracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a launch. A second launch of a running game is ignored.
    pub fn launched(&mut self, game_id: i64, matcher: Matcher, now: i64) {
        if !matcher.is_usable() {
            return;
        }
        self.late.remove(&game_id);
        self.watches
            .entry(game_id)
            .or_insert(Watch::new(matcher, now, None, now));
    }

    /// Hands over the sessions that were still open when the app last ended.
    pub fn resume(&mut self, sessions: Vec<OpenSession>) {
        self.unfinished = sessions;
    }

    pub fn running(&self) -> HashSet<i64> {
        self.watches
            .iter()
            .filter(|(_, w)| w.started_at.is_some())
            .map(|(id, _)| *id)
            .collect()
    }

    pub fn is_watching(&self) -> bool {
        !self.watches.is_empty()
    }

    /// The games to look out for when they are started outside the app.
    pub fn set_library(&mut self, games: impl IntoIterator<Item = (i64, Matcher)>) {
        self.library = games
            .into_iter()
            .filter_map(|(id, m)| Some((id, m.for_detection()?)))
            .collect();
    }

    /// Programs that must not count as a game just because of their folder.
    pub fn set_helpers(&mut self, paths: impl IntoIterator<Item = String>) {
        self.helpers = paths.into_iter().map(|p| path_key(&p)).collect();
    }

    fn is_helper(&self, p: &ProcInfo) -> bool {
        let Some(exe) = &p.exe else { return false };
        if !self.helpers.contains(&path_key(exe)) {
            return false;
        }
        // Unless it is the exe of a game itself.
        let name = file_name_of(exe);
        !self
            .library
            .iter()
            .map(|(_, m)| m)
            .chain(self.watches.values().map(|w| &w.matcher))
            .filter_map(|m| m.exe_name.as_deref())
            .any(|e| e.eq_ignore_ascii_case(name))
    }

    /// Whether the game runs or was just launched, going by a fresh snapshot
    /// too: a game started elsewhere may not have been noticed yet.
    pub fn is_active(&self, game_id: i64, matcher: &Matcher, procs: &[ProcInfo]) -> bool {
        self.watches.contains_key(&game_id)
            || matcher.for_detection().is_some_and(|m| {
                let own = Some((game_id, &m));
                procs
                    .iter()
                    .any(|p| !self.is_helper(p) && self.owner(p, own) == Some(game_id))
            })
    }

    /// The one game a process belongs to, so it never counts for two. `extra`
    /// is a game that may not be in the library list yet.
    fn owner(&self, p: &ProcInfo, extra: Option<(i64, &Matcher)>) -> Option<i64> {
        let watched = |id: &i64| {
            self.watches.contains_key(id) || self.unfinished.iter().any(|s| s.game_id == *id)
        };
        let others = self.library.iter().map(|(id, m)| (*id, m)).chain(extra);
        let fits: Vec<(Fit, bool, i64)> = self
            .watches
            .iter()
            .map(|(id, w)| (*id, &w.matcher))
            .chain(others.filter(|(id, _)| !self.watches.contains_key(id)))
            .filter_map(|(id, m)| Some((m.fit(p)?, watched(&id), id)))
            .collect();
        let best = |fits: &mut dyn Iterator<Item = &(Fit, bool, i64)>| {
            fits.max_by_key(|&&(fit, watched, id)| (fit, watched, std::cmp::Reverse(id)))
                .copied()
        };
        let first = best(&mut fits.iter())?;
        if first.0 == Fit::Name && !first.1 {
            // Runs from the folder of a game that was just started.
            let mut started = fits
                .iter()
                .filter(|(fit, watched, _)| *watched && matches!(fit, Fit::Folder(_)));
            if let Some((_, _, id)) = best(&mut started) {
                return Some(id);
            }
        }
        Some(first.2)
    }

    pub fn tick(&mut self, procs: &[ProcInfo], now: i64) -> Vec<TrackerEvent> {
        let procs: Vec<ProcInfo> = procs
            .iter()
            .filter(|p| !self.is_helper(p))
            .cloned()
            .collect();
        let procs = procs.as_slice();
        // The app looks every few seconds. A much longer gap means that the
        // computer was asleep, which does not count as playing.
        let gap = self.last_tick.map_or(0, |t| now - t);
        self.last_tick = Some(now);
        if gap > STANDBY_GAP {
            for w in self.watches.values_mut() {
                w.slept += gap;
            }
        }
        let owned: Vec<(i64, &ProcInfo)> = procs
            .iter()
            .filter_map(|p| Some((self.owner(p, None)?, p)))
            .collect();
        let mut events = self.pick_up(&owned, now);
        events.extend(self.detect(&owned, now));
        let mut done = Vec::new();
        for (&game_id, w) in self.watches.iter_mut() {
            let seen = owned.iter().any(|(id, _)| *id == game_id);
            match (w.started_at, seen) {
                (None, true) => {
                    *w = Watch::new(w.matcher.clone(), w.launched_at, Some(now), now);
                    events.push(TrackerEvent::Started {
                        game_id,
                        at: now,
                        detected: false,
                        resumed: false,
                        duration_secs: 0,
                    });
                }
                (None, false) if now - w.launched_at - w.slept > START_TIMEOUT => {
                    events.push(TrackerEvent::NotDetected { game_id });
                    self.late.insert(game_id, w.launched_at);
                    done.push(game_id);
                }
                (Some(_), true) => {
                    w.played += w.unseen_for(now).max(0);
                    w.last_seen = now;
                    w.slept = 0;
                    if now - w.saved_at >= SAVE_INTERVAL {
                        w.saved_at = now;
                        events.push(progress(game_id, w));
                    }
                }
                (Some(started), false) if w.unseen_for(now) >= END_GRACE => {
                    events.push(TrackerEvent::Ended {
                        game_id,
                        started_at: started,
                        ended_at: w.last_seen,
                        duration_secs: w.played,
                    });
                    done.push(game_id);
                }
                _ => {}
            }
        }
        for id in done {
            self.watches.remove(&id);
        }
        events
    }

    /// Where all running sessions stand, for saving them before the app ends.
    pub fn progress(&self) -> Vec<TrackerEvent> {
        self.watches
            .iter()
            .filter(|(_, w)| w.started_at.is_some())
            .map(|(&id, w)| progress(id, w))
            .collect()
    }

    /// Continues unfinished sessions whose game still runs, and ends the rest
    /// where they were last saved.
    fn pick_up(&mut self, owned: &[(i64, &ProcInfo)], now: i64) -> Vec<TrackerEvent> {
        let mut events = Vec::new();
        for s in std::mem::take(&mut self.unfinished) {
            let matcher = self
                .library
                .iter()
                .find(|(id, _)| *id == s.game_id)
                .map(|(_, m)| m.clone());
            // A process that started later belongs to a new session.
            let runs = owned.iter().any(|(id, p)| {
                *id == s.game_id && p.started.is_none_or(|at| at <= s.seen_at + RESUME_SLACK)
            });
            if let Some(matcher) = matcher.filter(|_| runs)
                && !self.watches.contains_key(&s.game_id)
            {
                let mut w = Watch::new(matcher, s.started_at, Some(s.started_at), now);
                w.played = s.duration_secs + (now - s.seen_at).max(0);
                events.push(TrackerEvent::Started {
                    game_id: s.game_id,
                    at: s.started_at,
                    detected: false,
                    resumed: true,
                    duration_secs: w.played,
                });
                self.watches.insert(s.game_id, w);
            } else {
                events.push(TrackerEvent::Ended {
                    game_id: s.game_id,
                    started_at: s.started_at,
                    ended_at: s.seen_at,
                    duration_secs: s.duration_secs,
                });
            }
        }
        events
    }

    /// Starts watching library games that run without having been launched
    /// here.
    fn detect(&mut self, owned: &[(i64, &ProcInfo)], now: i64) -> Vec<TrackerEvent> {
        let mut found: HashMap<i64, i64> = HashMap::new();
        for &(id, p) in owned {
            // Count from when the game really started (it may have been
            // running before the app), but never from the future.
            let at = p.started.filter(|&s| s > 0 && s <= now).unwrap_or(now);
            let e = found.entry(id).or_insert(at);
            *e = (*e).min(at);
        }
        let mut events = Vec::new();
        for (game_id, at) in found {
            if self.watches.contains_key(&game_id) {
                continue;
            }
            let Some((_, matcher)) = self.library.iter().find(|(id, _)| *id == game_id) else {
                continue;
            };
            let watch = Watch::new(matcher.clone(), at, Some(at), now);
            // Launched here, it just took long to start.
            let late = self
                .late
                .remove(&game_id)
                .is_some_and(|launched| at - launched <= LATE_START);
            events.push(TrackerEvent::Started {
                game_id,
                at,
                detected: !late,
                resumed: false,
                duration_secs: watch.played,
            });
            self.watches.insert(game_id, watch);
        }
        events.sort_by_key(|e| match e {
            TrackerEvent::Started { game_id, .. } => *game_id,
            _ => 0,
        });
        events
    }
}

fn progress(game_id: i64, w: &Watch) -> TrackerEvent {
    TrackerEvent::Progress {
        game_id,
        seen_at: w.last_seen,
        duration_secs: w.played,
    }
}

/// Process snapshots of the running system. Without access to the system
/// they are empty.
pub struct SystemProcesses {
    sys: Option<sysinfo::System>,
}

impl Default for SystemProcesses {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemProcesses {
    pub fn new() -> Self {
        Self {
            sys: sysinfo::System::new()
                .inspect_err(|e| log::warn!("Prozesse sind nicht lesbar: {e}"))
                .ok(),
        }
    }

    pub fn snapshot(&mut self) -> Vec<ProcInfo> {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, UpdateKind};
        let Some(sys) = &mut self.sys else {
            return Vec::new();
        };
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet),
        );
        sys.processes()
            .iter()
            .map(|(pid, p)| ProcInfo {
                pid: pid.as_u32(),
                exe: p.exe().map(|e| e.to_string_lossy().into_owned()),
                name: p.name().to_string_lossy().into_owned(),
                started: i64::try_from(p.start_time()).ok(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(pid: u32, exe: &str) -> ProcInfo {
        ProcInfo {
            pid,
            exe: Some(exe.into()),
            name: file_name_of(exe).into(),
            started: None,
        }
    }

    fn matcher() -> Matcher {
        Matcher {
            install_dir: Some(r"D:\SteamLibrary\steamapps\common\Valheim".into()),
            exe_name: None,
        }
    }

    #[test]
    fn matches_by_dir_and_name() {
        let m = matcher();
        assert!(m.matches(&proc(
            1,
            r"D:\SteamLibrary\steamapps\common\Valheim\valheim.exe"
        )));
        assert!(!m.matches(&proc(
            2,
            r"D:\SteamLibrary\steamapps\common\Valheim\UnityCrashHandler64.exe"
        )));
        assert!(!m.matches(&proc(3, r"C:\Program Files (x86)\Steam\steam.exe")));
        let m = Matcher {
            install_dir: None,
            exe_name: Some("Diablo IV.exe".into()),
        };
        assert!(m.matches(&ProcInfo {
            pid: 4,
            exe: None,
            name: "diablo iv.exe".into(),
            started: None,
        }));
    }

    /// Ticks while the game runs, without expecting an end. Returns how often
    /// the session was saved.
    fn play(t: &mut Tracker, game: &ProcInfo, from: i64, to: i64) -> usize {
        let mut saves = 0;
        for now in (from..=to).step_by(5) {
            for e in t.tick(std::slice::from_ref(game), now) {
                assert!(matches!(e, TrackerEvent::Progress { .. }), "{e:?}");
                saves += 1;
            }
        }
        saves
    }

    #[test]
    fn saves_while_playing_and_skips_standby() {
        let game = proc(10, r"D:\SteamLibrary\steamapps\common\Valheim\valheim.exe");
        let mut t = Tracker::new();
        t.launched(1, matcher(), 0);
        t.tick(std::slice::from_ref(&game), 0);
        assert_eq!(play(&mut t, &game, 5, 1200), 4);
        assert_eq!(
            t.progress(),
            [TrackerEvent::Progress {
                game_id: 1,
                seen_at: 1200,
                duration_secs: 1200
            }]
        );
        // Asleep for eight hours; at first the game is not listed yet.
        let wake = 1200 + 8 * 3600;
        assert!(t.tick(&[], wake).is_empty());
        play(&mut t, &game, wake + 5, wake + 600);
        t.tick(&[], wake + 610);
        assert_eq!(
            t.tick(&[], wake + 620),
            [TrackerEvent::Ended {
                game_id: 1,
                started_at: 0,
                ended_at: wake + 600,
                duration_secs: 1800
            }]
        );
        // Nothing to save any more.
        assert!(t.progress().is_empty());
        assert!(t.tick(&[], wake + 2000).is_empty());
    }

    fn open_session() -> OpenSession {
        OpenSession {
            game_id: 1,
            started_at: 1000,
            seen_at: 1900,
            duration_secs: 800,
        }
    }

    #[test]
    fn resumes_a_session_after_a_restart() {
        let mut game = proc(10, r"D:\SteamLibrary\steamapps\common\Valheim\valheim.exe");
        game.started = Some(1000);
        let mut t = Tracker::new();
        t.set_library([(1, matcher())]);
        t.resume(vec![open_session()]);
        assert_eq!(
            t.tick(std::slice::from_ref(&game), 2000),
            [TrackerEvent::Started {
                game_id: 1,
                at: 1000,
                detected: false,
                resumed: true,
                duration_secs: 900
            }]
        );
        assert!(t.tick(&[game], 2005).is_empty());
    }

    #[test]
    fn ends_a_session_whose_game_is_gone() {
        let ended = TrackerEvent::Ended {
            game_id: 1,
            started_at: 1000,
            ended_at: 1900,
            duration_secs: 800,
        };
        let mut t = Tracker::new();
        t.set_library([(1, matcher())]);
        t.resume(vec![open_session()]);
        assert_eq!(t.tick(&[], 5000), std::slice::from_ref(&ended));
        assert!(t.tick(&[], 5010).is_empty());

        // Runs again, but was started after the last save: a new session.
        let mut game = proc(10, r"D:\SteamLibrary\steamapps\common\Valheim\valheim.exe");
        game.started = Some(4000);
        t.resume(vec![open_session()]);
        let events = t.tick(&[game], 5020);
        assert_eq!(events[0], ended);
        assert!(matches!(
            events[1],
            TrackerEvent::Started {
                at: 4000,
                detected: true,
                resumed: false,
                ..
            }
        ));
    }

    #[test]
    fn full_session() {
        let mut t = Tracker::new();
        t.launched(1, matcher(), 0);
        let game = proc(10, r"D:\SteamLibrary\steamapps\common\Valheim\valheim.exe");
        let steam = proc(5, r"C:\Program Files (x86)\Steam\steam.exe");

        assert!(t.tick(std::slice::from_ref(&steam), 5).is_empty());
        assert_eq!(
            t.tick(&[steam.clone(), game.clone()], 30),
            vec![TrackerEvent::Started {
                game_id: 1,
                at: 30,
                detected: false,
                resumed: false,
                duration_secs: 0
            }]
        );
        assert_eq!(t.running(), HashSet::from([1]));
        play(&mut t, &game, 30, 3600);
        // Gone briefly (restart): no end yet.
        assert!(t.tick(&[], 3605).is_empty());
        assert!(t.tick(std::slice::from_ref(&game), 3610).is_empty());
        assert!(t.tick(&[], 3620).is_empty());
        assert_eq!(
            t.tick(&[], 3640),
            vec![TrackerEvent::Ended {
                game_id: 1,
                started_at: 30,
                ended_at: 3610,
                duration_secs: 3580
            }]
        );
        assert!(!t.is_watching());
    }

    #[test]
    fn gives_up_when_nothing_starts() {
        let mut t = Tracker::new();
        t.launched(1, matcher(), 0);
        for now in (0..=START_TIMEOUT).step_by(10) {
            assert!(t.tick(&[], now).is_empty());
        }
        assert_eq!(
            t.tick(&[], START_TIMEOUT + 1),
            vec![TrackerEvent::NotDetected { game_id: 1 }]
        );
        assert!(!t.is_watching());
    }

    #[test]
    fn ignores_unusable_matchers() {
        let mut t = Tracker::new();
        t.launched(1, Matcher::default(), 0);
        assert!(!t.is_watching());
    }

    #[test]
    fn detects_games_started_elsewhere() {
        let mut t = Tracker::new();
        t.set_library([
            (1, matcher()),
            // A folder many games share is no clue.
            (
                2,
                Matcher {
                    install_dir: Some(r"D:\SteamLibrary\steamapps\common".into()),
                    exe_name: None,
                },
            ),
            (3, Matcher::default()),
        ]);
        let mut game = proc(10, r"D:\SteamLibrary\steamapps\common\Valheim\valheim.exe");
        // Already running for an hour when the app looked.
        game.started = Some(400);
        let steam = proc(5, r"C:\Program Files (x86)\Steam\steam.exe");
        assert!(t.tick(std::slice::from_ref(&steam), 4000).is_empty());
        assert_eq!(
            t.tick(&[steam, game.clone()], 4005),
            vec![TrackerEvent::Started {
                game_id: 1,
                at: 400,
                detected: true,
                resumed: false,
                duration_secs: 3605
            }]
        );
        assert_eq!(t.running(), HashSet::from([1]));
        assert!(t.tick(std::slice::from_ref(&game), 4010).is_empty());
        assert!(t.tick(&[], 4015).is_empty());
        assert_eq!(
            t.tick(&[], 4030),
            vec![TrackerEvent::Ended {
                game_id: 1,
                started_at: 400,
                ended_at: 4010,
                duration_secs: 3610
            }]
        );
        assert!(!t.is_watching());
    }

    #[test]
    fn a_launch_is_not_detected_twice() {
        let mut t = Tracker::new();
        t.set_library([(1, matcher())]);
        t.launched(1, matcher(), 0);
        let game = proc(10, r"D:\SteamLibrary\steamapps\common\Valheim\valheim.exe");
        assert_eq!(
            t.tick(std::slice::from_ref(&game), 10),
            vec![TrackerEvent::Started {
                game_id: 1,
                at: 10,
                detected: false,
                resumed: false,
                duration_secs: 0
            }]
        );
    }

    #[test]
    fn exe_name_beats_folder() {
        let mut t = Tracker::new();
        t.set_library([
            (
                1,
                Matcher {
                    install_dir: Some(r"C:\Games\Riot Games".into()),
                    exe_name: None,
                },
            ),
            (
                2,
                Matcher {
                    install_dir: None,
                    exe_name: Some("VALORANT-Win64-Shipping.exe".into()),
                },
            ),
        ]);
        let p = proc(
            1,
            r"C:\Games\Riot Games\VALORANT\live\ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe",
        );
        let ev = t.tick(&[p], 100);
        assert_eq!(
            ev,
            vec![TrackerEvent::Started {
                game_id: 2,
                at: 100,
                detected: true,
                resumed: false,
                duration_secs: 0
            }]
        );
    }

    /// Alpha and Beta, both with a `Game.exe` in a folder of their own.
    fn same_exe() -> [(i64, Matcher); 2] {
        [(1, "Alpha"), (2, "Beta")].map(|(id, name)| {
            let matcher = Matcher {
                install_dir: Some(format!(r"D:\Spiele\{name}")),
                exe_name: Some("Game.exe".into()),
            };
            (id, matcher)
        })
    }

    #[test]
    fn the_folder_decides_between_equal_exe_names() {
        let beta = proc(1, r"D:\Spiele\Beta\Game.exe");
        // Started elsewhere, through the app, and with only the folder known.
        let mut elsewhere = Tracker::new();
        elsewhere.set_library(same_exe());
        let mut launched = Tracker::new();
        launched.set_library(same_exe());
        launched.launched(2, same_exe()[1].1.clone(), 0);
        let mut folder_only = Tracker::new();
        let mut games = same_exe();
        games[1].1.exe_name = None;
        folder_only.set_library(games);
        for mut t in [elsewhere, launched, folder_only] {
            assert!(!t.is_active(1, &same_exe()[0].1, std::slice::from_ref(&beta)));
            assert_eq!(t.tick(std::slice::from_ref(&beta), 10).len(), 1);
            assert_eq!(t.running(), HashSet::from([2]));
        }
        // Alpha was launched but does not run yet: Beta must not count for it.
        let mut t = Tracker::new();
        t.set_library(same_exe());
        t.launched(1, same_exe()[0].1.clone(), 0);
        t.tick(std::slice::from_ref(&beta), 10);
        assert_eq!(t.running(), HashSet::from([2]));
        t.tick(&[beta, proc(2, r"D:\Spiele\Alpha\Game.exe")], 15);
        assert_eq!(t.running(), HashSet::from([1, 2]));
    }

    #[test]
    fn one_clue_is_enough() {
        let mut t = Tracker::new();
        let exe = |name: &str| Matcher {
            install_dir: None,
            exe_name: Some(name.into()),
        };
        t.set_library([(1, matcher()), (2, exe("Hades.exe")), (3, exe("Game.exe"))]);
        let procs = [
            proc(1, r"D:\SteamLibrary\steamapps\common\Valheim\valheim.exe"),
            proc(2, r"E:\Irgendwo\Hades.exe"),
        ];
        assert_eq!(t.tick(&procs, 10).len(), 2);
        // The exe moved out of the folder we know.
        let mut t = Tracker::new();
        t.set_library(same_exe().into_iter().take(1));
        assert_eq!(t.tick(&[proc(1, r"E:\Neu\Game.exe")], 10).len(), 1);
    }

    #[test]
    fn a_launched_game_keeps_its_process() {
        let mut t = Tracker::new();
        let other = Matcher {
            install_dir: None,
            exe_name: Some("valheim.exe".into()),
        };
        t.set_library([(1, other), (2, matcher())]);
        t.launched(2, matcher(), 0);
        let game = proc(1, r"D:\SteamLibrary\steamapps\common\Valheim\valheim.exe");
        assert_eq!(t.tick(std::slice::from_ref(&game), 10).len(), 1);
        assert_eq!(t.running(), HashSet::from([2]));
    }

    #[test]
    fn a_late_start_belongs_to_its_launch() {
        let game = proc(1, r"D:\SteamLibrary\steamapps\common\Valheim\valheim.exe");
        let starts = |after: i64| {
            let mut t = Tracker::new();
            t.set_library([(1, matcher())]);
            t.launched(1, matcher(), 0);
            t.tick(&[], 0);
            (10..after)
                .step_by(10)
                .for_each(|now| drop(t.tick(&[], now)));
            let first = t.tick(std::slice::from_ref(&game), after).remove(0);
            let end = after + 600;
            play(&mut t, &game, after, end);
            t.tick(&[], end + 30);
            let second = t.tick(std::slice::from_ref(&game), end + 60).remove(0);
            [first, second].map(|e| match e {
                TrackerEvent::Started { detected, .. } => detected,
                other => panic!("{other:?}"),
            })
        };
        // Playing it again counts, also soon after.
        assert_eq!(starts(250), [false, true]);
        assert_eq!(starts(LATE_START + 60), [true, true]);
    }

    #[test]
    fn bookmarked_programs_are_not_the_game() {
        let tool = proc(7, r"D:\SteamLibrary\steamapps\common\Valheim\ModTool.exe");
        let game = proc(8, r"D:\SteamLibrary\steamapps\common\Valheim\valheim.exe");
        let mut t = Tracker::new();
        t.set_library([(1, matcher())]);
        t.set_helpers(["d:/SteamLibrary/steamapps/common/Valheim/modtool.exe".into()]);
        assert!(!t.is_active(1, &matcher(), std::slice::from_ref(&tool)));
        assert!(t.tick(std::slice::from_ref(&tool), 10).is_empty());
        // Started elsewhere and not noticed by a tick yet.
        assert!(t.is_active(1, &matcher(), &[tool.clone(), game.clone()]));
        assert_eq!(t.tick(&[tool.clone(), game], 20).len(), 1);
        assert!(t.is_active(1, &matcher(), &[]));
        // The game ends although the tool stays open.
        assert_eq!(t.tick(std::slice::from_ref(&tool), 60).len(), 1);

        // A bookmark on the game's own exe does not hide the game.
        let own = Matcher {
            install_dir: None,
            exe_name: Some("ModTool.exe".into()),
        };
        t.set_library([(1, own)]);
        assert_eq!(t.tick(&[tool], 100).len(), 1);
    }

    #[test]
    fn shared_folders_are_no_clue() {
        assert!(!is_specific_dir(r"C:\"));
        assert!(!is_specific_dir(r"C:\Program Files (x86)\"));
        assert!(!is_specific_dir(r"D:\SteamLibrary\steamapps\common"));
        assert!(is_specific_dir(r"C:\Program Files\Epic Games\Fortnite"));
    }

    #[test]
    fn snapshot_works() {
        let procs = SystemProcesses::new().snapshot();
        assert!(!procs.is_empty());
    }
}
