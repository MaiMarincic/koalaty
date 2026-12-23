//! The protocol between koalaty and a plugin's program: what the app sends,
//! what it answers, and the data in the shapes of the Herdr app's `herdr`
//! module (`spaces()`, `agents()`, `panes()`, `focused()`), so a program
//! written against one reads the other.

use super::host::{self, Event, Handle, Spec};
use super::{API, Ask, Place, Start};
use crate::actions::Job;
use crate::app::{App, urgency};
use crate::keys::Mode;
use crate::modal::{Field, Intent, Item, Modal, Picker};
use crate::state::{LOCAL, Space};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, Instant};
use unicode_width::UnicodeWidthChar;

/// How long a program has to answer `initialize`.
const STARTS_IN: Duration = Duration::from_secs(3);
/// How long a program has to answer a command.
const ANSWERS_IN: Duration = Duration::from_secs(10);
/// How long after the user turned to a plugin its program may open a dialog or a panel.
const ASKS_IN: Duration = Duration::from_secs(2);
/// The `run` calls of one program that are done in a second. More are refused.
const RUNS_PER_SECOND: usize = 5;
/// How often the data is compared with what the programs were last sent.
const COMPARE: Duration = Duration::from_millis(250);
/// The waits before a program that starts with koalaty is started again after it died.
const RETRY: [Duration; 3] = [Duration::from_secs(1), Duration::from_secs(5), Duration::from_secs(30)];
/// A program that ran this long had a good start: its next death counts as the first.
const SETTLED: Duration = Duration::from_secs(60);
/// The widest a segment gets, in columns.
const SEGMENT: usize = 48;
const MESSAGE: usize = 200;

pub const METHODS: [&str; 17] = [
    "spaces",
    "agents",
    "panes",
    "terminals",
    "focused",
    "machines",
    "theme",
    "subscribe",
    "notify",
    "segment.set",
    "run",
    "pick",
    "ask",
    "confirm",
    "panel.open",
    "panel.draw",
    "panel.close",
];
/// The most rows a plugin's picker takes, and the most fields its form does.
const ROWS: usize = 2000;
const FIELDS: usize = 8;
pub const TOPICS: [&str; 4] = ["spaces", "agents", "panes", "focused"];
pub const EVENTS: [&str; 1] = ["agent.status"];

/// JSON-RPC's codes for a method that is not there and for arguments that do not fit.
pub const NO_METHOD: i64 = -32601;
pub const BAD_PARAMS: i64 = -32602;
/// Any other refusal.
pub const REFUSED: i64 = -32000;

pub type Refusal = (i64, String);

pub fn refuse<T>(why: impl Into<String>) -> Result<T, Refusal> {
    Err((REFUSED, why.into()))
}

/// What koalaty waits to hear back from a program.
enum Waiting {
    Initialize,
    /// A command, by the title of its palette entry.
    Command(String),
}

/// A program that runs.
pub struct Running {
    handle: Handle,
    /// The plugin's fingerprint when it started. A plugin that changed starts anew.
    fingerprint: String,
    started: Instant,
    next_id: u64,
    waiting: HashMap<u64, (Waiting, Instant)>,
    subscribed: BTreeSet<String>,
    /// When the user last ran a command of it or answered a dialog of it, unless
    /// they pressed a key for something else since. A program may open a dialog
    /// only shortly after, so none appears out of nowhere.
    touched: Option<Instant>,
    /// The second its `run` calls are counted in, and how many it had.
    runs: (Instant, usize),
    /// When it last put a message in the bottom row. It gets one a second.
    said: Option<Instant>,
}

/// The kinds of dialog a program can open.
#[derive(Clone, Copy, PartialEq)]
enum Dialog {
    Pick,
    Ask,
    Confirm,
}

/// A dialog of a program that is open: who waits for its answer.
pub struct Asking {
    serial: u64,
    plugin: String,
    run: u64,
    /// The id of the program's request.
    id: Value,
    dialog: Dialog,
}

/// A program that died and is to be started again.
pub struct Retry {
    deaths: usize,
    /// None once it died too often: it stays off until the plugins are loaded again.
    at: Option<Instant>,
}

/// A segment's text and the name of its colour.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub plugin: String,
    pub id: String,
    pub place: Place,
    pub text: String,
    pub color: String,
}

/// What the programs are and what they put on screen.
pub struct Live {
    procs: HashMap<String, Running>,
    retries: HashMap<String, Retry>,
    runs: u64,
    pub segments: Vec<Shown>,
    /// Each topic as the subscribed programs last got it.
    sent: HashMap<&'static str, Value>,
    /// Each agent's status as the events last told it. None before the first look.
    statuses: Option<HashMap<String, &'static str>>,
    compared: Instant,
    asking: Option<Asking>,
    serials: u64,
    /// The panel a program has open.
    pub panel: Option<super::panel::Panel>,
}

