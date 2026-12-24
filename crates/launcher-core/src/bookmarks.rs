//! Bookmarks: links and programs a game can open before it starts.
//!
//! Order matters. Anti-cheat software may take a program that starts together
//! with the game for a cheat tool, so [`run_launch`] opens every bookmark
//! first, waits, and only then starts the game. Nothing is opened afterwards.

use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Message, Result};
use crate::msg;

/// Pause between the last opened bookmark and the game.
pub const LAUNCH_DELAY: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BookmarkKind {
    Link,
    Program,
}

impl BookmarkKind {
    pub fn as_str(self) -> &'static str {
        match self {
            BookmarkKind::Link => "link",
            BookmarkKind::Program => "program",
        }
    }

    pub fn parse(s: &str) -> BookmarkKind {
        if s == "program" {
            BookmarkKind::Program
        } else {
            BookmarkKind::Link
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bookmark {
    pub id: i64,
    pub name: String,
    pub kind: BookmarkKind,
    /// Web address or path of the program.
    pub target: String,
    /// Arguments of a program.
    pub args: Option<String>,
    /// Opened when the game starts with bookmarks.
    pub enabled: bool,
}

/// What the user enters for a bookmark.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BookmarkInput {
    pub name: String,
    pub kind: BookmarkKind,
    pub target: String,
    pub args: Option<String>,
    pub enabled: bool,
}

impl BookmarkInput {
    /// Cleans up the input: completes web addresses, drops the quotes Windows
    /// puts around copied paths and fills in a missing name.
    pub fn normalized(self) -> Result<BookmarkInput> {
        let target = self.target.trim().trim_matches('"').trim().to_string();
        if target.is_empty() {
            return Err(Error::Reason(match self.kind {
                BookmarkKind::Link => msg!("Der Link darf nicht leer sein"),
                BookmarkKind::Program => msg!("Bitte ein Programm auswählen"),
            }));
        }
        let (target, args, fallback) = match self.kind {
            BookmarkKind::Link => {
                let url = if target.contains("://") {
                    target
                } else {
                    format!("https://{target}")
                };
                let host = web_host(&url).ok_or_else(|| {
                    Error::Reason(msg!("Der Link muss mit http:// oder https:// beginnen"))
                })?;
                let host = host.strip_prefix("www.").unwrap_or(host).to_string();
                (url, None, host)
            }
            BookmarkKind::Program => {
                let args = self
                    .args
                    .map(|a| a.trim().to_string())
                    .filter(|a| !a.is_empty());
                let file = target.rsplit(['\\', '/']).next().unwrap_or(&target);
                let stem = file.rsplit_once('.').map_or(file, |(s, _)| s).to_string();
                (target, args, stem)
            }
        };
        let name = self.name.trim();
        Ok(BookmarkInput {
            name: if name.is_empty() {
                fallback
            } else {
                name.to_string()
            },
            kind: self.kind,
            target,
            args,
            enabled: self.enabled,
        })
    }
}

/// Host of a http(s) address, `None` for anything else.
fn web_host(url: &str) -> Option<&str> {
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let host = rest.split(['/', '?', '#']).next()?;
    (!host.is_empty() && !url.contains(char::is_whitespace)).then_some(host)
}

// ---- launch order -----------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Preparing,
    Cancelled,
    /// Past the point of no return: the game is being started.
    Starting,
}

/// Lets the user call off a launch until the game itself is started.
#[derive(Debug)]
pub struct LaunchTicket {
    phase: Mutex<Phase>,
    changed: Condvar,
}

impl LaunchTicket {
    fn new() -> Self {
        Self {
            phase: Mutex::new(Phase::Preparing),
            changed: Condvar::new(),
        }
    }

    /// False when it is too late.
    pub fn cancel(&self) -> bool {
        let mut phase = self.phase.lock().unwrap();
        if *phase == Phase::Starting {
            return false;
        }
        *phase = Phase::Cancelled;
        self.changed.notify_all();
        true
    }

    fn is_cancelled(&self) -> bool {
        *self.phase.lock().unwrap() == Phase::Cancelled
    }

    /// Waits, then claims the start. False when cancelled meanwhile.
    fn wait_and_start(&self, delay: Duration) -> bool {
        let until = Instant::now() + delay;
        let mut phase = self.phase.lock().unwrap();
        while *phase == Phase::Preparing {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                *phase = Phase::Starting;
                return true;
            }
            phase = self.changed.wait_timeout(phase, left).unwrap().0;
        }
        false
    }
}

/// Allows one launch at a time, so no bookmark opens while another game is
/// about to start.
#[derive(Debug, Default)]
pub struct LaunchGate {
    current: Mutex<Option<Arc<LaunchTicket>>>,
}

