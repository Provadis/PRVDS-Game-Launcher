//! The app's log file, written so that it is easy on the SSD.
//!
//! - Lines are collected in memory and appended at most every
//!   [`FLUSH_INTERVAL`]; only errors and the end of the app go out at once.
//!   Nothing new means no access to the disk at all.
//! - What is in the file is never written again. A full file is renamed, and
//!   there are at most [`FILES`] of [`MAX_FILE`] bytes.
//! - The same message counts once a minute, with the number of repeats, and
//!   there are at most [`LINES_PER_MINUTE`] lines a minute, so an error in a
//!   loop can't flood the file.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use log::{Level, LevelFilter, Log, Metadata, Record};

use crate::util::now;

pub const MAX_FILE: u64 = 1_000_000;
pub const FILES: usize = 3;
/// Seconds.
pub const FLUSH_INTERVAL: i64 = 30;
pub const LINES_PER_MINUTE: usize = 60;
const MAX_MESSAGE: usize = 1000;

/// Our own code. Everything else only gets to log warnings.
const OWN: [&str; 3] = ["launcher_core", "prvds_game_launcher", "ui"];

pub struct LogFile {
    writer: Mutex<Writer>,
    verbose: AtomicBool,
}

impl LogFile {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            writer: Mutex::new(Writer::new(dir.into())),
            verbose: AtomicBool::new(false),
        }
    }

    fn writer(&self) -> std::sync::MutexGuard<'_, Writer> {
        self.writer.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Call this now and then; writes what has been waiting long enough.
    pub fn tick(&self) {
        self.writer().tick(now());
    }

    /// Writes everything now, before the app ends.
    pub fn finish(&self) {
        self.writer().finish(now());
    }

    /// More detail, until the app is restarted. The limits stay the same.
    pub fn set_verbose(&self, on: bool) {
        self.verbose.store(on, Ordering::Relaxed);
    }

    pub fn is_verbose(&self) -> bool {
        self.verbose.load(Ordering::Relaxed)
    }

    /// Values that must never show up in the log, like API keys.
    pub fn set_secrets(&self, secrets: Vec<String>) {
        self.writer().secrets = secrets.into_iter().filter(|s| s.len() >= 4).collect();
    }

    fn limit(&self, target: &str) -> LevelFilter {
        match (OWN.iter().any(|o| target.starts_with(o)), self.is_verbose()) {
            (true, false) => LevelFilter::Info,
            (true, true) => LevelFilter::Debug,
            (false, false) => LevelFilter::Warn,
            (false, true) => LevelFilter::Info,
        }
    }
}

impl Log for LogFile {
    fn enabled(&self, m: &Metadata) -> bool {
        m.level() <= self.limit(m.target())
    }

    fn log(&self, r: &Record) {
        if self.enabled(r.metadata()) {
            // Formatted first: that may run code that logs as well.
            let message = r.args().to_string();
            self.writer().line(now(), r.level(), &message);
        }
    }

    fn flush(&self) {
        self.writer().flush(now());
    }
}

struct Writer {
    dir: PathBuf,
    file: Option<File>,
    size: u64,
    /// Lines not written yet.
    waiting: String,
    flushed_at: i64,
    /// Start of the minute the limits count for.
    minute: i64,
    lines: usize,
    dropped: usize,
    /// How often each message came this minute.
    seen: HashMap<(Level, String), usize>,
    secrets: Vec<String>,
    /// Bytes handed to the file system so far.
    written: u64,
}