impl Default for Live {
    fn default() -> Live {
        Live {
            procs: HashMap::new(),
            retries: HashMap::new(),
            runs: 0,
            segments: Vec::new(),
            sent: HashMap::new(),
            statuses: None,
            compared: Instant::now(),
            asking: None,
            serials: 0,
            panel: None,
        }
    }
}

impl Live {
    /// The run of a plugin's program, when it runs.
    pub fn run_of(&self, plugin: &str) -> Option<u64> {
        self.procs.get(plugin).map(|p| p.handle.run)
    }
}

/// Text of a program as it may be drawn: no control characters, and no wider than `columns`.
pub fn clean(text: &str, columns: usize) -> String {
    let mut out = String::new();
    let mut width = 0;
    for c in text.chars().map(|c| if c == '\t' || c == '\n' { ' ' } else { c }).filter(|c| !c.is_control()) {
        width += c.width().unwrap_or(0);
        if width > columns {
            break;
        }
        out.push(c);
    }
    out
}

fn message(method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "method": method, "params": params})
}

impl App {
    // ---- the data, in Herdr's shapes ----

    /// `TabInfo` of the Herdr app's `herdr.d.ts`, with `label`: the name koalaty shows.
    fn tab_value(&self, space: &Space, index: usize) -> Value {
        let tab = &space.tabs[index];
        let panes = tab.layout.panes();
        let status = panes.iter().filter_map(|p| self.term_of_pane(p)?.shown()).max_by_key(|s| urgency(Some(s)));
        json!({
            "id": tab.id,
            "index": index + 1,
            "name": if tab.name.is_empty() { (index + 1).to_string() } else { tab.name.clone() },
            "named": !tab.name.is_empty(),
            "label": self.tab_name(space, index),
            "active": index == space.active_tab,
            "status": status,
            "panes": panes.len(),
            "zoomed": tab.zoom,
        })
    }

    /// `spaces()`: every space in the sidebar's order, as `SpaceInfo`.
    pub(crate) fn spaces_value(&self) -> Value {
        let active = self.state.active_space.as_deref();
        let spaces = self.state.ordered_spaces().into_iter().enumerate().map(|(index, space)| {
            json!({
                "id": space.id,
                "index": index + 1,
                "name": self.space_name(space),
                "named": !space.name.is_empty(),
                "folder": space.path,
                "machine": Some(&space.machine).filter(|m| *m != LOCAL),
                "branch": self.git.get(&space.id).map(|git| git.branch.as_str()).filter(|b| !b.is_empty()),
                "active": active == Some(space.id.as_str()),
                "status": self.space_status(&space.id),
                "tabs": (0..space.tabs.len()).map(|tab| self.tab_value(space, tab)).collect::<Vec<_>>(),
            })
        });
        Value::Array(spaces.collect())
    }

    /// `agents()`: every agent with a pane, as `AgentInfo`.
    pub(crate) fn agents_value(&self) -> Value {
        let focus = self.focus();
        let agents = self.agents().into_iter().filter_map(|agent| {
            let (space, tab) = self.state.find_pane(&agent.pane)?;
            let term = self.term_of_pane(&agent.pane)?;
            let program = json!({
                "key": agent.program, "name": agent.program, "icon": null, "tint": false,
                "tile": null, "color": null, "shell": false, "agent": true,
            });
            Some(json!({
                "address": agent.address,
                "pane": agent.pane,
                "space": agent.space_id,
                "space_name": agent.space,
                "tab": space.tabs[tab].id,
                "tab_index": tab + 1,
                "tab_name": if space.tabs[tab].name.is_empty() { (tab + 1).to_string() } else { space.tabs[tab].name.clone() },
                "status": agent.status,
                "since": agent.since_ms,
                "app": Some(&term.app).filter(|app| !app.is_empty()),
                "program": program,
                "title": term.title,
                "pane_name": null,
                "pinned": agent.pinned,
                "focused": focus == Some(agent.pane.as_str()),
                "machine": Some(&agent.machine).filter(|m| *m != LOCAL),
            }))
        });
        Value::Array(agents.collect())
    }