impl LaunchGate {
    /// `None` while another launch is under way.
    pub fn enter(&self) -> Option<LaunchPass<'_>> {
        let mut current = self.current.lock().unwrap();
        if current.is_some() {
            return None;
        }
        let ticket = Arc::new(LaunchTicket::new());
        *current = Some(ticket.clone());
        Some(LaunchPass { gate: self, ticket })
    }

    pub fn cancel(&self) -> bool {
        self.current
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|t| t.cancel())
    }
}

/// Held during a launch; dropping it lets the next one in.
pub struct LaunchPass<'a> {
    gate: &'a LaunchGate,
    pub ticket: Arc<LaunchTicket>,
}

impl Drop for LaunchPass<'_> {
    fn drop(&mut self) {
        *self.gate.current.lock().unwrap() = None;
    }
}

/// What happens during a launch, so the order can be tested without Windows.
pub trait LaunchSteps {
    fn open(&mut self, bookmark: &Bookmark) -> std::result::Result<(), Message>;
    fn failed(&mut self, bookmark: &Bookmark, error: Message);
    fn waiting(&mut self, delay: Duration);
    fn start(&mut self) -> std::result::Result<(), Message>;
}

/// Opens the bookmarks, waits, starts the game. Without an opened bookmark
/// there is no wait. `Ok(false)` means the launch was cancelled.
pub fn run_launch(
    bookmarks: &[Bookmark],
    delay: Duration,
    ticket: &LaunchTicket,
    steps: &mut impl LaunchSteps,
) -> std::result::Result<bool, Message> {
    let mut opened = false;
    for b in bookmarks.iter().filter(|b| b.enabled) {
        if ticket.is_cancelled() {
            return Ok(false);
        }
        match steps.open(b) {
            Ok(()) => opened = true,
            Err(e) => steps.failed(b, e),
        }
    }
    let delay = if opened { delay } else { Duration::ZERO };
    if opened && !ticket.is_cancelled() {
        steps.waiting(delay);
    }
    if !ticket.wait_and_start(delay) {
        return Ok(false);
    }
    steps.start()?;
    Ok(true)
}

// ---- opening ----------------------------------------------------------------

/// Opens a bookmark the way the Windows Explorer would: links in the default
/// browser, programs in their own folder. Windows asks for admin rights when
/// a program needs them; this returns once that question is answered.
pub fn open(b: &Bookmark) -> Result<()> {
    if b.kind == BookmarkKind::Program && !Path::new(&b.target).exists() {
        return Err(Error::Reason(msg!(
            "Programm nicht gefunden: {path}",
            path = b.target
        )));
    }
    let dir = match b.kind {
        BookmarkKind::Program => Path::new(&b.target).parent(),
        BookmarkKind::Link => None,
    };
    imp::shell_open(&b.target, b.args.as_deref(), dir)
}

/// Starts a program the way the Windows Explorer would, so Windows can ask for
/// admin rights.
pub fn open_program(path: &Path, args: Option<&str>) -> Result<()> {
    imp::shell_open(&path.to_string_lossy(), args, path.parent())
}

#[cfg(windows)]
mod imp {
    use std::path::Path;

    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::UI::Shell::{
        SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR, w};

    use crate::error::{Error, Result};
    use crate::msg;

    pub fn shell_open(target: &str, args: Option<&str>, dir: Option<&Path>) -> Result<()> {
        // A thread of its own, because the shell wants COM in apartment mode.
        std::thread::scope(|s| {
            s.spawn(|| execute(target, args, dir))
                .join()
                .unwrap_or_else(|_| Err(Error::Reason(msg!("Öffnen fehlgeschlagen"))))
        })
    }

