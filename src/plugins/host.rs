//! A plugin's program: started as a child process, spoken to in JSON-RPC, one
//! object per line, over its stdin and stdout. Everything here runs in tasks
//! of its own. The app only ever hands over a line or takes a parsed one, so
//! a program that hangs, floods or dies costs the app nothing.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore, mpsc};

/// The longest line a program may send.
pub const LINE_MAX: usize = 1 << 20;
/// Lines in a row that are not JSON-RPC before the program is stopped.
const BAD_LINES: usize = 5;
/// Messages of one program the app has not handled yet. More wait in the program's own pipe.
const UNHANDLED: usize = 64;
/// Lines that wait to be written to a program. A program that does not read is stopped.
const UNWRITTEN: usize = 256;
/// How long a drawing waits for a newer one of the same thing to replace it.
const FRAME: Duration = Duration::from_millis(33);
/// Messages a program gets through in a second. More wait.
const PER_SECOND: usize = 100;
/// Lines of a program that are read in a second, drawings that replace each other included.
const READ_PER_SECOND: usize = 500;
/// Drawings of different things that wait for one frame. A newer one pushes the oldest out.
const HELD: usize = 32;
/// How long a program has to end after it was asked to.
pub const GRACE: Duration = Duration::from_millis(500);
/// A program's log is moved aside at this size. One older log is kept.
const LOG_MAX: u64 = 1 << 20;

/// What a program's tasks tell the app.
pub enum Event {
    /// A JSON-RPC object the program sent. The permit is its place among the unhandled ones.
    Message { plugin: String, run: u64, value: Value, permit: OwnedSemaphorePermit },
    /// The program is gone, and why.
    Exited { plugin: String, run: u64, why: String },
}

enum Stop {
    /// Ask first, with a `shutdown` notification, then end it.
    Grace,
    Now(String),
}

/// How the reading of a program ended.
enum End {
    /// Koalaty ends it, and why.
    Now(String),
    /// It was asked to end and has a moment to do so.
    Grace,
    /// It closed its output, or ended.
    Closed,
}

/// What it takes to start a program.
pub struct Spec {
    pub plugin: String,
    /// The plugin's folder: where the program starts.
    pub dir: PathBuf,
    /// What to run, as `plugins::read` found it in the folder it took the fingerprint of.
    pub program: super::Program,
    /// Where its stderr goes. None drops it.
    pub log: Option<PathBuf>,
}

/// The app's end of a running program.
pub struct Handle {
    /// Tells one start of a program from the next.
    pub run: u64,
    lines: mpsc::Sender<String>,
    stop: mpsc::Sender<Stop>,
    /// Set once the program is to end: nothing it sends is waited for any more.
    halted: Arc<(AtomicBool, Notify)>,
    task: tokio::task::JoinHandle<()>,
}

impl Handle {
    /// Queues a message for the program. False when it has stopped reading: the caller ends it.
    pub fn send(&self, value: &Value) -> bool {
        self.lines.try_send(value.to_string()).is_ok()
    }

    /// Ends the program now.
    pub fn kill(&self, why: &str) {
        self.halt();
        let _ = self.stop.try_send(Stop::Now(why.to_string()));
    }

    fn halt(&self) {
        self.halted.0.store(true, Ordering::Relaxed);
        self.halted.1.notify_one();
    }

    /// Asks the program to end, and ends it after `GRACE`.
    pub fn shutdown(&self) {
        let _ = self.lines.try_send(serde_json::json!({"jsonrpc": "2.0", "method": "shutdown"}).to_string());
        self.halt();
        let _ = self.stop.try_send(Stop::Grace);
    }

    /// Waits until the program is gone.
    pub async fn gone(self) {
        let _ = self.task.await;
    }
}

/// The folder the programs' logs are in.
pub fn log_dir() -> PathBuf {
    crate::log::state_dir().join("plugins")
}