    /// `panes()`: every pane of every tab, as `PaneInfo`.
    pub(crate) fn panes_value(&self) -> Value {
        let focus = self.focus();
        let mut panes = Vec::new();
        for space in self.state.ordered_spaces() {
            for tab in &space.tabs {
                for (pane, address) in tab.layout.terminals() {
                    let term = self.terms.iter().find(|t| t.address == address);
                    let cwd =
                        term.map(|t| t.running.clone().unwrap_or_else(|| t.cwd.clone())).filter(|cwd| !cwd.is_empty());
                    panes.push(json!({
                        "pane": pane,
                        "terminal": address,
                        "tab": tab.id,
                        "space": space.id,
                        "title": term.map_or("", |t| t.title.as_str()),
                        "name": null,
                        "cwd": cwd,
                        "branch": null,
                        "status": term.and_then(|t| t.shown()),
                        "app": term.map(|t| t.app.as_str()).filter(|app| !app.is_empty()),
                        "program": term.map(|t| json!({"key": t.label(), "name": t.label(), "shell": t.label() == "shell", "agent": t.status.is_some()})),
                        "focused": focus == Some(pane) && self.state.active_space.as_deref() == Some(space.id.as_str()),
                        "zoomed": tab.zoom && tab.focus == pane,
                        "movable": false,
                        "program_background": null,
                    }));
                }
            }
        }
        Value::Array(panes)
    }

    /// `focused()`: where the keyboard is, with koalaty's `mode`. Null with no space.
    pub(crate) fn focused_value(&self) -> Value {
        let Some(space) = self.state.active() else {
            return Value::Null;
        };
        let tab = space.tab();
        let pane = tab.map(|t| t.focus.as_str()).filter(|p| !p.is_empty());
        let term = pane.and_then(|p| self.term_of_pane(p));
        json!({
            "space": space.id,
            "tab": tab.map(|t| t.id.as_str()),
            "pane": pane,
            "terminal": term.map(|t| t.address.as_str()),
            "shown": null,
            "agent": term.filter(|t| t.status.is_some()).map(|t| t.address.as_str()),
            "cwd": term.map(|t| t.running.clone().unwrap_or_else(|| t.cwd.clone())).filter(|cwd| !cwd.is_empty()).or_else(|| Some(space.path.clone())),
            "machine": Some(&space.machine).filter(|m| *m != LOCAL),
            "mode": match self.mode {
                Mode::Normal => "normal",
                Mode::Input => "input",
                Mode::Visual => "visual",
                Mode::Overlay => "overlay",
            },
        })
    }

    fn machines_value(&self) -> Value {
        let mut machines = vec![json!({"name": null, "layout": "ready"})];
        for machine in &self.machines {
            let layout = if self.machine_online(&machine.name) { "ready" } else { "unavailable" };
            machines.push(json!({"name": machine.name, "layout": layout}));
        }
        Value::Array(machines)
    }

    fn topic_value(&self, topic: &str) -> Option<Value> {
        Some(match topic {
            "spaces" => self.spaces_value(),
            "agents" => self.agents_value(),
            "panes" => self.panes_value(),
            "focused" => self.focused_value(),
            _ => return None,
        })
    }

    // ---- programs ----

    /// Starts a plugin's program and greets it, unless it runs already. Says why when it cannot start.
    ///
    /// The folder is read again first. What starts is what the user allowed, or nothing.
    pub(crate) fn start_plugin(&mut self, name: &str) -> Result<(), String> {
        if self.plugins.live.procs.contains_key(name) {
            return Ok(());
        }
        let Some(plugin) = self.plugins.get(name) else {
            return Err("it is not there".into());
        };
        let program = match super::startable(plugin, &self.plugins.trust) {
            Ok(program) => program,
            Err(why) => {
                // The next look reads the folders again, and the plugin then waits for its review.
                self.plugins.look_again();
                return Err(why);
            }
        };
        let spec = Spec {
            plugin: name.to_string(),
            dir: plugin.dir.clone(),
            program,
            log: Some(host::log_dir().join(format!("{name}.log"))),
        };
        let (dir, fingerprint) = (plugin.dir.clone(), plugin.fingerprint.clone());
        self.plugins.live.runs += 1;
        let jobs = self.jobs_tx.clone();
        let handle = host::start(spec, self.plugins.live.runs, move |event| {
            let _ = jobs.send(Job::Plugin(event));
        });
        let running = Running {
            handle,
            fingerprint,
            started: Instant::now(),
            next_id: 1,
            waiting: HashMap::new(),
            subscribed: BTreeSet::new(),
            touched: None,
            runs: (Instant::now(), 0),
            said: None,
        };
        self.plugins.live.procs.insert(name.to_string(), running);
        let hello = json!({
            "api": API.end(),
            "koalaty": env!("CARGO_PKG_VERSION"),
            "plugin": {"name": name, "dir": dir},
            "methods": METHODS,
            "commands": super::commands::HERDR.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
            "topics": TOPICS,
            "events": EVENTS,
        });
        self.call_plugin(name, "initialize", hello, Waiting::Initialize, STARTS_IN);
        Ok(())
    }

