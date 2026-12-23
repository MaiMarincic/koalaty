//! Client for herdr-core: JSON-RPC on channel 0 of a framed connection,
//! terminal bytes and events on their own channels.
//! Frame: `[channel u32 LE][kind u8][len u32 LE][payload]`.

use crate::compat::{self, Checked};
use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::{mpsc, oneshot};

const DATA: u8 = 0;
const CREDIT: u8 = 1;
const CLOSE: u8 = 2;
const RESIZE: u8 = 3;
const FOCUS: u8 = 4;
const MAX_PAYLOAD: usize = 16 << 20;

/// What the core sends without being asked.
#[derive(Debug)]
pub enum Incoming {
    /// Program output on an attach channel.
    Output { channel: u32, bytes: Vec<u8> },
    /// An attach channel ended. `reason` is the core's JSON, or null.
    Closed { channel: u32, reason: Value },
    /// One `event` or `missed` notification from the subscription.
    Event(Value),
    /// The connection is gone.
    Lost(String),
}

type Reply = oneshot::Sender<Result<Value>>;

struct Pending {
    reply: Reply,
    /// The reply names the events channel.
    subscribe: bool,
}

/// The calls that wait for their answer.
#[derive(Default)]
struct Calls {
    waiting: HashMap<u64, Pending>,
    /// The connection is gone: no answer will come.
    lost: bool,
}

pub struct Core {
    writer: tokio::sync::Mutex<OwnedWriteHalf>,
    pending: Arc<Mutex<Calls>>,
    next_id: AtomicU64,
    /// What the core said about itself when the connection was made.
    pub hello: Checked,
}

/// The core's socket: `HC_SOCKET`, else the runtime dir, else beside the state.
/// Mirrors herdr-core's `Paths::from_env` for Unix, without the config file's `socket`.
pub fn socket_path() -> PathBuf {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    socket_in(&var, std::env::home_dir().unwrap_or_else(|| "/".into()), run_user())
}

/// `/run/user/<uid>`, where a login keeps its sockets. The core falls back
/// to it when `XDG_RUNTIME_DIR` is not set, as in some ssh logins.
fn run_user() -> Option<PathBuf> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    Some(PathBuf::from(format!("/run/user/{}", real_uid(&status)?))).filter(|dir| dir.is_dir())
}

/// The real user id from `/proc/self/status`, which is what the core's
/// `getuid()` gives. The owner of `/proc/self` is root for a process that
/// cannot be dumped.
fn real_uid(status: &str) -> Option<u32> {
    status.lines().find_map(|line| line.strip_prefix("Uid:"))?.split_whitespace().next()?.parse().ok()
}