impl Writer {
    fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            file: None,
            size: 0,
            waiting: String::new(),
            flushed_at: 0,
            minute: 0,
            lines: 0,
            dropped: 0,
            seen: HashMap::new(),
            secrets: Vec::new(),
            written: 0,
        }
    }

    fn line(&mut self, now: i64, level: Level, message: &str) {
        self.next_minute(now);
        let message = clean(message, &self.secrets);
        let known = self.seen.len();
        let count = self.seen.entry((level, message.clone())).or_insert(0);
        *count += 1;
        if *count > 1 {
            return;
        }
        if self.lines >= LINES_PER_MINUTE {
            // Remembering ever new messages must not fill the memory either.
            if known >= 4 * LINES_PER_MINUTE {
                self.seen.remove(&(level, message));
            }
            self.dropped += 1;
            return;
        }
        self.lines += 1;
        self.add(now, level, &message);
        if level == Level::Error || now - self.flushed_at >= FLUSH_INTERVAL {
            self.flush(now);
        }
    }

    fn add(&mut self, now: i64, level: Level, message: &str) {
        self.waiting
            .push_str(&format!("{} {level:<5} {message}\n", timestamp(now)));
    }

    fn tick(&mut self, now: i64) {
        self.next_minute(now);
        if now - self.flushed_at >= FLUSH_INTERVAL {
            self.flush(now);
        }
    }

    fn finish(&mut self, now: i64) {
        self.close_minute(now);
        self.flush(now);
    }

    fn next_minute(&mut self, now: i64) {
        // Also when the clock was set back.
        if (now - self.minute).abs() >= 60 {
            self.close_minute(now);
            self.minute = now;
        }
    }

    /// Notes what was held back in the last minute, in a few lines.
    fn close_minute(&mut self, now: i64) {
        let mut repeated: Vec<_> = self.seen.drain().filter(|(_, n)| *n > 1).collect();
        repeated.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let more = repeated.len().saturating_sub(10);
        for ((level, message), n) in repeated.into_iter().take(10) {
            self.add(
                now,
                level,
                &format!("… {}-mal wiederholt: {message}", n - 1),
            );
        }
        if more > 0 {
            self.add(
                now,
                Level::Warn,
                &format!("… {more} weitere Wiederholungen"),
            );
        }
        if self.dropped > 0 {
            let n = std::mem::take(&mut self.dropped);
            self.add(now, Level::Warn, &format!("… {n} Meldungen ausgelassen"));
        }
        self.lines = 0;
    }

    /// Appends the waiting lines. A log that can't be written is no reason to
    /// bother anyone, so the lines are dropped then.
    fn flush(&mut self, now: i64) {
        self.flushed_at = now;
        if self.waiting.is_empty() {
            return;
        }
        let lines = std::mem::take(&mut self.waiting);
        let len = lines.len() as u64;
        if self.file.is_none() {
            self.open();
        }
        if self.size > 0 && self.size + len > MAX_FILE {
            self.rotate();
        }
        if let Some(f) = &mut self.file {
            if f.write_all(lines.as_bytes()).is_ok() {
                self.size += len;
                self.written += len;
            } else {
                self.file = None;
            }
        }
    }

    fn open(&mut self) {
        let _ = fs::create_dir_all(&self.dir);
        self.file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path(&self.dir, 0))
            .ok();
        self.size = self
            .file
            .as_ref()
            .and_then(|f| f.metadata().ok())
            .map_or(0, |m| m.len());
    }

    /// Renames the full files: the newest becomes number 1, the oldest goes.
    fn rotate(&mut self) {
        // Windows does not rename open files.
        self.file = None;
        let _ = fs::remove_file(path(&self.dir, FILES - 1));
        for n in (0..FILES - 1).rev() {
            let _ = fs::rename(path(&self.dir, n), path(&self.dir, n + 1));
        }
        self.open();
        if self.size + self.waiting.len() as u64 > MAX_FILE {
            // Renaming failed (open in another program): rather no log than
            // one that grows without end.
            self.file = None;
        }
    }
}

fn path(dir: &Path, n: usize) -> PathBuf {
    match n {
        0 => dir.join("launcher.log"),
        n => dir.join(format!("launcher.{n}.log")),
    }
}

/// One line without anything private: no keys, no parameters of web
/// addresses, no Windows user name in paths.
fn clean(message: &str, secrets: &[String]) -> String {
    let mut s = message.trim().replace("\r\n", " | ").replace('\n', " | ");
    for secret in secrets {
        s = s.replace(secret.as_str(), "***");
    }
    s = hide_after(&s, &["bearer "], |c| c.is_whitespace() || c == '"');
    s = hide_parameters(&s);
    s = hide_after(&s, &["\\users\\", "/users/", "/home/"], |c| {
        matches!(c, '\\' | '/' | '"' | '\'' | ':' | '|' | ')')
    });
    if s.len() > MAX_MESSAGE {
        let end = (0..=MAX_MESSAGE).rev().find(|&i| s.is_char_boundary(i));
        s.truncate(end.unwrap_or(0));
        s.push('…');
    }
    s
}