    /// A key was pressed. Unless it went to a plugin's dialog or panel, the user
    /// has turned to something else, and no program may put a dialog over that.
    pub(crate) fn plugins_saw_key(&mut self) {
        let live = &self.plugins.live;
        if live.procs.is_empty() {
            return;
        }
        let for_a_plugin = match self.modal.is_some() {
            true => self.open_dialog().is_some(),
            false => live.panel.is_some(),
        };
        if !for_a_plugin {
            self.plugins.live.procs.values_mut().for_each(|running| running.touched = None);
        }
    }

    /// Sends a program a notification.
    pub(crate) fn notify_plugin(&mut self, name: &str, method: &str, params: Value) {
        self.tell_plugin(name, message(method, params));
    }

    /// Notes that the user just did something with a plugin: for a while it may open a dialog.
    pub(crate) fn plugin_touched(&mut self, name: &str) {
        if let Some(running) = self.plugins.live.procs.get_mut(name) {
            running.touched = Some(Instant::now());
        }
    }

    /// Hands a program a line. One that takes no more lines is ended.
    fn tell_plugin(&mut self, name: &str, value: Value) {
        if let Some(running) = self.plugins.live.procs.get(name)
            && !running.handle.send(&value)
        {
            running.handle.kill("it does not read what koalaty sends");
        }
    }