/// The socket for an environment. `var` reads a variable that is set and
/// not empty, and `run_user` is the login's runtime dir when it exists.
fn socket_in(var: &dyn Fn(&str) -> Option<PathBuf>, home: PathBuf, run_user: Option<PathBuf>) -> PathBuf {
    if let Some(socket) = var("HC_SOCKET") {
        return socket;
    }
    let session = var("HC_SESSION")
        .map(|s| s.to_string_lossy().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or("default".into());
    let dir = match var("XDG_RUNTIME_DIR").or(run_user) {
        Some(run) => run.join("herdr-core"),
        None => var("XDG_STATE_HOME").unwrap_or(home.join(".local/state")).join("herdr-core").join(&session),
    };
    dir.join(format!("{session}.sock"))
}

impl Core {
    /// Connects, starting the core with `hc server start` if nothing listens.
    pub async fn connect() -> Result<(Arc<Core>, mpsc::UnboundedReceiver<Incoming>)> {
        let path = socket_path();
        let stream = match UnixStream::connect(&path).await {
            Ok(stream) => stream,
            Err(why) => {
                log_info!("no core listens at {} ({why}): starting one with `hc server start`", path.display());
                let status = tokio::process::Command::new("hc")
                    .args(["server", "start"])
                    .stdout(std::process::Stdio::null())
                    .status()
                    .await
                    .context("cannot run `hc server start`; is herdr-core installed?")?;
                if !status.success() {
                    bail!("`hc server start` failed: {status}");
                }
                UnixStream::connect(&path).await.with_context(|| format!("no core at {}", path.display()))?
            }
        };
        log_info!("connected to the core at {}", path.display());
        Core::over(stream).await
    }

    /// Connects to the core that listens at `path`. Starts none.
    pub async fn connect_to(path: &std::path::Path) -> Result<(Arc<Core>, mpsc::UnboundedReceiver<Incoming>)> {
        Core::over(UnixStream::connect(path).await.with_context(|| format!("no core at {}", path.display()))?).await
    }

    /// Says hello on a fresh connection, checks what the core answers and
    /// switches to frames. The core is told the generation koalaty speaks,
    /// so one of another generation refuses in its own words.
    async fn over(stream: UnixStream) -> Result<(Arc<Core>, mpsc::UnboundedReceiver<Incoming>)> {
        let (read, mut write) = stream.into_split();
        let mut read = BufReader::new(read);
        let request = json!({"jsonrpc": "2.0", "id": 0, "method": "hello", "params": {"framed": true, "generation": compat::GENERATION}});
        write.write_all(format!("{request}\n").as_bytes()).await?;
        let mut line = String::new();
        read.read_line(&mut line).await?;
        let hello: Value = serde_json::from_str(&line).context("the core's hello reply is not JSON")?;
        if let Some(err) = hello.get("error") {
            let error = rpc_error(err);
            if error.kind == "unsupported_generation" {
                bail!(
                    "this herdr-core does not speak protocol generation {}, which koalaty needs: {error}. Update koalaty",
                    compat::GENERATION
                );
            }
            bail!("{error}");
        }
        let hello = compat::check(&hello["result"])?;
        log_info!(
            "the core is herdr-core {}",
            if hello.version.is_empty() { "of an unknown version" } else { hello.version.as_str() }
        );
        for said in hello.notice.iter().chain(&hello.read_only) {
            log_warn!("{said}");
        }
        let pending = Arc::new(Mutex::new(Calls::default()));
        let (tx, rx) = mpsc::unbounded_channel();
        let core = Arc::new(Core {
            writer: tokio::sync::Mutex::new(write),
            pending: pending.clone(),
            next_id: AtomicU64::new(1),
            hello,
        });
        tokio::spawn(read_loop(read, pending, tx, core.clone()));
        Ok((core, rx))
    }

    pub async fn call(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (reply, answer) = oneshot::channel();
        {
            let mut calls = calls(&self.pending);
            // Nothing reads the answers of a lost connection: the call would wait for ever.
            if calls.lost {
                bail!("lost the core during {method}");
            }
            calls.waiting.insert(id, Pending { reply, subscribe: method == "events.subscribe" });
        }
        let request = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        if let Err(e) = self.frame(0, DATA, request.to_string().as_bytes()).await {
            calls(&self.pending).waiting.remove(&id);
            return Err(e);
        }
        log_debug!("call {id} {method}");
        let answer = answer.await.map_err(|_| anyhow!("lost the core during {method}")).and_then(|answer| answer);
        match &answer {
            Ok(_) => log_debug!("call {id} {method} answered"),
            // Routine: someone else wrote a document first, or a terminal ended meanwhile. The caller deals with it.
            Err(error) if matches!(kind(error), "conflict" | "not_found") => {
                log_debug!("call {id} {method}: {}", for_log(error))
            }
            Err(error) => log_warn!("call {id} {method} failed: {}", for_log(error)),
        }
        answer
    }

    /// Bytes for the program: keys and pastes.
    pub async fn input(&self, channel: u32, bytes: &[u8]) -> Result<()> {
        self.frame(channel, DATA, bytes).await
    }

    /// Tells the core this viewer wrote out `len` bytes, so it may send more.
    pub async fn credit(&self, channel: u32, len: usize) -> Result<()> {
        self.frame(channel, CREDIT, &(len as u32).to_le_bytes()).await
    }

    pub async fn resize(&self, channel: u32, cols: u16, rows: u16) -> Result<()> {
        let mut payload = cols.to_le_bytes().to_vec();
        payload.extend(rows.to_le_bytes());
        self.frame(channel, RESIZE, &payload).await
    }

    pub async fn focus(&self, channel: u32, gained: bool) -> Result<()> {
        self.frame(channel, FOCUS, &[gained as u8]).await
    }

    /// Detaches from an attach channel.
    pub async fn close(&self, channel: u32) -> Result<()> {
        self.frame(channel, CLOSE, &[]).await
    }

    async fn frame(&self, channel: u32, kind: u8, payload: &[u8]) -> Result<()> {
        let mut out = Vec::with_capacity(9 + payload.len());
        out.extend(channel.to_le_bytes());
        out.push(kind);
        out.extend((payload.len() as u32).to_le_bytes());
        out.extend(payload);
        self.writer.lock().await.write_all(&out).await.context("lost the core")
    }
}

/// The waiting calls. A thread that panicked while it held them leaves them usable: every change to them is one step.
fn calls(pending: &Mutex<Calls>) -> std::sync::MutexGuard<'_, Calls> {
    pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// An error the core answered with. `kind` is its word for it, such as `conflict` or `not_found`.
#[derive(Debug)]
pub struct RpcError {
    pub message: String,
    pub kind: String,
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for RpcError {}

/// The core's word for a failed call. Empty when the failure was not the core's answer.
/// A failed call as the log has it. The core's own words may quote a command line or a path, so of an error the
/// core sent only the kind is written. An error koalaty made itself, such as a lost connection, is written out.
fn for_log(error: &anyhow::Error) -> String {
    match error.downcast_ref::<RpcError>() {
        Some(rpc) if rpc.kind.is_empty() => "an error of no kind".to_string(),
        Some(rpc) => rpc.kind.clone(),
        None => format!("{error}"),
    }
}

pub fn kind(error: &anyhow::Error) -> &str {
    error.downcast_ref::<RpcError>().map_or("", |e| e.kind.as_str())
}

/// `message (hint)` and the kind from a JSON-RPC error object.
fn rpc_error(err: &Value) -> RpcError {
    let message = err["message"].as_str().unwrap_or("core error");
    let message = match err["data"]["hint"].as_str().filter(|h| !h.is_empty()) {
        Some(hint) => format!("{message} ({hint})"),
        None => message.to_string(),
    };
    RpcError { message, kind: err["data"]["kind"].as_str().unwrap_or("").to_string() }
}

async fn read_loop(
    mut read: BufReader<OwnedReadHalf>,
    pending: Arc<Mutex<Calls>>,
    tx: mpsc::UnboundedSender<Incoming>,
    core: Arc<Core>,
) {
    let mut events_channel = 0u32;
    let lost = loop {
        let mut header = [0u8; 9];
        if let Err(e) = read.read_exact(&mut header).await {
            break e.to_string();
        }
        let channel = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
        let len = u32::from_le_bytes([header[5], header[6], header[7], header[8]]) as usize;
        if len > MAX_PAYLOAD {
            break format!("frame of {len} bytes");
        }
        let mut payload = vec![0; len];
        if let Err(e) = read.read_exact(&mut payload).await {
            break e.to_string();
        }
        let sent = match (channel, header[4]) {
            (0, DATA) => {
                let Ok(message) = serde_json::from_slice::<Value>(&payload) else {
                    log_warn!("the core sent {len} bytes on the call channel that are not JSON");
                    continue;
                };
                let Some(id) = message["id"].as_u64() else { continue };
                let Some(waiting) = calls(&pending).waiting.remove(&id) else {
                    log_debug!("the core answered call {id}, which nothing waits for");
                    continue;
                };
                let result = match message.get("error") {
                    Some(err) => Err(anyhow::Error::new(rpc_error(err))),
                    None => Ok(message["result"].clone()),
                };
                if waiting.subscribe
                    && let Ok(result) = &result
                {
                    events_channel = result["channel"].as_u64().unwrap_or(0) as u32;
                }
                let _ = waiting.reply.send(result);
                Ok(())
            }
            (ch, DATA) if ch == events_channel => {
                // Events are flow-controlled like output: without credit the core stops sending them.
                if core.credit(ch, payload.len()).await.is_err() {
                    break "lost the core".to_string();
                }
                payload
                    .split(|b| *b == b'\n')
                    .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
                    .try_for_each(|event| tx.send(Incoming::Event(event)))
            }
            (ch, DATA) => tx.send(Incoming::Output { channel: ch, bytes: payload }),
            (ch, CLOSE) => {
                let reason = serde_json::from_slice(&payload).unwrap_or(Value::Null);
                tx.send(Incoming::Closed { channel: ch, reason })
            }
            _ => Ok(()),
        };
        if sent.is_err() {
            return; // the app is gone
        }
    };
    {
        let mut calls = calls(&pending);
        calls.lost = true;
        calls.waiting.clear();
    }
    log_error!("lost the core: {lost}");
    let _ = tx.send(Incoming::Lost(lost));
}

#[cfg(test)]
pub mod fake;
#[cfg(test)]
mod tests;
