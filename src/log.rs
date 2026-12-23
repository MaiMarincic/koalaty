//! The log file: `$XDG_STATE_HOME/koalaty/koalaty.log`, else
//! `~/.local/state/koalaty/koalaty.log`. It holds what a bug report needs:
//! what koalaty did with the core, the layout documents, the machines and
//! the config, and why something failed. It never holds what a terminal
//! shows or what was typed.
//!
//! Warnings and errors are written by default. `--debug` or
//! `KOALATY_LOG=debug` writes everything, `KOALATY_LOG=off` nothing. A file
//! that grew past `MAX_BYTES` becomes `koalaty.log.1` and a new one starts.

use std::fmt::Arguments;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// The size a log file may reach before it is set aside.
pub const MAX_BYTES: u64 = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Off,
    Error,
    Warn,
    Info,
    Debug,
}

impl Level {
    pub fn word(self) -> &'static str {
        match self {
            Level::Off => "off",
            Level::Error => "error",
            Level::Warn => "warn",
            Level::Info => "info",
            Level::Debug => "debug",
        }
    }

    /// The level a word of `KOALATY_LOG` names.
    pub fn named(word: &str) -> Option<Level> {
        let all = [Level::Off, Level::Error, Level::Warn, Level::Info, Level::Debug];
        let word = word.trim().to_ascii_lowercase();
        all.into_iter().find(|level| level.word() == word).or(match word.as_str() {
            "warning" => Some(Level::Warn),
            "none" | "0" => Some(Level::Off),
            "1" | "trace" => Some(Level::Debug),
            _ => None,
        })
    }

    fn from(number: u8) -> Level {
        [Level::Off, Level::Error, Level::Warn, Level::Info][..].get(number as usize).copied().unwrap_or(Level::Debug)
    }
}

/// Tests write no log unless they make a `Sink` of their own.
static LEVEL: AtomicU8 = AtomicU8::new(if cfg!(test) { Level::Off as u8 } else { Level::Warn as u8 });
/// The first line a process writes says which koalaty it is.
static HEADED: AtomicBool = AtomicBool::new(false);
/// What this process is, for that line: `tui`, `tab`, `doctor`, ...
static WHAT: Mutex<String> = Mutex::new(String::new());

/// Koalaty's state folder: `$XDG_STATE_HOME/koalaty`, else `~/.local/state/koalaty`.
pub fn state_dir() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = base.unwrap_or_else(|| std::env::home_dir().unwrap_or_else(|| "/".into()).join(".local/state"));
    base.join("koalaty")
}

/// Where the log is.
pub fn path() -> PathBuf {
    state_dir().join("koalaty.log")
}

pub fn level() -> Level {
    Level::from(LEVEL.load(Ordering::Relaxed))
}

pub fn enabled(level: Level) -> bool {
    level != Level::Off && level <= self::level()
}

/// Sets the level from `--debug` and `KOALATY_LOG`. `what` names the command
/// that runs. Returns what is wrong with `KOALATY_LOG`, if anything.
pub fn init(debug: bool, what: &str) -> Option<String> {
    if let Ok(mut known) = WHAT.lock() {
        *known = what.to_string();
    }
    let asked = std::env::var("KOALATY_LOG").ok().filter(|word| !word.trim().is_empty());
    let named = asked.as_deref().map(Level::named);
    let level = match (debug, named) {
        (true, _) => Level::Debug,
        (false, Some(Some(level))) => level,
        (false, _) => Level::Warn,
    };
    LEVEL.store(level as u8, Ordering::Relaxed);
    let problem = match (asked, named) {
        (Some(word), Some(None)) => Some(format!("KOALATY_LOG is {word:?}: use off, error, warn, info or debug")),
        _ => None,
    };
    if let Some(problem) = &problem {
        write(Level::Warn, format_args!("{problem}"));
    }
    problem
}