/// Replaces what follows each marker (up to a character `ends` accepts).
fn hide_after(s: &str, markers: &[&str], ends: impl Fn(char) -> bool) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    loop {
        // ASCII only, so positions in the lower case copy fit the original.
        let lower = rest.to_ascii_lowercase();
        let Some(at) = markers
            .iter()
            .filter_map(|m| Some(lower.find(m)? + m.len()))
            .min()
        else {
            break;
        };
        // Paths may be printed with doubled backslashes.
        let doubled = rest[at..].bytes().take_while(|b| *b == b'\\').count();
        out.push_str(&rest[..at + doubled]);
        rest = &rest[at + doubled..];
        let end = rest.find(&ends).unwrap_or(rest.len());
        if end > 0 {
            out.push_str("***");
        }
        rest = &rest[end..];
    }
    out + rest
}

/// `https://user:pw@host/path?key=1` becomes `https://host/path?***`.
fn hide_parameters(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find("://") {
        let (before, tail) = rest.split_at(at + 3);
        out.push_str(before);
        let end = tail
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')' | '>'))
            .unwrap_or(tail.len());
        let (url, after) = tail.split_at(end);
        let (main, parameters) = match url.find(['?', '#']) {
            Some(i) => (&url[..i], true),
            None => (url, false),
        };
        let host_end = main.find('/').unwrap_or(main.len());
        let start = main[..host_end].rfind('@').map_or(0, |i| i + 1);
        out.push_str(&main[start..]);
        if parameters {
            out.push_str("?***");
        }
        rest = after;
    }
    out + rest
}