/// Opens a program's log to add to it. One that is full is moved to `<name>.1` first.
fn open_log(path: &Path) -> Option<(std::fs::File, u64)> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    // Only for the user, as koalaty's own log is: a program may print what it was given.
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(path.parent()?).ok()?;
    if std::fs::metadata(path).is_ok_and(|meta| meta.len() >= LOG_MAX) {
        let mut old = path.as_os_str().to_owned();
        old.push(".1");
        let _ = std::fs::rename(path, old);
    }
    let file = std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(path).ok()?;
    let size = file.metadata().map_or(0, |meta| meta.len());
    Some((file, size))
}

/// Writes what a program says on stderr to its log, and starts a new log when one is full,
/// so a program that never stops talking fills two files and no more.
async fn keep_log(mut from: tokio::process::ChildStderr, path: PathBuf) {
    use std::io::Write;
    use tokio::io::AsyncReadExt;
    let mut log = open_log(&path);
    let mut chunk = vec![0u8; 8192];
    loop {
        let read = match from.read(&mut chunk).await {
            Ok(0) | Err(_) => return,
            Ok(read) => read,
        };
        // Without a log the program is still read, so it never blocks on a full pipe.
        let Some((file, size)) = &mut log else { continue };
        if file.write_all(&chunk[..read]).is_err() {
            log = None;
            continue;
        }
        *size += read as u64;
        if *size >= LOG_MAX {
            log = open_log(&path);
        }
    }
}

/// Whether a child has ended. It is not reaped, so its id stays its own and its group's.
fn ended(pid: i32) -> bool {
    // SAFETY: an all-zero siginfo_t is a valid one, and waitid only writes into it.
    // WNOWAIT leaves the child as it is, for tokio to reap.
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    let flags = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
    let rc = unsafe { libc::waitid(libc::P_PID, pid as libc::id_t, &mut info, flags) };
    // With no child to report, waitid leaves the signal at zero.
    rc != 0 || info.si_signo != 0
}

/// Reads up to the next newline into `line`. Ok(false) at the end of the stream.
/// Safe to drop and call again: what was read stays in `line`.
async fn read_line<R: AsyncBufRead + Unpin>(reader: &mut R, line: &mut Vec<u8>) -> std::io::Result<bool> {
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return Ok(false);
        }
        let (take, whole) = match available.iter().position(|byte| *byte == b'\n') {
            Some(at) => (at + 1, true),
            None => (available.len(), false),
        };
        line.extend_from_slice(&available[..take]);
        reader.consume(take);
        if line.len() > LINE_MAX {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "a line over 1 MiB"));
        }
        if whole {
            return Ok(true);
        }
    }
}

/// What a drawing replaces: an older drawing of the same segment or panel.
fn drawing(value: &Value) -> Option<String> {
    let method = value["method"].as_str().filter(|m| matches!(*m, "segment.set" | "panel.draw"))?;
    value.get("id").is_none().then(|| format!("{method} {}", value["params"]["id"].as_str().unwrap_or("")))
}