/// Writes one entry when `level` is on. A log that cannot be written is given up on silently:
/// there is nowhere else to say so while the screen is koalaty's.
pub fn write(level: Level, message: Arguments) {
    #[cfg(test)]
    if CAPTURED.with_borrow(Option::is_some) {
        CAPTURED.with_borrow_mut(|lines| lines.get_or_insert_default().push(format!("{} {message}", level.word())));
        return;
    }
    if !enabled(level) {
        return;
    }
    let sink = Sink { path: path(), max: MAX_BYTES };
    if !HEADED.swap(true, Ordering::Relaxed) {
        let what = WHAT.lock().map(|what| what.clone()).unwrap_or_default();
        let head = format!(
            "koalaty {} ({}) pid {} on {} {}, log level {}",
            env!("CARGO_PKG_VERSION"),
            if what.is_empty() { "tui" } else { what.as_str() },
            std::process::id(),
            std::env::consts::OS,
            std::env::consts::ARCH,
            self::level().word()
        );
        sink.append(Level::Info, &head);
    }
    sink.append(level, &message.to_string());
}

#[cfg(test)]
thread_local! {
    /// What one test's thread logged, at every level, instead of a file.
    static CAPTURED: std::cell::RefCell<Option<Vec<String>>> = const { std::cell::RefCell::new(None) };
}

/// Runs `body` and gives what it logged on this thread, each line as `level text`.
#[cfg(test)]
pub async fn captured<T>(body: impl Future<Output = T>) -> (T, Vec<String>) {
    CAPTURED.set(Some(Vec::new()));
    let out = body.await;
    (out, CAPTURED.take().unwrap_or_default())
}

/// Writes a crash to the log, whatever the level is, and to a file of its own next to it, `crash-<time>.log`,
/// which later logging does not push out. Gives the file to name to the user, when one could be written.
pub fn crash(text: &str) -> Option<PathBuf> {
    crash_next_to(path(), text)
}

fn crash_next_to(log: PathBuf, text: &str) -> Option<PathBuf> {
    let sink = Sink { path: log, max: MAX_BYTES };
    let logged = sink.append(Level::Error, text);
    let own = sink.path.with_file_name(format!("crash-{}.log", stamp(now()).replace(':', "-")));
    let alone = Sink { path: own.clone(), max: u64::MAX }.append(Level::Error, text);
    if alone {
        prune_crashes(&own);
    }
    match (alone, logged) {
        (true, _) => Some(own),
        (false, true) => Some(sink.path),
        (false, false) => None,
    }
}

/// How many crash files are kept.
const CRASHES_KEPT: usize = 5;

/// Deletes the oldest crash files next to `newest`, so that they do not pile up.
fn prune_crashes(newest: &Path) {
    let Some(folder) = newest.parent() else { return };
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    let is_crash = |name: &str| name.starts_with("crash-") && name.ends_with(".log");
    let mut crashes: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    crashes.retain(|path| path.file_name().and_then(|name| name.to_str()).is_some_and(is_crash));
    // The time is in the name, so the names sort by age.
    crashes.sort();
    for old in crashes.iter().rev().skip(CRASHES_KEPT) {
        let _ = std::fs::remove_file(old);
    }
}

/// A log file and the size it may reach.
pub struct Sink {
    pub path: PathBuf,
    pub max: u64,
}

impl Sink {
    /// Adds one entry: the time, the level and the text. The file is opened for each entry, so several
    /// koalaty processes can write to it and a file that was moved away is started again.
    pub fn append(&self, level: Level, text: &str) -> bool {
        let entry = format!("{} {:<5} {}\n", stamp(now()), level.word().to_ascii_uppercase(), clean(text));
        self.write(entry.as_bytes()).is_ok()
    }

    fn write(&self, entry: &[u8]) -> std::io::Result<()> {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        if let Some(folder) = self.path.parent() {
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
        }
        if self.full(entry) {
            self.rotate(entry);
        }
        // Paths and machine names are in it: only the owner reads it.
        let mut file = std::fs::OpenOptions::new().append(true).create(true).mode(0o600).open(&self.path)?;
        file.write_all(entry)
    }
}

impl Sink {
    fn full(&self, entry: &[u8]) -> bool {
        std::fs::metadata(&self.path).is_ok_and(|meta| meta.len().saturating_add(entry.len() as u64) > self.max)
    }

