//! A core for tests: herdr-core's framed protocol on a Unix socket, in this
//! process. It keeps documents with versions as the core does, answers the
//! calls a test prepared, and records everything the client sent.

use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{mpsc, watch};

pub const DATA: u8 = 0;
pub const CREDIT: u8 = 1;
pub const CLOSE: u8 = 2;

/// The channel `events.subscribe` answers with.
pub const EVENTS: u32 = 1;

/// One frame as it goes over the socket.
pub fn frame(channel: u32, kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(9 + payload.len());
    out.extend(channel.to_le_bytes());
    out.push(kind);
    out.extend((payload.len() as u32).to_le_bytes());
    out.extend(payload);
    out
}

/// An error as the core answers one.
pub fn error(kind: &str, message: &str) -> Value {
    json!({"code": -32000, "message": message, "data": {"kind": kind, "hint": ""}})
}

/// What `hello` answers for a core of `version`, with every method koalaty calls.
pub fn hello(version: &str) -> Value {
    json!({"generation": 1, "version": version, "core": {"id": "fake", "name": "fake"}, "framed": true,
        "methods": crate::compat::METHODS, "features": ["framed", "attach", "events"]})
}

/// Documents by machine (empty for this one) and name, with their version.
pub type Docs = HashMap<(String, String), (Value, u64)>;

/// Another writer: it changes the documents when it is let in.
pub type Rival = Box<dyn FnMut(&mut Docs) + Send>;

pub struct State {
    /// What `hello` answers: a result, or `{"error": …}`.
    pub hello: Value,
    pub docs: Docs,
    /// The terminals `events.subscribe` and `terminal.list` answer with.
    pub terminals: Vec<Value>,
    /// Every call, in the order it came: id, method, params.
    pub calls: Vec<(u64, String, Value)>,
    /// Every frame the client sent on a channel other than 0.
    pub frames: Vec<(u32, u8, Vec<u8>)>,
    /// Methods that get no answer until the test gives one with `reply`.
    pub silent: HashSet<String>,
    /// Answers a test prepared, by method. They win over what the fake would answer.
    pub answers: HashMap<String, Result<Value, Value>>,
    /// Runs before a `doc.set` is looked at: another writer that gets in first.
    pub before_set: Option<Rival>,
    out: Option<mpsc::UnboundedSender<Vec<u8>>>,
    next_channel: u32,
}

pub struct Fake {
    pub path: PathBuf,
    state: Arc<Mutex<State>>,
    hang_up: watch::Sender<u32>,
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

impl Fake {
    /// Starts a fake core of the version koalaty is made for.
    pub fn start() -> Fake {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("kt-fake-{}-{}.sock", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).expect("cannot bind the fake core's socket");
        let state = Arc::new(Mutex::new(State {
            hello: hello(crate::compat::CORE),
            docs: HashMap::new(),
            terminals: Vec::new(),
            calls: Vec::new(),
            frames: Vec::new(),
            silent: HashSet::new(),
            answers: HashMap::new(),
            before_set: None,
            out: None,
            next_channel: EVENTS + 1,
        }));
        let (hang_up, hung) = watch::channel(0);
        let shared = state.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(serve(stream, shared.clone(), hung.clone()));
            }
        });
        Fake { path, state, hang_up }
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    /// Puts a document in place, as another writer would.
    pub fn put(&self, machine: &str, name: &str, value: Value) -> u64 {
        let mut state = self.state();
        let entry = state.docs.entry((machine.to_string(), name.to_string())).or_insert((Value::Null, 0));
        *entry = (value, entry.1 + 1);
        entry.1
    }

    pub fn doc(&self, machine: &str, name: &str) -> (Value, u64) {
        self.state().docs.get(&(machine.to_string(), name.to_string())).cloned().unwrap_or((Value::Null, 0))
    }

    /// How often `method` was called.
    pub fn count(&self, method: &str) -> usize {
        self.state().calls.iter().filter(|(_, name, _)| name == method).count()
    }

    /// Sends raw bytes to the client.
    pub fn send(&self, bytes: Vec<u8>) {
        let out = self.state().out.clone().expect("no client is connected");
        out.send(bytes).expect("the client is gone");
    }

    /// Sends one notification on the events channel.
    pub fn event(&self, notification: Value) {
        self.send(frame(EVENTS, DATA, format!("{notification}\n").as_bytes()));
    }

    /// Answers a call that was left without an answer.
    pub fn reply(&self, id: u64, result: Value) {
        self.send(frame(0, DATA, json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string().as_bytes()));
    }

    /// Ends every connection, as a core that stopped does.
    pub fn hang_up(&self) {
        self.hang_up.send_modify(|count| *count += 1);
    }

    /// Waits until `ready` holds for what the client sent.
    pub async fn wait(&self, what: &str, ready: impl Fn(&State) -> bool) {
        for _ in 0..400 {
            if ready(&self.state()) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("the fake core waited in vain for {what}");
    }
}