/// Starts a program. `out` gets what it sends and, once, that it is gone.
pub fn start(spec: Spec, run: u64, out: impl Fn(Event) + Send + Sync + 'static) -> Handle {
    let (lines, mut unwritten) = mpsc::channel::<String>(UNWRITTEN);
    let (stop, mut stops) = mpsc::channel::<Stop>(4);
    let halted = Arc::new((AtomicBool::new(false), Notify::new()));
    let halt = halted.clone();
    let task = tokio::spawn(async move {
        let plugin = spec.plugin.clone();
        let gone = |why: String| out(Event::Exited { plugin: plugin.clone(), run, why });
        let mut command = tokio::process::Command::new(&spec.program.path);
        command
            .args(&spec.program.args)
            .current_dir(&spec.dir)
            .env("KOALATY_PLUGIN", &spec.plugin)
            .env("KOALATY_PLUGIN_DIR", &spec.dir)
            // Python would write its compiled files into the folder, which then is not the one that was allowed.
            .env("PYTHONDONTWRITEBYTECODE", "1");
        // Its own process group: what it started ends with it, and it cannot read the terminal.
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(if spec.log.is_some() { Stdio::piped() } else { Stdio::null() })
            .kill_on_drop(true)
            .process_group(0);
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(e) => return gone(format!("cannot start {}: {e}", spec.program.path.display())),
        };
        // The child's id is its group's too. It stays the child's until `wait` below reaps it.
        let pid = child.id().and_then(|id| i32::try_from(id).ok());
        let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return gone("it has no pipes".into());
        };
        let logger =
            child.stderr.take().zip(spec.log.clone()).map(|(stderr, path)| tokio::spawn(keep_log(stderr, path)));
        let writer = tokio::spawn(async move {
            while let Some(mut line) = unwritten.recv().await {
                line.push('\n');
                if stdin.write_all(line.as_bytes()).await.is_err() || stdin.flush().await.is_err() {
                    break;
                }
            }
        });
        let unhandled = Arc::new(Semaphore::new(UNHANDLED));
        // What went to the app and what was read, in the running second.
        let sent = AtomicUsize::new(0);
        let forward = async |value: Value| {
            if halt.0.load(Ordering::Relaxed) {
                return;
            }
            sent.fetch_add(1, Ordering::Relaxed);
            tokio::select! {
                permit = unhandled.clone().acquire_owned() => {
                    if let Ok(permit) = permit {
                        out(Event::Message { plugin: plugin.clone(), run, value, permit });
                    }
                }
                _ = halt.1.notified() => {}
            }
        };
        let mut reader = BufReader::new(stdout);
        let mut line = Vec::new();
        let mut bad = 0;
        // Drawings that wait for the frame, the newest of each.
        let mut held: Vec<(String, Value)> = Vec::new();
        let mut flush_at: Option<tokio::time::Instant> = None;
        let (mut second, mut lines) = (tokio::time::Instant::now(), 0usize);
        // A program can end and leave its output open in something it started. Then only a look tells.
        let mut look = tokio::time::interval(Duration::from_millis(250));
        let end = loop {
            if second.elapsed() >= Duration::from_secs(1) {
                second = tokio::time::Instant::now();
                lines = 0;
                sent.store(0, Ordering::Relaxed);
            }
            let busy = sent.load(Ordering::Relaxed) > PER_SECOND || lines > READ_PER_SECOND;
            tokio::select! {
                biased;
                stop = stops.recv() => match stop {
                    Some(Stop::Now(why)) => break End::Now(why),
                    Some(Stop::Grace) | None => break End::Grace,
                },
                _ = tokio::time::sleep_until(flush_at.unwrap_or_else(tokio::time::Instant::now)), if flush_at.is_some() => {
                    flush_at = None;
                    for (_, value) in held.drain(..) {
                        forward(value).await;
                    }
                }
                // Too talkative: for the rest of the second it is not read. A stop does not wait for that.
                _ = tokio::time::sleep_until(second + Duration::from_secs(1)), if busy => {}
                read = read_line(&mut reader, &mut line), if !busy => {
                    let whole = match read {
                        Ok(true) => true,
                        Ok(false) => false,
                        Err(e) => break End::Now(format!("{e}")),
                    };
                    lines += 1;
                    let text = std::mem::take(&mut line);
                    let parsed = serde_json::from_slice::<Value>(&text).ok().filter(|v| v.is_object() && (v.get("method").is_some() || v.get("id").is_some()));
                    match parsed {
                        Some(value) => {
                            bad = 0;
                            match drawing(&value) {
                                Some(key) => {
                                    held.retain(|(known, _)| *known != key);
                                    if held.len() >= HELD {
                                        held.remove(0);
                                    }
                                    held.push((key, value));
                                    flush_at.get_or_insert_with(|| tokio::time::Instant::now() + FRAME);
                                }
                                None => {
                                    // What was drawn before it comes before it.
                                    flush_at = None;
                                    for (_, value) in held.drain(..) {
                                        forward(value).await;
                                    }
                                    forward(value).await;
                                }
                            }
                        }
                        None if text.iter().all(u8::is_ascii_whitespace) => {}
                        None => {
                            bad += 1;
                            if bad >= BAD_LINES {
                                break End::Now("it sends lines that are not JSON-RPC".to_string());
                            }
                        }
                    }
                    if !whole {
                        break End::Closed;
                    }
                }
                _ = look.tick() => {
                    if pid.is_some_and(ended) {
                        break End::Closed;
                    }
                }
            }
        };
        // A program that was asked to end, or that closed its output, has a moment to end by itself.
        if let (End::Grace | End::Closed, Some(pid)) = (&end, pid) {
            let until = tokio::time::Instant::now() + GRACE;
            while !ended(pid) && tokio::time::Instant::now() < until {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }
        let by_itself = pid.is_some_and(ended);
        // Then everything in its group is ended: what it started, and itself when it is still there.
        if let Some(group) = pid {
            // SAFETY: killpg takes two integers and touches no memory. The child is not reaped yet,
            // so the id is still its own and no other group's.
            unsafe { libc::killpg(group, libc::SIGKILL) };
        }
        let _ = child.start_kill();
        let status = child.wait().await;
        writer.abort();
        if let Some(logger) = logger {
            // What it wrote last is still in the pipe: the log gets a moment to take it.
            let _ = tokio::time::timeout(Duration::from_millis(100), logger).await;
        }
        gone(match (end, status) {
            (End::Now(why), _) => why,
            (End::Grace, _) => "stopped".to_string(),
            (End::Closed, _) if !by_itself => "it closed its output".to_string(),
            (End::Closed, Ok(status)) if status.success() => "it ended".to_string(),
            (End::Closed, Ok(status)) => format!("it ended with {status}"),
            (End::Closed, Err(e)) => format!("it ended: {e}"),
        });
    });
    Handle { run, lines, stop, halted, task }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::Instant;

    /// Starts `sh -c script` as a plugin and gives what it reports.
    fn run(script: &str) -> (Handle, mpsc::UnboundedReceiver<Event>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let spec = Spec {
            plugin: "test".into(),
            dir: std::env::temp_dir(),
            program: crate::plugins::Program { path: "sh".into(), args: vec!["-c".into(), script.into()] },
            log: None,
        };
        let handle = start(spec, 7, move |event| {
            let _ = tx.send(event);
        });
        (handle, rx)
    }

    async fn next(rx: &mut mpsc::UnboundedReceiver<Event>) -> Event {
        tokio::time::timeout(Duration::from_secs(10), rx.recv())
            .await
            .expect("the program said nothing")
            .expect("the tasks are gone")
    }

    #[tokio::test]
    async fn what_a_program_started_ends_with_it() {
        let (handle, mut rx) = run(r#"sleep 600 & echo "{\"method\":\"child\",\"params\":$!}"; wait"#);
        let child = message(&mut rx).await["params"].as_i64().unwrap() as i32;
        // SAFETY: kill with signal 0 only asks whether the process is there.
        let alive = || unsafe { libc::kill(child, 0) } == 0;
        assert!(alive());
        handle.kill("the test is over");
        handle.gone().await;
        let until = Instant::now() + Duration::from_secs(5);
        while alive() && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(!alive());
    }

    /// Whether a process is there. One that was reaped, or never was, is not.
    fn alive(pid: i32) -> bool {
        // SAFETY: kill with signal 0 only asks whether the process is there.
        unsafe { libc::kill(pid, 0) == 0 }
    }

    async fn dies(pid: i32) -> bool {
        let until = Instant::now() + Duration::from_secs(5);
        while alive(pid) && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        !alive(pid)
    }

    #[tokio::test]
    async fn a_program_that_closes_its_output_is_ended() {
        // It closes stdout and stays. Nothing more can come from it, so it goes.
        let (handle, mut rx) = run(r#"echo "{\"method\":\"me\",\"params\":$$}"; exec 1>&-; sleep 600"#);
        let pid = message(&mut rx).await["params"].as_i64().unwrap() as i32;
        assert_eq!(exit(&mut rx).await, "it closed its output");
        handle.gone().await;
        assert!(dies(pid).await);
    }

    #[tokio::test]
    async fn a_program_that_closed_its_output_can_still_be_stopped() {
        // Stopped in the moment it has to end by itself: the stop is not lost.
        let (handle, mut rx) = run(r#"echo "{\"method\":\"me\",\"params\":$$}"; exec 1>&-; sleep 600"#);
        let pid = message(&mut rx).await["params"].as_i64().unwrap() as i32;
        handle.kill("enough");
        let started = Instant::now();
        handle.gone().await;
        assert!(started.elapsed() < Duration::from_secs(3));
        assert!(dies(pid).await);
    }

    #[tokio::test]
    async fn what_a_program_started_ends_when_the_program_ends_by_itself() {
        // It leaves at `shutdown`, as a well-behaved program does, with a child still running.
        let (handle, mut rx) = run(r#"sleep 600 & echo "{\"method\":\"child\",\"params\":$!}"; read line; exit 0"#);
        let child = message(&mut rx).await["params"].as_i64().unwrap() as i32;
        assert!(alive(child));
        handle.shutdown();
        assert_eq!(exit(&mut rx).await, "stopped");
        handle.gone().await;
        assert!(dies(child).await);
        // The same for one that ends without being asked.
        let (handle, mut rx) = run(r#"sleep 600 & echo "{\"method\":\"child\",\"params\":$!}""#);
        let child = message(&mut rx).await["params"].as_i64().unwrap() as i32;
        assert_eq!(exit(&mut rx).await, "it ended");
        handle.gone().await;
        assert!(dies(child).await);
    }

    #[tokio::test]
    async fn drawings_of_many_things_do_not_pile_up() {
        // 200 segments in one frame: the newest few reach the app, the rest are dropped.
        let script = r#"i=0; while [ $i -lt 200 ]; do printf '{"method":"segment.set","params":{"id":"s%s","text":"x"}}\n' $i; i=$((i+1)); done; sleep 1"#;
        let (handle, mut rx) = run(script);
        let mut got = 0;
        while let Event::Message { .. } = next(&mut rx).await {
            got += 1;
        }
        handle.gone().await;
        assert!((1..=PER_SECOND + HELD).contains(&got), "{got}");
    }

    #[test]
    fn a_log_is_only_for_the_user() {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::plugins::tests::scratch("log-mode");
        let path = dir.join("plugins/p.log");
        open_log(&path).unwrap();
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&path), mode(path.parent().unwrap())), (0o600, 0o700));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_full_log_is_moved_aside() {
        let dir = crate::plugins::tests::scratch("log");
        let path = dir.join("p.log");
        std::fs::write(&path, vec![b'x'; LOG_MAX as usize]).unwrap();
        let (_, size) = open_log(&path).unwrap();
        assert_eq!(size, 0);
        assert_eq!(std::fs::metadata(dir.join("p.log.1")).unwrap().len(), LOG_MAX);
        std::fs::write(&path, "short").unwrap();
        assert_eq!(open_log(&path).unwrap().1, 5);
        let _ = std::fs::remove_dir_all(dir);
    }

    async fn message(rx: &mut mpsc::UnboundedReceiver<Event>) -> Value {
        match next(rx).await {
            Event::Message { value, run: 7, .. } => value,
            Event::Message { .. } => panic!("a message of another run"),
            Event::Exited { why, .. } => panic!("gone: {why}"),
        }
    }

    async fn exit(rx: &mut mpsc::UnboundedReceiver<Event>) -> String {
        loop {
            if let Event::Exited { why, .. } = next(rx).await {
                return why;
            }
        }
    }

    #[tokio::test]
    async fn lines_go_both_ways() {
        // It answers each line it reads with that line's id.
        let (handle, mut rx) = run(
            r#"while read -r line; do id=${line#*\"id\":}; id=${id%%,*}; printf '{"jsonrpc":"2.0","id":%s,"result":{"api":0}}\n' "${id%\}}"; done"#,
        );
        assert!(handle.send(&json!({"jsonrpc": "2.0", "id": 41, "method": "initialize"})));
        assert_eq!(message(&mut rx).await, json!({"jsonrpc": "2.0", "id": 41, "result": {"api": 0}}));
        handle.shutdown();
        // It does not end by itself, so it is ended after the grace time.
        assert_eq!(exit(&mut rx).await, "stopped");
        handle.gone().await;
    }

    #[tokio::test]
    async fn a_program_that_ends_or_cannot_start_is_reported() {
        let (_h, mut rx) = run("exit 3");
        assert!(exit(&mut rx).await.contains("exit status: 3"));
        let (_h, mut rx) = run(r#"printf '{"method":"notify","params":{"title":"bye"}}'"#);
        // A last line without a newline still counts.
        assert_eq!(message(&mut rx).await["params"]["title"], "bye");
        assert_eq!(exit(&mut rx).await, "it ended");
        let (tx, mut rx) = mpsc::unbounded_channel();
        let spec = Spec {
            plugin: "test".into(),
            dir: std::env::temp_dir(),
            program: crate::plugins::Program { path: "/no/such/program".into(), args: Vec::new() },
            log: None,
        };
        let _h = start(spec, 7, move |event| {
            let _ = tx.send(event);
        });
        assert!(exit(&mut rx).await.contains("cannot start"));
    }

    #[tokio::test]
    async fn garbage_and_endless_lines_stop_the_program() {
        let (_h, mut rx) = run("echo one; echo; echo '[1]'; echo '{\"x\":1}'; echo two; echo three; sleep 30");
        assert!(exit(&mut rx).await.contains("not JSON-RPC"));
        // A good line between bad ones starts the count again.
        let (handle, mut rx) = run("echo a; echo b; echo c; echo d; echo '{\"method\":\"notify\"}'; echo e; sleep 30");
        assert_eq!(message(&mut rx).await["method"], "notify");
        handle.kill("enough");
        assert_eq!(exit(&mut rx).await, "enough");
        let (_h, mut rx) = run("head -c 1200000 /dev/zero | tr '\\0' 'x'; sleep 30");
        assert!(exit(&mut rx).await.contains("over 1 MiB"));
    }

    #[tokio::test]
    async fn only_the_newest_drawing_of_a_thing_arrives() {
        let draw = |id: &str, n: u32| format!(r#"{{"method":"segment.set","params":{{"id":"{id}","text":"{n}"}}}}\n"#);
        // One write, so no frame ends between two of them.
        let all =
            [draw("a", 1), draw("b", 1), draw("a", 2), draw("a", 3), r#"{"method":"notify"}\n"#.to_string()].concat();
        let script = format!("printf '{all}'; sleep 30");
        let (_h, mut rx) = run(&script);
        let first = message(&mut rx).await;
        let second = message(&mut rx).await;
        assert_eq!((first["params"]["id"].as_str(), first["params"]["text"].as_str()), (Some("b"), Some("1")));
        assert_eq!((second["params"]["id"].as_str(), second["params"]["text"].as_str()), (Some("a"), Some("3")));
        // The message after the drawings comes after them.
        assert_eq!(message(&mut rx).await["method"], "notify");
    }

    #[tokio::test]
    async fn a_flood_waits_in_the_programs_own_pipe() {
        let (handle, mut rx) = run(r#"while :; do echo '{"method":"notify","params":{"title":"x"}}'; done"#);
        // Nobody handles the messages: the permits are kept.
        let mut kept = Vec::new();
        for _ in 0..UNHANDLED {
            match next(&mut rx).await {
                Event::Message { permit, .. } => kept.push(permit),
                Event::Exited { why, .. } => panic!("gone: {why}"),
            }
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(rx.try_recv().is_err(), "a message arrived that nobody had room for");
        // Killing it does not wait for the flood.
        let asked = Instant::now();
        drop(kept);
        handle.kill("flooding");
        assert_eq!(exit(&mut rx).await, "flooding");
        assert!(asked.elapsed() < Duration::from_secs(5));
    }

    #[tokio::test]
    async fn a_program_that_does_not_read_fills_its_queue() {
        let (handle, mut rx) = run("sleep 30");
        let big = json!({"method": "changed", "params": {"value": "x".repeat(4096)}});
        let mut took = 0;
        while handle.send(&big) && took < 100_000 {
            took += 1;
        }
        // The pipe and the queue are full: the next line has no place.
        assert!((UNWRITTEN..100_000).contains(&took), "{took}");
        handle.kill("it does not read");
        assert_eq!(exit(&mut rx).await, "it does not read");
    }
}