    /// Sets a full log aside. Several koalaty processes write one log, so one of them at a time does this, and
    /// it looks again once it is the one: else the second would move the new file over the full one. A process
    /// that is not the one writes to the file as it is.
    fn rotate(&self, entry: &[u8]) {
        let lock = lock(&self.path);
        // A lock that a killed process left behind.
        let age = std::fs::metadata(&lock).and_then(|meta| meta.modified()).ok().and_then(|at| at.elapsed().ok());
        if age.is_some_and(|age| age > STALE_LOCK) {
            let _ = std::fs::remove_file(&lock);
        }
        if std::fs::OpenOptions::new().write(true).create_new(true).open(&lock).is_err() {
            return;
        }
        if self.full(entry) {
            let _ = std::fs::rename(&self.path, old(&self.path));
        }
        let _ = std::fs::remove_file(&lock);
    }
}

/// After this long a lock on the rotation is taken to be left behind.
const STALE_LOCK: std::time::Duration = std::time::Duration::from_secs(10);

/// The file that says a process is setting the log aside: `koalaty.log.lock`.
pub fn lock(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".lock");
    PathBuf::from(name)
}

/// Where a full log goes: `koalaty.log.1`.
pub fn old(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".1");
    PathBuf::from(name)
}

/// Text that is safe to show in a terminal and cannot pass for another entry: no control characters but the
/// line break and the tab, and every line after the first is indented, so no line of it starts as an entry does.
fn clean(text: &str) -> String {
    let safe: String = text.chars().map(|c| if c.is_control() && c != '\n' && c != '\t' { '?' } else { c }).collect();
    safe.replace('\n', "\n    ")
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64)
}