async fn serve(stream: UnixStream, state: Arc<Mutex<State>>, mut hung: watch::Receiver<u32>) {
    let (read, mut write) = stream.into_split();
    let mut read = BufReader::new(read);
    // Plain mode first: one line with `hello`, one line back.
    let mut line = String::new();
    if read.read_line(&mut line).await.is_err() {
        return;
    }
    let request: Value = serde_json::from_str(&line).unwrap_or_default();
    let hello = state.lock().unwrap().hello.clone();
    state.lock().unwrap().calls.push((request["id"].as_u64().unwrap_or(0), "hello".into(), request["params"].clone()));
    let refused = hello.get("error").is_some();
    let reply = if refused {
        json!({"jsonrpc": "2.0", "id": request["id"], "error": hello["error"]})
    } else {
        json!({"jsonrpc": "2.0", "id": request["id"], "result": hello})
    };
    if write.write_all(format!("{reply}\n").as_bytes()).await.is_err() || refused {
        return;
    }
    let (out, mut queued) = mpsc::unbounded_channel::<Vec<u8>>();
    state.lock().unwrap().out = Some(out.clone());
    let mut gone = hung.clone();
    let writer = tokio::spawn(async move {
        loop {
            tokio::select! {
                bytes = queued.recv() => match bytes {
                    Some(bytes) if write.write_all(&bytes).await.is_ok() => {}
                    _ => return,
                },
                _ = gone.changed() => return,
            }
        }
    });
    loop {
        let mut header = [0u8; 9];
        tokio::select! {
            read = read.read_exact(&mut header) => if read.is_err() { break },
            _ = hung.changed() => break,
        }
        let channel = u32::from_le_bytes(header[0..4].try_into().unwrap());
        let mut payload = vec![0; u32::from_le_bytes(header[5..9].try_into().unwrap()) as usize];
        if read.read_exact(&mut payload).await.is_err() {
            break;
        }
        if channel != 0 || header[4] != DATA {
            state.lock().unwrap().frames.push((channel, header[4], payload));
            continue;
        }
        let request: Value = serde_json::from_slice(&payload).unwrap_or_default();
        let (id, method) = (request["id"].as_u64().unwrap_or(0), request["method"].as_str().unwrap_or("").to_string());
        let answer = {
            let mut state = state.lock().unwrap();
            state.calls.push((id, method.clone(), request["params"].clone()));
            if state.silent.contains(&method) { None } else { Some(answer(&mut state, &method, &request["params"])) }
        };
        let message = match answer {
            None => continue,
            Some(Ok(result)) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Some(Err(error)) => json!({"jsonrpc": "2.0", "id": id, "error": error}),
        };
        let _ = out.send(frame(0, DATA, message.to_string().as_bytes()));
    }
    writer.abort();
}

fn answer(state: &mut State, method: &str, params: &Value) -> Result<Value, Value> {
    if let Some(prepared) = state.answers.get(method) {
        return prepared.clone();
    }
    let key = (params["on"].as_str().unwrap_or("").to_string(), params["name"].as_str().unwrap_or("").to_string());
    match method {
        "doc.get" => {
            let (value, version) = state.docs.get(&key).cloned().unwrap_or((Value::Null, 0));
            Ok(json!({"value": value, "version": version}))
        }
        "doc.set" => {
            if let Some(mut first) = state.before_set.take() {
                first(&mut state.docs);
            }
            let held = state.docs.get(&key).map_or(0, |(_, version)| *version);
            if params["version"].as_u64() != Some(held) {
                return Err(error("conflict", &format!("document {} is at version {held}", key.1)));
            }
            state.docs.insert(key, (params["value"].clone(), held + 1));
            Ok(json!({"version": held + 1}))
        }
        "events.subscribe" => Ok(json!({"channel": EVENTS, "seq": 0, "terminals": state.terminals})),
        "terminal.list" => Ok(json!({"terminals": state.terminals, "hidden_finished": 0, "machines": []})),
        "terminal.attach" => {
            state.next_channel += 1;
            Ok(json!({"channel": state.next_channel - 1, "terminal": params["terminal"]}))
        }
        _ => Err(
            json!({"code": -32601, "message": format!("no method {method}"), "data": {"kind": "method_not_found", "hint": "see hc schema"}}),
        ),
    }
}