    fn execute(target: &str, args: Option<&str>, dir: Option<&Path>) -> Result<()> {
        let file = HSTRING::from(target);
        let args = args.map(HSTRING::from);
        let dir = dir.map(HSTRING::from);
        let ptr = |s: &Option<HSTRING>| s.as_ref().map_or(PCWSTR::null(), |s| PCWSTR(s.as_ptr()));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            // Errors come back to us instead of a Windows message box.
            fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpVerb: w!("open"),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: ptr(&args),
            lpDirectory: ptr(&dir),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // SAFETY: fresh thread, COM is paired with its uninitialise, and the
        // strings behind `info` outlive the call.
        unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let result = ShellExecuteExW(&mut info);
            if com {
                CoUninitialize();
            }
            result.map_err(|e| {
                Error::Reason(msg!("Öffnen fehlgeschlagen: {error}", error = e.message()))
            })
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::Path;

    use crate::error::{Error, Result};
    use crate::msg;

    pub fn shell_open(_: &str, _: Option<&str>, _: Option<&Path>) -> Result<()> {
        Err(Error::Reason(msg!("Wird nur unter Windows unterstützt")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(kind: BookmarkKind, name: &str, target: &str) -> BookmarkInput {
        BookmarkInput {
            name: name.into(),
            kind,
            target: target.into(),
            args: Some("  ".into()),
            enabled: true,
        }
    }

    fn bookmark(name: &str) -> Bookmark {
        Bookmark {
            id: 1,
            name: name.into(),
            kind: BookmarkKind::Link,
            target: "https://example.com".into(),
            args: None,
            enabled: true,
        }
    }

    #[derive(Default)]
    struct Log {
        steps: Vec<String>,
        opened_at: Option<Instant>,
        started_at: Option<Instant>,
        broken: Vec<&'static str>,
        cancel_when_waiting: Option<Arc<LaunchTicket>>,
    }

    impl LaunchSteps for Log {
        fn open(&mut self, b: &Bookmark) -> std::result::Result<(), Message> {
            if self.broken.contains(&b.name.as_str()) {
                return Err(msg!("Öffnen fehlgeschlagen"));
            }
            self.steps.push(format!("open {}", b.name));
            self.opened_at = Some(Instant::now());
            Ok(())
        }
        fn failed(&mut self, b: &Bookmark, _: Message) {
            self.steps.push(format!("failed {}", b.name));
        }
        fn waiting(&mut self, _: Duration) {
            self.steps.push("wait".into());
            if let Some(t) = &self.cancel_when_waiting {
                assert!(t.cancel());
            }
        }
        fn start(&mut self) -> std::result::Result<(), Message> {
            self.steps.push("start".into());
            self.started_at = Some(Instant::now());
            Ok(())
        }
    }

    #[test]
    fn delay_is_long_enough() {
        assert!(LAUNCH_DELAY >= Duration::from_secs(3));
    }

    #[test]
    fn bookmarks_first_then_wait_then_game() {
        let delay = Duration::from_millis(60);
        let mut off = bookmark("off");
        off.enabled = false;
        let mut log = Log {
            broken: vec!["bad"],
            ..Default::default()
        };
        let list = [bookmark("a"), bookmark("bad"), off, bookmark("b")];
        assert_eq!(
            run_launch(&list, delay, &LaunchTicket::new(), &mut log),
            Ok(true)
        );
        assert_eq!(
            log.steps,
            ["open a", "failed bad", "open b", "wait", "start"]
        );
        assert!(log.started_at.unwrap() - log.opened_at.unwrap() >= delay);
    }

    #[test]
    fn no_wait_without_an_opened_bookmark() {
        let long = Duration::from_secs(600);
        let mut log = Log {
            broken: vec!["bad"],
            ..Default::default()
        };
        run_launch(&[], long, &LaunchTicket::new(), &mut log).unwrap();
        run_launch(&[bookmark("bad")], long, &LaunchTicket::new(), &mut log).unwrap();
        assert_eq!(log.steps, ["start", "failed bad", "start"]);
    }

    #[test]
    fn cancelling_stops_the_game() {
        let gate = LaunchGate::default();
        let pass = gate.enter().unwrap();
        let mut log = Log {
            cancel_when_waiting: Some(pass.ticket.clone()),
            ..Default::default()
        };
        let long = Duration::from_secs(600);
        assert_eq!(
            run_launch(&[bookmark("a")], long, &pass.ticket, &mut log),
            Ok(false)
        );
        assert_eq!(log.steps, ["open a", "wait"]);
    }

    #[test]
    fn one_launch_at_a_time() {
        let gate = LaunchGate::default();
        assert!(!gate.cancel());
        let pass = gate.enter().unwrap();
        assert!(gate.enter().is_none());
        run_launch(&[], Duration::ZERO, &pass.ticket, &mut Log::default()).unwrap();
        // Too late once the game is starting.
        assert!(!gate.cancel());
        drop(pass);
        assert!(gate.enter().is_some());
    }

    #[test]
    fn cleans_up_input() {
        let link = input(BookmarkKind::Link, " ", " www.wiki.de/guide ")
            .normalized()
            .unwrap();
        assert_eq!(link.target, "https://www.wiki.de/guide");
        assert_eq!(link.name, "wiki.de");
        assert_eq!(link.args, None);
        for bad in ["", "file:///C:/x", "https://", "zwei worte"] {
            assert!(
                input(BookmarkKind::Link, "x", bad).normalized().is_err(),
                "{bad}"
            );
        }
        let prog = input(BookmarkKind::Program, "", "\"C:\\Tools\\Map Tool.exe\"")
            .normalized()
            .unwrap();
        assert_eq!(prog.target, r"C:\Tools\Map Tool.exe");
        assert_eq!(prog.name, "Map Tool");
        assert_eq!(prog.args, None);
        assert!(input(BookmarkKind::Program, "x", " ").normalized().is_err());
    }
}