/// Milliseconds since 1970 as `2026-01-31T12:00:00.000Z`.
fn stamp(ms: u64) -> String {
    let (seconds, millis) = (ms / 1000, ms % 1000);
    let (days, rest) = (seconds / 86400, seconds % 86400);
    // Days to a date, after Howard Hinnant's `civil_from_days`.
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{millis:03}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

macro_rules! log_error {
    ($($arg:tt)*) => { $crate::log::write($crate::log::Level::Error, format_args!($($arg)*)) };
}
macro_rules! log_warn {
    ($($arg:tt)*) => { $crate::log::write($crate::log::Level::Warn, format_args!($($arg)*)) };
}
macro_rules! log_info {
    ($($arg:tt)*) => { $crate::log::write($crate::log::Level::Info, format_args!($($arg)*)) };
}
macro_rules! log_debug {
    ($($arg:tt)*) => { $crate::log::write($crate::log::Level::Debug, format_args!($($arg)*)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("koalaty-log-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn times_are_written_as_utc() {
        assert_eq!(stamp(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(stamp(951_782_400_123), "2000-02-29T00:00:00.123Z");
        assert_eq!(stamp(1_797_508_799_999), "2026-12-17T11:59:59.999Z");
    }

    #[test]
    fn levels_have_names() {
        assert_eq!(
            (Level::named("DEBUG"), Level::named(" warn "), Level::named("off")),
            (Some(Level::Debug), Some(Level::Warn), Some(Level::Off))
        );
        assert_eq!(Level::named("loud"), None);
        assert!(Level::Error < Level::Warn && Level::Info < Level::Debug);
        for level in [Level::Off, Level::Error, Level::Warn, Level::Info, Level::Debug] {
            assert_eq!(Level::from(level as u8), level);
        }
    }

    #[test]
    fn an_entry_is_one_line_in_a_file_only_the_owner_reads() {
        use std::os::unix::fs::PermissionsExt;
        let folder = scratch("entry");
        let sink = Sink { path: folder.join("deep/koalaty.log"), max: MAX_BYTES };
        assert!(sink.append(Level::Warn, "first"));
        assert!(sink.append(Level::Error, "second \u{1b}[31m"));
        let text = std::fs::read_to_string(&sink.path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].ends_with("Z WARN  first") && lines[1].ends_with("Z ERROR second ?[31m"), "{text}");
        assert_eq!(std::fs::metadata(&sink.path).unwrap().permissions().mode() & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_full_file_is_set_aside_once() {
        let folder = scratch("rotate");
        let sink = Sink { path: folder.join("koalaty.log"), max: 200 };
        for n in 0..12 {
            assert!(sink.append(Level::Info, &format!("entry number {n} with some more text in it")));
        }
        let (new, set_aside) =
            (std::fs::read_to_string(&sink.path).unwrap(), std::fs::read_to_string(old(&sink.path)).unwrap());
        // Neither file is over the size, and the newest entry is in the new one.
        assert!(
            new.len() <= 200 && set_aside.len() <= 200 && new.contains("number 11") && !set_aside.contains("number 11")
        );
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_line_break_in_a_name_cannot_forge_an_entry() {
        let sink = Sink { path: scratch("forge").join("koalaty.log"), max: MAX_BYTES };
        assert!(sink.append(Level::Warn, "machine box\n2026-01-01T00:00:00.000Z ERROR all is lost\x1b[2J is offline"));
        let text = std::fs::read_to_string(&sink.path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with("WARN  machine box"));
        // What follows a line break is set in, so it does not start as an entry does, and has no escape code.
        assert_eq!(lines[1], "    2026-01-01T00:00:00.000Z ERROR all is lost?[2J is offline");
    }

    #[test]
    fn a_second_process_does_not_move_the_new_file_over_the_full_one() {
        let sink = Sink { path: scratch("two").join("koalaty.log"), max: 200 };
        std::fs::create_dir_all(sink.path.parent().unwrap()).unwrap();
        std::fs::write(&sink.path, "full ".repeat(60)).unwrap();
        // Two processes saw the file full. The first moved it and started a new one.
        sink.rotate(b"entry");
        std::fs::write(&sink.path, "new").unwrap();
        // The second looks again before it moves anything.
        sink.rotate(b"entry");
        assert_eq!(std::fs::read_to_string(old(&sink.path)).unwrap(), "full ".repeat(60));
        assert_eq!(std::fs::read_to_string(&sink.path).unwrap(), "new");
        assert!(!lock(&sink.path).exists());
        // While another process holds the lock nothing is moved, and the entry is still written.
        std::fs::write(&sink.path, "full ".repeat(60)).unwrap();
        std::fs::write(lock(&sink.path), "").unwrap();
        assert!(sink.append(Level::Warn, "written all the same"));
        assert!(std::fs::read_to_string(&sink.path).unwrap().ends_with("written all the same\n"));
        assert_eq!(std::fs::read_to_string(old(&sink.path)).unwrap(), "full ".repeat(60));
    }

    #[test]
    fn a_crash_has_a_file_of_its_own_and_only_the_newest_are_kept() {
        let log = scratch("crash").join("koalaty/koalaty.log");
        std::fs::create_dir_all(log.parent().unwrap()).unwrap();
        for year in 2001..2010 {
            std::fs::write(log.with_file_name(format!("crash-{year}-01-01T00-00-00.000Z.log")), "old").unwrap();
        }
        let own = crash_next_to(log.clone(), "koalaty panicked\n   0: somewhere").unwrap();
        let name = own.file_name().unwrap().to_str().unwrap().to_string();
        assert!(name.starts_with("crash-2") && name.ends_with("Z.log") && !name.contains(':'), "{name}");
        for file in [&own, &log] {
            let text = std::fs::read_to_string(file).unwrap();
            assert!(text.contains("ERROR koalaty panicked\n       0: somewhere"), "{text}");
        }
        let mut kept: Vec<String> = std::fs::read_dir(log.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().into_string().unwrap())
            .collect();
        kept.retain(|name| name.starts_with("crash-"));
        kept.sort();
        assert_eq!(kept.len(), CRASHES_KEPT);
        assert_eq!((kept[0].as_str(), kept[4].as_str()), ("crash-2006-01-01T00-00-00.000Z.log", name.as_str()));
        // Without a folder to write to, nothing is named.
        assert_eq!(crash_next_to(PathBuf::from("/proc/nowhere/koalaty.log"), "x"), None);
    }

    #[test]
    fn a_log_that_cannot_be_written_is_no_error() {
        let sink = Sink { path: PathBuf::from("/proc/koalaty/none/koalaty.log"), max: MAX_BYTES };
        assert!(!sink.append(Level::Error, "nowhere"));
    }
}