    fn call_plugin(&mut self, name: &str, method: &str, params: Value, waiting: Waiting, within: Duration) {
        let Some(running) = self.plugins.live.procs.get_mut(name) else {
            return;
        };
        let id = running.next_id;
        running.next_id += 1;
        running.waiting.insert(id, (waiting, Instant::now() + within));
        self.tell_plugin(name, json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
    }

    /// Sends a plugin's own command to its program, which is started for it when it does not run.
    pub(crate) fn plugin_command(&mut self, plugin: &str, command: &str, title: &str) -> Result<(), String> {
        if self.plugins.live.retries.get(plugin).is_some_and(|retry| retry.at.is_none()) {
            self.plugins.live.retries.remove(plugin);
        }
        self.start_plugin(plugin)?;
        if let Some(running) = self.plugins.live.procs.get_mut(plugin) {
            running.touched = Some(Instant::now());
        }
        let params = json!({"name": command, "args": {}, "context": self.focused_value()});
        self.call_plugin(plugin, "command", params, Waiting::Command(title.to_string()), ANSWERS_IN);
        Ok(())
    }

    /// Ends the programs of plugins that are gone or changed, and starts the ones that start with koalaty.
    pub(crate) fn sync_plugin_programs(&mut self) {
        let wanted: HashMap<String, (String, bool)> = self
            .plugins
            .loaded()
            .filter_map(|(plugin, manifest)| {
                let process = manifest.process.as_ref()?;
                Some((plugin.name.clone(), (plugin.fingerprint.clone(), process.start == Start::Startup)))
            })
            .collect();
        let stale = |(name, running): (&String, &Running)| {
            wanted.get(name).is_none_or(|(fingerprint, _)| *fingerprint != running.fingerprint).then(|| name.clone())
        };
        let stale: Vec<String> = self.plugins.live.procs.iter().filter_map(stale).collect();
        for name in stale {
            // It is asked to end and forgotten at once, so its next version can start.
            if let Some(running) = self.plugins.live.procs.remove(&name) {
                running.handle.shutdown();
            }
        }
        // A new load is a new chance for a program that died too often.
        self.plugins.live.retries.clear();
        let declared = |shown: &Shown| {
            let manifest = self.plugins.loaded().find(|(p, _)| p.name == shown.plugin).map(|(_, m)| m);
            manifest.is_some_and(|m| m.segments.iter().any(|s| s.id == shown.id))
        };
        let kept: Vec<Shown> = self.plugins.live.segments.iter().filter(|shown| declared(shown)).cloned().collect();
        self.plugins.live.segments = kept;
        for (name, (_, startup)) in wanted {
            if startup && !self.plugins.live.procs.contains_key(&name) {
                let _ = self.start_plugin(&name);
            }
        }
    }

    /// Asks every program to end and waits, briefly, until they are gone. For when koalaty quits.
    pub async fn stop_plugins(&mut self) {
        let procs: Vec<Running> = self.plugins.live.procs.drain().map(|(_, running)| running).collect();
        if procs.is_empty() {
            return;
        }
        procs.iter().for_each(|running| running.handle.shutdown());
        let gone = async {
            for running in procs {
                running.handle.gone().await;
            }
        };
        let _ = tokio::time::timeout(host::GRACE + Duration::from_millis(250), gone).await;
    }

    /// What the programs need each tick: the deadlines, the restarts, and news of what changed.
    pub(crate) fn pulse_plugins(&mut self) {
        self.pulse_panel();
        if self.plugins.live.procs.is_empty() && self.plugins.live.retries.is_empty() {
            return;
        }
        // A dialog of a program that closed without an answer: escape, or another dialog took its place.
        if let Some(serial) = self.plugins.live.asking.as_ref().map(|asking| asking.serial)
            && self.open_dialog() != Some(serial)
        {
            self.answer_plugin_dialog(serial, None);
        }
        let live = &mut self.plugins.live;
        let now = Instant::now();
        let mut late = Vec::new();
        for (name, running) in &mut live.procs {
            let over: Vec<u64> =
                running.waiting.iter().filter(|(_, (_, until))| *until <= now).map(|(id, _)| *id).collect();
            for id in over {
                match running.waiting.remove(&id) {
                    Some((Waiting::Initialize, _)) => running.handle.kill("it did not answer `initialize`"),
                    Some((Waiting::Command(title), _)) => late.push(format!("plugin {name}: {title} got no answer")),
                    None => {}
                }
            }
        }
        let due: Vec<String> = live
            .retries
            .iter()
            .filter(|(_, retry)| retry.at.is_some_and(|at| at <= now))
            .map(|(name, _)| name.clone())
            .collect();
        for text in late {
            self.say(text);
        }
        for name in due {
            if let Some(retry) = self.plugins.live.retries.get_mut(&name) {
                retry.at = None;
            }
            // One that changed on disk meanwhile does not start: the next look puts it up for review.
            let _ = self.start_plugin(&name);
        }
        if self.plugins.live.compared.elapsed() >= COMPARE {
            self.plugins.live.compared = now;
            self.tell_changes();
        }
    }

    /// Sends each topic that changed to the programs that subscribed to it, and each agent's new status as an event.
    fn tell_changes(&mut self) {
        for topic in TOPICS {
            let readers: Vec<String> = self
                .plugins
                .live
                .procs
                .iter()
                .filter(|(_, running)| running.subscribed.contains(topic))
                .map(|(name, _)| name.clone())
                .collect();
            if readers.is_empty() {
                self.plugins.live.sent.remove(topic);
                continue;
            }
            let Some(value) = self.topic_value(topic) else { continue };
            if self.plugins.live.sent.get(topic) == Some(&value) {
                continue;
            }
            for name in readers {
                self.tell_plugin(&name, message("changed", json!({"topic": topic, "value": value})));
            }
            self.plugins.live.sent.insert(topic, value);
        }
        let hears = |name: &String| {
            let manifest = self.plugins.loaded().find(|(p, _)| p.name == *name).map(|(_, m)| m);
            manifest.and_then(|m| m.process.as_ref()).is_some_and(|p| p.events.iter().any(|e| e == "agent.status"))
        };
        let listeners: Vec<String> = self.plugins.live.procs.keys().filter(|name| hears(name)).cloned().collect();
        if listeners.is_empty() {
            self.plugins.live.statuses = None;
            return;
        }
        let now: HashMap<String, &'static str> =
            self.terms.iter().filter_map(|t| Some((t.address.clone(), t.shown()?))).collect();
        // The first look only notes where things stand.
        if let Some(before) = &self.plugins.live.statuses {
            let agents = self.agents_value();
            let changed = now.iter().filter(|(address, status)| before.get(*address) != Some(*status));
            let events: Vec<Value> = changed
                .map(|(address, status)| {
                    let agent = agents.as_array().into_iter().flatten().find(|a| a["address"] == address.as_str());
                    json!({"type": "agent.status", "address": address, "status": status, "previous": before.get(address), "agent": agent})
                })
                .collect();
            for event in events {
                for name in &listeners {
                    self.tell_plugin(name, message("event", event.clone()));
                }
            }
        }
        self.plugins.live.statuses = Some(now);
    }

    // ---- what a program sends ----

    pub async fn on_plugin(&mut self, event: Event) {
        match event {
            Event::Exited { plugin, run, why } => self.on_plugin_gone(&plugin, run, &why),
            Event::Message { plugin, run, value, permit } => {
                if self.plugins.live.run_of(&plugin) != Some(run) {
                    return;
                }
                let id = value.get("id").filter(|id| !id.is_null()).cloned();
                match (value["method"].as_str(), id) {
                    (Some(method), Some(id)) => {
                        let answer = match self.plugin_request(&plugin, method, &value["params"], Some(&id)).await {
                            Ok(None) => return,
                            Ok(Some(result)) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                            Err((code, text)) => {
                                json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": text}})
                            }
                        };
                        self.tell_plugin(&plugin, answer);
                    }
                    (Some(method), None) => {
                        // A notification has nowhere to send an error to. The log has it.
                        let _ = self.plugin_request(&plugin, method, &value["params"], None).await;
                    }
                    (None, Some(id)) => self.on_plugin_answer(&plugin, id.as_u64(), &value),
                    (None, None) => {}
                }
                drop(permit);
            }
        }
    }

    fn on_plugin_gone(&mut self, plugin: &str, run: u64, why: &str) {
        let Some(running) = self.plugins.live.procs.get(plugin).filter(|running| running.handle.run == run) else {
            return;
        };
        let ran = running.started.elapsed();
        self.plugins.live.procs.remove(plugin);
        self.plugins.live.segments.retain(|shown| shown.plugin != plugin);
        // Its dialog has nobody to answer to.
        if let Some(asking) = self.plugins.live.asking.take_if(|asking| asking.plugin == plugin && asking.run == run)
            && self.open_dialog() == Some(asking.serial)
        {
            self.modal = None;
        }
        self.dirty = true;
        if why == "stopped" {
            return;
        }
        let startup = self
            .plugins
            .loaded()
            .any(|(p, m)| p.name == plugin && m.process.as_ref().is_some_and(|p| p.start == Start::Startup));
        let mut note = format!("plugin {plugin} stopped: {why}");
        if startup {
            let retry = self.plugins.live.retries.entry(plugin.to_string()).or_insert(Retry { deaths: 0, at: None });
            if ran >= SETTLED {
                retry.deaths = 0;
            }
            retry.at = RETRY.get(retry.deaths).map(|wait| Instant::now() + *wait);
            retry.deaths += 1;
            if retry.at.is_none() {
                note.push_str(". It stays off until the plugins are reloaded");
            }
        }
        self.say(note);
    }

    /// The answer to something koalaty asked a program.
    fn on_plugin_answer(&mut self, plugin: &str, id: Option<u64>, value: &Value) {
        let Some(running) = self.plugins.live.procs.get_mut(plugin) else {
            return;
        };
        let Some((waiting, _)) = id.and_then(|id| running.waiting.remove(&id)) else {
            return;
        };
        let error = value
            .get("error")
            .filter(|e| !e.is_null())
            .map(|e| clean(e["message"].as_str().unwrap_or("it failed"), MESSAGE));
        match (waiting, error) {
            (Waiting::Initialize, Some(error)) => running.handle.kill(&format!("it refused to start: {error}")),
            (Waiting::Initialize, None) => {
                let api = value["result"]["api"].as_u64().and_then(|api| u32::try_from(api).ok());
                if api.is_none_or(|api| !API.contains(&api)) {
                    running.handle.kill("it speaks another api than this koalaty");
                }
            }
            (Waiting::Command(title), Some(error)) => self.say(format!("{title}: {error}")),
            (Waiting::Command(_), None) => {}
        }
    }

    /// Does what a program asks. None when the answer comes later.
    async fn plugin_request(
        &mut self,
        plugin: &str,
        method: &str,
        params: &Value,
        id: Option<&Value>,
    ) -> Result<Option<Value>, Refusal> {
        let text = |key: &str| params[key].as_str().unwrap_or("");
        Ok(Some(match method {
            "spaces" => self.spaces_value(),
            "agents" => self.agents_value(),
            "panes" => self.panes_value(),
            "focused" => self.focused_value(),
            "machines" => self.machines_value(),
            "theme" => crate::ui::theme()
                .into_iter()
                .map(|(name, hex)| (name.to_string(), Value::String(hex)))
                .collect::<serde_json::Map<_, _>>()
                .into(),
            // From what koalaty already holds: a program's question never waits for the core.
            "terminals" => {
                let terminal = |t: &crate::app::TermInfo| json!({"address": t.address, "title": t.title, "cwd": t.cwd, "program": t.label(), "status": t.shown(), "pane": self.state.pane_of(&t.address)});
                Value::Array(self.terms.iter().map(terminal).collect())
            }
            "subscribe" => {
                let topics: Vec<&str> =
                    params["topics"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                if let Some(unknown) = topics.iter().find(|topic| !TOPICS.contains(topic)) {
                    return Err((BAD_PARAMS, format!("no topic {unknown:?}: there are {}", TOPICS.join(", "))));
                }
                let now: serde_json::Map<String, Value> =
                    topics.iter().filter_map(|topic| Some((topic.to_string(), self.topic_value(topic)?))).collect();
                if let Some(running) = self.plugins.live.procs.get_mut(plugin) {
                    running.subscribed.extend(topics.iter().map(|topic| topic.to_string()));
                }
                Value::Object(now)
            }
            "notify" => {
                let (title, body) = (clean(text("title"), MESSAGE), clean(text("body"), MESSAGE));
                let both = if title.is_empty() || body.is_empty() {
                    format!("{title}{body}")
                } else {
                    format!("{title}: {body}")
                };
                let running = self.plugins.live.procs.get_mut(plugin);
                let quiet = running
                    .as_ref()
                    .is_none_or(|running| running.said.is_none_or(|at| at.elapsed() >= Duration::from_secs(1)));
                if !both.is_empty() && quiet {
                    if let Some(running) = running {
                        running.said = Some(Instant::now());
                    }
                    self.say(both);
                }
                Value::Null
            }
            "segment.set" => {
                let id = text("id");
                let manifest = self.plugins.loaded().find(|(p, _)| p.name == plugin).map(|(_, m)| m);
                let Some(place) = manifest.and_then(|m| m.segments.iter().find(|s| s.id == id)).map(|s| s.place) else {
                    return Err((BAD_PARAMS, format!("the manifest has no segment {id:?}")));
                };
                let shown = Shown {
                    plugin: plugin.to_string(),
                    id: id.to_string(),
                    place,
                    text: clean(text("text"), SEGMENT),
                    color: text("color").to_string(),
                };
                let segments = &mut self.plugins.live.segments;
                match segments.iter_mut().find(|known| known.plugin == plugin && known.id == id) {
                    Some(known) => *known = shown,
                    None => segments.push(shown),
                }
                self.dirty = true;
                Value::Null
            }
            "run" => {
                let Some(command) = params["command"].as_str() else {
                    return Err((BAD_PARAMS, "run needs a command".into()));
                };
                let none = json!({});
                let args = if params["args"].is_null() { &none } else { &params["args"] };
                // A command that opens a dialog is held to the rule for dialogs.
                if command.starts_with("koalaty.") || command.starts_with("app.") {
                    self.plugin_may_ask(plugin)?;
                }
                // A command works through the core as a key of the user does, so a program gets few of them.
                if let Some(running) = self.plugins.live.procs.get_mut(plugin) {
                    if running.runs.0.elapsed() >= Duration::from_secs(1) {
                        running.runs = (Instant::now(), 0);
                    }
                    running.runs.1 += 1;
                    if running.runs.1 > RUNS_PER_SECOND {
                        return refuse(format!("more than {RUNS_PER_SECOND} run calls in a second"));
                    }
                }
                Box::pin(self.run_named(command, args)).await?
            }
            "panel.open" => self.open_panel(plugin, params)?,
            "panel.draw" => self.draw_panel(plugin, params)?,
            "panel.close" => self.close_panel(plugin, params)?,
            "pick" | "ask" | "confirm" => {
                self.open_plugin_dialog(plugin, method, params, id)?;
                return Ok(None);
            }
            _ => return Err((NO_METHOD, format!("no method {method:?}"))),
        }))
    }

    /// The number of the plugin dialog that is open, if the open dialog is one.
    fn open_dialog(&self) -> Option<u64> {
        let intent = match self.modal.as_ref()? {
            Modal::Form(form) => &form.intent,
            Modal::Picker(picker) => &picker.intent,
            Modal::Confirm { intent, .. } | Modal::Capture { intent, .. } => intent,
        };
        match intent {
            Intent::Plugin(Ask::Reply { serial }) => Some(*serial),
            _ => None,
        }
    }

    /// Whether a program may put something over the screen now: the user
    /// just ran a command of it or answered it, and nothing else is in the way.
    pub(crate) fn plugin_may_ask(&self, plugin: &str) -> Result<(), Refusal> {
        let recent = self
            .plugins
            .live
            .procs
            .get(plugin)
            .and_then(|running| running.touched)
            .is_some_and(|at| at.elapsed() < ASKS_IN);
        if !recent {
            return refuse("a dialog opens only as the answer to a command of the plugin");
        }
        let others_panel = self.plugins.live.panel.as_ref().is_some_and(|open| open.plugin() != plugin);
        if self.modal.is_some() || self.plugins.live.asking.is_some() || self.mode == Mode::Overlay || others_panel {
            return refuse("another dialog or an overlay is open");
        }
        Ok(())
    }

    /// Opens the picker, form or question a program asked for. Its answer goes out when the dialog closes.
    fn open_plugin_dialog(
        &mut self,
        plugin: &str,
        method: &str,
        params: &Value,
        id: Option<&Value>,
    ) -> Result<(), Refusal> {
        self.plugin_may_ask(plugin)?;
        let Some(id) = id.cloned() else {
            return refuse("a dialog needs a request with an id");
        };
        let text = |value: &Value, key: &str, columns: usize| clean(value[key].as_str().unwrap_or(""), columns);
        let title = match text(params, "title", 60) {
            title if title.is_empty() => plugin.to_string(),
            title => title,
        };
        let serial = self.plugins.live.serials + 1;
        let intent = Intent::Plugin(Ask::Reply { serial });
        let (dialog, modal) = match method {
            "pick" => {
                let rows = params["items"].as_array().map(Vec::as_slice).unwrap_or_default();
                if rows.is_empty() || rows.len() > ROWS {
                    return Err((BAD_PARAMS, format!("pick takes 1 to {ROWS} items")));
                }
                let items = rows.iter().map(|row| match row.as_str() {
                    Some(label) => Item::new(clean(label, MESSAGE), label),
                    None => {
                        let label = text(row, "label", MESSAGE);
                        Item {
                            value: row["value"].as_str().map_or_else(|| label.clone(), String::from),
                            detail: text(row, "detail", MESSAGE),
                            hint: text(row, "hint", 40),
                            dot: row["dot"].as_str().map(String::from),
                            label,
                            code: String::new(),
                        }
                    }
                });
                let mut picker = Picker::new(&title, items.collect(), intent);
                let placeholder = text(params, "placeholder", 60);
                if !placeholder.is_empty() {
                    picker.filter.hint = placeholder;
                }
                (Dialog::Pick, Modal::Picker(picker))
            }
            "ask" => {
                let fields = params["fields"].as_array().map(Vec::as_slice).unwrap_or_default();
                if fields.is_empty() || fields.len() > FIELDS {
                    return Err((BAD_PARAMS, format!("ask takes 1 to {FIELDS} fields")));
                }
                let fields = fields
                    .iter()
                    .map(|f| Field::new(&text(f, "label", 24), &text(f, "value", 4096), &text(f, "hint", 60)));
                (Dialog::Ask, Modal::form(&title, fields.collect(), intent))
            }
            _ => {
                let question = text(params, "question", 400);
                if question.is_empty() {
                    return Err((BAD_PARAMS, "confirm needs a question".into()));
                }
                (Dialog::Confirm, Modal::Confirm { question, intent })
            }
        };
        let Some(run) = self.plugins.live.run_of(plugin) else {
            return refuse("the program is gone");
        };
        self.plugins.live.serials = serial;
        self.plugins.live.asking = Some(Asking { serial, plugin: plugin.to_string(), run, id, dialog });
        self.modal = Some(modal);
        self.suggest();
        self.dirty = true;
        Ok(())
    }

    /// Sends a program the answer of its dialog: the values, or none when it was closed without one.
    pub(crate) fn answer_plugin_dialog(&mut self, serial: u64, values: Option<Vec<String>>) {
        let Some(asking) = self.plugins.live.asking.take_if(|asking| asking.serial == serial) else {
            return;
        };
        if self.plugins.live.run_of(&asking.plugin) != Some(asking.run) {
            return;
        }
        let result = match (asking.dialog, values) {
            (Dialog::Confirm, values) => json!(values.is_some()),
            (_, None) => Value::Null,
            (Dialog::Pick, Some(values)) => json!(values.first()),
            (Dialog::Ask, Some(values)) => json!(values),
        };
        if let Some(running) = self.plugins.live.procs.get_mut(&asking.plugin) {
            running.touched = Some(Instant::now());
        }
        self.tell_plugin(&asking.plugin, json!({"jsonrpc": "2.0", "id": asking.id, "result": result}));
    }
}

/// The segments of a place that have text, in the order their plugins and manifests list them.
pub fn segments(app: &App, place: Place) -> Vec<(String, ratatui::style::Color)> {
    let live = &app.plugins.live;
    if live.segments.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (plugin, manifest) in app.plugins.loaded() {
        for segment in manifest.segments.iter().filter(|s| s.place == place) {
            let shown = live
                .segments
                .iter()
                .find(|shown| shown.plugin == plugin.name && shown.id == segment.id && !shown.text.is_empty());
            if let Some(shown) = shown {
                out.push((shown.text.clone(), crate::ui::theme_color(&shown.color)));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