/// `2026-12-23 18:30:05Z`
fn timestamp(at: i64) -> String {
    let (days, secs) = (at.div_euclid(86_400), at.rem_euclid(86_400));
    // Days since 1970 to a date, after Howard Hinnant's `civil_from_days`.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, Writer) {
        let tmp = tempfile::tempdir().unwrap();
        let w = Writer::new(tmp.path().join("logs"));
        (tmp, w)
    }

    fn sizes(w: &Writer) -> Vec<u64> {
        (0..FILES + 2)
            .filter_map(|n| Some(fs::metadata(path(&w.dir, n)).ok()?.len()))
            .collect()
    }

    #[test]
    fn writes_each_line_only_once() {
        let (_tmp, mut w) = setup();
        let mut expected = 0;
        let mut on_disk = 0;
        // Far more than fits into one file.
        for i in 0..20_000 {
            let now = 1_000_000 + i * 10;
            let message = format!("Ereignis {i} {}", "x".repeat(80));
            expected += format!("{} INFO  {message}\n", timestamp(now)).len() as u64;
            w.line(now, Level::Info, &message);
            let total: u64 = sizes(&w).iter().sum();
            assert!(total <= FILES as u64 * MAX_FILE);
            on_disk = on_disk.max(total);
        }
        w.finish(1_000_000 + 200_000);
        // What was written is the sum of the lines, however large the files got.
        assert_eq!(w.written, expected);
        assert!(expected > 2 * MAX_FILE && on_disk > MAX_FILE);
        assert!(sizes(&w).iter().all(|s| *s <= MAX_FILE));
    }

    #[test]
    fn old_files_are_renamed_and_dropped() {
        let (_tmp, mut w) = setup();
        w.line(0, Level::Error, "erste Zeile");
        for i in 0..60_000 {
            w.line(
                100 + i * 10,
                Level::Info,
                &format!("{i} {}", "y".repeat(90)),
            );
        }
        assert_eq!(sizes(&w).len(), FILES);
        let oldest = fs::read_to_string(path(&w.dir, FILES - 1)).unwrap();
        assert!(!oldest.contains("erste Zeile"));
        let newest = fs::read_to_string(path(&w.dir, 0)).unwrap();
        assert!(newest.lines().count() > 0);
        assert!(w.written > FILES as u64 * MAX_FILE);
    }

    #[test]
    fn bundles_lines_but_not_errors() {
        let (_tmp, mut w) = setup();
        w.line(1000, Level::Info, "a");
        let first = w.written;
        assert!(first > 0);
        w.line(1005, Level::Info, "b");
        w.tick(1010);
        assert_eq!(w.written, first);
        w.line(1012, Level::Error, "c");
        let text = fs::read_to_string(path(&w.dir, 0)).unwrap();
        assert_eq!(text.lines().count(), 3);
        w.line(1013, Level::Info, "d");
        w.tick(1042);
        assert!(
            fs::read_to_string(path(&w.dir, 0))
                .unwrap()
                .ends_with("d\n")
        );
    }

    #[test]
    fn idle_means_no_access() {
        let (_tmp, mut w) = setup();
        for now in (0..3600).step_by(5) {
            w.tick(now);
        }
        w.finish(3600);
        assert!(!w.dir.exists());

        w.line(4000, Level::Info, "Start");
        let before = w.written;
        let changed = fs::metadata(path(&w.dir, 0)).unwrap().modified().unwrap();
        for now in (4000..8000).step_by(5) {
            w.tick(now);
        }
        assert_eq!(w.written, before);
        let after = fs::metadata(path(&w.dir, 0)).unwrap().modified().unwrap();
        assert_eq!(changed, after);
    }

    #[test]
    fn an_error_loop_stays_small() {
        let (_tmp, mut w) = setup();
        // The same error a hundred times a second for ten minutes.
        for i in 0..60_000 {
            w.line(6000 + i / 100, Level::Error, "Cover fehlt");
        }
        w.finish(6600);
        let text = fs::read_to_string(path(&w.dir, 0)).unwrap();
        assert_eq!(text.lines().count(), 20, "{text}");
        assert!(text.contains("… 5999-mal wiederholt: Cover fehlt"));

        // Ever new errors: limited per minute, and in memory.
        let (_tmp, mut w) = setup();
        for i in 0..60_000 {
            w.line(6000 + i / 100, Level::Error, &format!("Fehler {i}"));
            assert!(w.seen.len() <= 4 * LINES_PER_MINUTE + 1);
        }
        w.finish(6600);
        let text = fs::read_to_string(path(&w.dir, 0)).unwrap();
        assert!(
            text.lines().count() <= 10 * (LINES_PER_MINUTE + 1),
            "{}",
            text.lines().count()
        );
        assert!(text.contains("… 5940 Meldungen ausgelassen"));
    }

    #[test]
    fn leaves_out_private_things() {
        let secrets = ["geheim123".to_string()];
        let c = |s: &str| clean(s, &secrets);
        assert_eq!(
            c(r#"Fehler bei C:\Users\Ali K\AppData\x.db: "C:\\Users\\Ali K\\y""#),
            r#"Fehler bei C:\Users\***\AppData\x.db: "C:\\Users\\***\\y""#
        );
        assert_eq!(
            c("error (https://a:b@api.example.com/v2/x?key=abc&n=1) /home/ali/z"),
            "error (https://api.example.com/v2/x?***) /home/***/z"
        );
        assert_eq!(
            c("Authorization: Bearer abc.def x"),
            "Authorization: Bearer *** x"
        );
        assert_eq!(
            c("Key geheim123 falsch\nZeile 2"),
            "Key *** falsch | Zeile 2"
        );
        assert!(c(&"ä".repeat(3000)).len() < MAX_MESSAGE + 10);
        assert_eq!(c("nichts Besonderes"), "nichts Besonderes");
    }

    #[test]
    fn other_libraries_only_warn() {
        let tmp = tempfile::tempdir().unwrap();
        let log = LogFile::new(tmp.path());
        let on = |target: &str, level| {
            log.enabled(&Metadata::builder().target(target).level(level).build())
        };
        assert!(on("launcher_core::library", Level::Info));
        assert!(!on("launcher_core::library", Level::Debug));
        assert!(on("reqwest", Level::Warn) && !on("reqwest", Level::Info));
        log.set_verbose(true);
        assert!(on("ui", Level::Debug) && on("reqwest", Level::Info));
        assert!(!on("reqwest", Level::Debug));
    }

    #[test]
    fn formats_time() {
        assert_eq!(timestamp(0), "1970-01-01 00:00:00Z");
        assert_eq!(timestamp(951_827_696), "2000-02-29 12:34:56Z");
        assert_eq!(timestamp(1_797_985_676), "2026-12-23 00:27:56Z");
    }
}
