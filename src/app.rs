//! The app: state, the event loop that joins keys, program output, core
//! events and finished jobs, and the terminals behind the visible panes.

use crate::actions::Job;
use crate::config::{Config, NVIM, Problem};
use crate::core::{Core, Incoming};
use crate::info::{self, GitInfo};
use crate::keys::{self, Mode};
use crate::modal::Modal;
use crate::nav::History;
use crate::shared::{self, Document, PINNED_LABEL, SEEN_LABEL};
use crate::state::{FRAME_MIN, LOCAL, Space, State, fresh_id, qualify};
use crate::ui;
use crate::visual::Visual;
use crate::vt::{CursorShape, RenderState, Terminal};
use anyhow::{Result, bail};
use crossterm::cursor::SetCursorStyle;
use crossterm::event::{Event, EventStream, KeyEventKind};
use futures_util::StreamExt;
use ratatui::DefaultTerminal;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Notify, mpsc};

/// The label that marks an overlay's terminal as koalaty's. Its `role` label names the overlay.
pub const LABEL: (&str, &str) = ("app", "koalaty");
/// Scrollback lines the core replays when attaching.
const HISTORY: usize = 5000;
const SCROLLBACK_BYTES: usize = 32 << 20;
/// How long a program may hold the screen with synchronized output (mode 2026).
const HOLD: Duration = Duration::from_millis(150);
const MESSAGE: Duration = Duration::from_secs(6);
/// How long after an enter an agent that starts to work counts as answering it.
const SUBMIT: Duration = Duration::from_secs(3);
const MACHINES_EVERY: Duration = Duration::from_secs(5);
/// Core messages handled between two frames, so a flood of output still draws.
const BATCH: usize = 64;
/// Narrowest main area the sidebar leaves; below it the sidebar hides.
const MAIN_MIN: u16 = 40;

/// A live core terminal.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TermInfo {
    pub address: String,
    /// The folder it started in.
    pub cwd: String,
    pub labels: BTreeMap<String, String>,
    pub name: String,
    pub title: String,
    /// The program's last OSC 7501 state: idle, working, done, blocked or error.
    pub status: Option<String>,
    /// The program name its status report gave, such as `claude-code`.
    pub app: String,
    pub foreground: Option<String>,
    /// The core's counter: it goes up each time the terminal stops working.
    pub turn: u64,
    /// When its status last changed, in milliseconds since 1970.
    pub since_ms: Option<u64>,
    /// The folder of the program in the foreground, when the core knows it.
    pub running: Option<String>,
    /// The process the terminal started.
    pub pid: Option<u64>,
    /// The pane that shows it, from the layout.
    pub pane: Option<String>,
    /// The space of that pane, or the one an overlay belongs to.
    pub space: Option<String>,
    /// The overlay it is, such as `nvim`.
    pub role: Option<String>,
}

/// A terminal's labels from a core record or a `labels` event.
fn labels_of(labels: &Value) -> BTreeMap<String, String> {
    let pairs = labels.as_object().into_iter().flatten();
    pairs.filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_string()))).collect()
}

impl TermInfo {
    /// A live terminal, from a core `Terminal` record.
    pub fn from_record(record: &Value) -> Option<TermInfo> {
        let labels = labels_of(&record["labels"]);
        let ours = labels.get(LABEL.0).map(String::as_str) == Some(LABEL.1);
        let live = record["state"].as_str() == Some("live");
        let address = record["address"].as_str()?;
        let text = |v: &Value| v.as_str().filter(|s| !s.is_empty()).map(String::from);
        let label = |key: &str| labels.get(key).filter(|value| ours && !value.is_empty()).cloned();
        let role = label("role");
        let space = label("space").filter(|_| role.is_some());
        live.then(|| TermInfo {
            address: address.to_string(),
            cwd: record["cwd"].as_str().unwrap_or("").to_string(),
            name: record["name"].as_str().unwrap_or("").to_string(),
            title: record["title"].as_str().unwrap_or("").to_string(),
            status: text(&record["status"]["state"]),
            app: record["status"]["app"].as_str().unwrap_or("").to_string(),
            foreground: text(&record["foreground"]["name"]),
            turn: record["turn"].as_u64().unwrap_or(0),
            since_ms: record["status_ms"].as_u64().filter(|ms| *ms > 0),
            running: text(&record["foreground"]["cwd"]),
            pid: record["pid"].as_u64(),
            pane: None,
            space,
            role,
            labels,
        })
    }

    pub fn label_value(&self, key: &str) -> &str {
        self.labels.get(key).map_or("", String::as_str)
    }

    pub fn label(&self) -> &str {
        [self.name.as_str(), self.foreground.as_deref().unwrap_or("")]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or("shell")
    }

    /// The last turn a person looked at, on any Herdr client.
    pub fn seen(&self) -> Option<u64> {
        self.labels.get(SEEN_LABEL)?.parse().ok()
    }

    pub fn pinned(&self) -> bool {
        !self.label_value(PINNED_LABEL).is_empty()
    }

    /// What to show for an agent, as every Herdr client does: `working`,
    /// `blocked` (it needs you), `done` (it finished and nobody looked yet)
    /// or `idle`. None for a terminal that reports no status.
    pub fn shown(&self) -> Option<&'static str> {
        Some(match self.status.as_deref()? {
            "working" => "working",
            "blocked" | "error" => "blocked",
            word => match self.seen() {
                Some(seen) if self.turn > seen => "done",
                Some(_) => "idle",
                // No client has said what it saw: the program's own word counts.
                None if word == "done" => "done",
                None => "idle",
            },
        })
    }

    /// What the agent in it is called, as the Herdr app calls it: `Claude
    /// Code` for a report from `claude-code`. Without a report that names
    /// it, what the program in the foreground is called. A name someone gave
    /// the terminal is never taken for a program's.
    pub fn agent(&self) -> &str {
        match (self.app.as_str(), self.name.as_str()) {
            ("", "") => crate::agents::name(self.label()),
            ("", _) => self.label(),
            (app, _) => crate::agents::name(app),
        }
    }

    /// What it runs, in a word: its name if it was given one, else its
    /// agent when it reports a status, else the program in the foreground.
    pub fn program(&self) -> &str {
        if self.name.is_empty() && self.status.is_some() { self.agent() } else { self.label() }
    }

    /// What tells which icon its agent gets: the `app` it reported, else
    /// the program in the foreground. Never a name someone gave it.
    pub fn agent_id(&self) -> &str {
        if self.app.is_empty() { self.foreground.as_deref().unwrap_or("") } else { &self.app }
    }

    /// Whether this terminal runs `agent`, by its status report, program or title.
    pub fn runs(&self, agent: &str) -> bool {
        crate::agents::runs(agent, &self.app, self.foreground.as_deref().unwrap_or(""), &self.title)
    }
}

/// Milliseconds since 1970.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// An agent as the sidebar and the agents panel list it.
#[derive(Clone, Debug, PartialEq)]
pub struct Agent {
    pub address: String,
    pub pane: String,
    /// The id of its space.
    pub space_id: String,
    pub status: &'static str,
    pub pinned: bool,
    /// The name of its space.
    pub space: String,
    /// The tab someone named, else what the agent says it is doing.
    pub detail: String,
    /// The machine it runs on, empty for this one.
    pub machine: String,
    /// What it is called, such as `Claude Code`.
    pub program: String,
    /// What it reported as `app`, else its foreground program: what its icon goes by.
    pub app: String,
    pub since_ms: Option<u64>,
}

/// The heading an agent is listed under, by how urgent its status is.
pub fn section(status: &str) -> &'static str {
    match status {
        "blocked" => "Needs you",
        "done" => "Done",
        "working" => "Working",
        _ => "Idle",
    }
}

/// The sidebar's order for spaces given by machine and `(repository, checkout)`:
/// each index, and whether it is a worktree listed under the first space of
/// its repository's main checkout on that machine. A worktree whose main
/// checkout has no space keeps its place.
pub fn nest(machines: &[&str], checkouts: &[Option<(&str, &str)>]) -> Vec<(usize, bool)> {
    let key = |at: usize| checkouts[at].map(|(repo, _)| (machines[at], repo));
    let main = |at: usize| checkouts[at].is_some_and(|(repo, top)| repo == top);
    let has_main = |at: usize| (0..machines.len()).any(|other| main(other) && key(other) == key(at));
    let under = |at: usize| checkouts[at].is_some() && !main(at) && has_main(at);
    let mut order = Vec::new();
    let mut placed: Vec<(&str, &str)> = Vec::new();
    for at in (0..machines.len()).filter(|at| !under(*at)) {
        order.push((at, false));
        let Some(repo) = key(at).filter(|repo| main(at) && !placed.contains(repo)) else { continue };
        placed.push(repo);
        order.extend(
            (0..machines.len()).filter(|other| under(*other) && key(*other) == Some(repo)).map(|other| (other, true)),
        );
    }
    order
}

/// How urgent a status is: higher asks for attention sooner.
pub fn urgency(status: Option<&str>) -> u8 {
    match status {
        Some("blocked" | "error") => 4,
        Some("done") => 3,
        Some("working") => 2,
        Some(_) => 1,
        None => 0,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MachineInfo {
    pub name: String,
    /// The core's word for the link: connected, connecting, ...
    pub state: String,
    /// The version of the core there, when it was last seen.
    pub version: String,
}

/// An attached terminal: the stream from the core and the screen parsed from it.
pub struct View {
    pub address: String,
    pub channel: u32,
    pub vt: Terminal,
    pub render: RenderState,
    pub size: (u16, u16),
    hold_since: Option<Instant>,
    /// Rows last read for a yank: the viewport offset they start at, and their text.
    page: Option<(u64, Vec<String>)>,
}

impl View {
    /// The view of a terminal that is attached on `channel`, with an empty screen of `size`.
    pub fn new(address: &str, channel: u32, size: (u16, u16)) -> View {
        let size = (size.0.max(1), size.1.max(1));
        View {
            address: address.to_string(),
            channel,
            vt: Terminal::new(size.0, size.1, SCROLLBACK_BYTES),
            render: RenderState::new(),
            size,
            hold_since: None,
            page: None,
        }
    }

    /// Text of the row `row` rows below the top of the scrollback.
    pub fn row_text(&mut self, row: i64) -> String {
        if row < 0 {
            return String::new();
        }
        let row = row as u64;
        let cached = self.page.as_ref().is_some_and(|(top, rows)| (*top..*top + rows.len() as u64).contains(&row));
        if !cached {
            self.vt.scroll_to_row(row);
            let (_, top) = self.vt.scroll_position();
            self.render.update(&self.vt);
            self.page = Some((top, self.render.text_rows()));
        }
        let Some((top, rows)) = self.page.as_ref() else { return String::new() };
        rows.get(row.saturating_sub(*top) as usize).cloned().unwrap_or_default()
    }

    /// `row_text` for reading upward: a row that is not read yet comes with the rows above it.
    pub fn row_text_above(&mut self, row: i64) -> String {
        let cached =
            self.page.as_ref().is_some_and(|(top, rows)| (*top as i64..*top as i64 + rows.len() as i64).contains(&row));
        if !cached {
            self.row_text((row - self.size.1 as i64 + 1).max(0));
        }
        self.row_text(row)
    }

    pub fn forget_page(&mut self) {
        self.page = None;
    }

    /// Copies the terminal's screen into the snapshot the frame is drawn from,
    /// unless the program holds the screen mid-frame.
    fn refresh(&mut self) -> bool {
        let held = self.vt.dec_mode(2026) && self.hold_since.get_or_insert_with(Instant::now).elapsed() < HOLD;
        if !held {
            self.hold_since = None;
            self.render.update(&self.vt);
        }
        held
    }
}

/// One machine's shared document, as this client last read or wrote it.
#[derive(Default)]
pub struct Slot {
    /// None until a copy is known: nothing is written before.
    pub base: Option<Document>,
    pub version: u64,
    /// A read or write is out.
    pub busy: bool,
    /// The core holds a version this client has not read.
    pub stale: bool,
    /// Why the document cannot be used, such as a shape koalaty cannot read.
    pub error: Option<String>,
    /// When to try again after a failure.
    pub retry: Option<Instant>,
}

pub struct PaneGeometry {
    pub id: String,
    /// The pane's whole rectangle. It holds a frame when the tab has more than one pane.
    pub outer: Rect,
    pub framed: bool,
    /// Where the terminal draws: inside the frame.
    pub content: Rect,
}

/// One heading of the sidebar with the spaces under it: a machine.
pub struct Group<'a> {
    pub machine: String,
    pub spaces: Vec<&'a Space>,
}

pub struct Geometry {
    pub sidebar: Option<Rect>,
    /// The top row above the panes.
    pub top: Rect,
    pub main: Rect,
    pub status: Rect,
    pub panes: Vec<PaneGeometry>,
}

impl Geometry {
    pub fn pane(&self, id: &str) -> Option<&PaneGeometry> {
        self.panes.iter().find(|p| p.id == id)
    }

    /// The panel under a screen cell: a pane's content, the sidebar, the
    /// status line, or else the main area.
    pub fn region_at(&self, x: u16, y: u16) -> Rect {
        let at = Position::new(x, y);
        let panes = self.panes.iter().map(|p| p.content);
        let panels = panes.chain(self.sidebar).chain([self.status, self.top]);
        panels.into_iter().find(|r| r.contains(at)).unwrap_or(self.main)
    }

    pub fn pane_at(&self, x: u16, y: u16) -> Option<&PaneGeometry> {
        self.panes.iter().find(|p| p.content.contains(Position::new(x, y)))
    }
}

pub struct App {
    pub core: Arc<Core>,
    pub config: Config,
    pub state: State,
    /// The version of koalaty's own document, and its value as last written.
    pub private_version: u64,
    pub private_written: Value,
    /// Old spaces that wait for their machine, see `migrate.rs`.
    pub unconverted: Vec<Value>,
    /// Each machine's shared document, by machine name.
    pub slots: BTreeMap<String, Slot>,
    /// When a labelled terminal without a pane was first seen, by address.
    pub strays: HashMap<String, Instant>,
    /// When a pane's terminal was first missing from the live ones, by address.
    pub missing: HashMap<String, Instant>,
    tended: Instant,
    reread: Instant,
    /// Machines seen disconnected: their document is read again when they are back.
    offline: HashSet<String>,
    /// The saved state is read. Nothing is written before.
    pub loaded: bool,
    pub mode: Mode,
    /// The mode to return to when the overlay hides.
    pub before_overlay: Mode,
    /// The outer terminal speaks the kitty keyboard protocol.
    pub kitty: bool,
    pub terms: Vec<TermInfo>,
    pub machines: Vec<MachineInfo>,
    /// Attached panes of the visible tab, by pane id.
    pub views: HashMap<String, View>,
    /// The space's overlay program, while it fills the screen.
    pub overlay: Option<View>,
    /// Keys for the overlay program, held until it has taken over its terminal.
    /// Sent sooner, the terminal's line mode would read ctrl+\ as a quit signal.
    pub overlay_keys: Option<Vec<u8>>,
    /// Which overlay that is: `nvim`, `lazygit`, ...
    pub overlay_name: String,
    pub history: History,
    /// Git state by space id.
    pub git: HashMap<String, GitInfo>,
    /// Status lines of user actions, by `<action index>:<space id>`.
    pub statuses: HashMap<String, String>,
    /// When each background check last started.
    pub polls: HashMap<String, Instant>,
    /// Each terminal's status and when it took it, by address.
    pub status_since: HashMap<String, (String, Instant)>,
    /// The agent that got an enter in input mode, and when: if it starts to work, input mode ends.
    pub submitted: Option<(String, Instant)>,
    /// The projects changed: koalaty's own document is written at the next tick.
    save_due: bool,
    /// Whether the terminal koalaty runs in has the keyboard.
    pub window_focused: bool,
    /// The agents on screen and the turn each was at when it was marked as seen.
    looked: HashMap<String, u64>,
    /// The background checks that are still out.
    polling: HashSet<String>,
    polled: Instant,
    /// Why a pane has no terminal, by pane id.
    pub pane_errors: HashMap<String, String>,
    pub visual: Option<Visual>,
    /// Until then visual mode lets the panes' new pictures through: a program scrolls itself.
    pub thaw: Option<Instant>,
    /// What visual mode searched for last, and whether forward.
    pub last_search: Option<(String, bool)>,
    pub pending: Option<char>,
    /// The mode to go back to after the one command the split prefix started.
    pub one_shot: Option<Mode>,
    pub help: bool,
    pub message: Option<(String, Instant)>,
    /// The message stays until a key is pressed: it says what of the config was not used, and is not to be missed.
    pub message_held: bool,
    pub modal: Option<Modal>,
    /// What runs in the background, in words for the status line.
    pub jobs: Vec<String>,
    pub jobs_tx: mpsc::UnboundedSender<Job>,
    pub size: (u16, u16),
    /// The last frame without the selection drawn on it: what visual mode reads.
    pub frame: Buffer,
    /// Visual mode keeps the panes' pictures still; this lets one new picture through.
    pub refresh: bool,
    cursor_shape: Option<CursorShape>,
    machines_checked: Instant,
    pub dirty: bool,
    pub quit: bool,
    pub plugins: crate::plugins::Plugins,
}

/// How long koalaty takes to close its channels and plugins after a signal, at most.
pub const SIGNAL_GRACE: Duration = Duration::from_secs(2);

/// Runs the TUI until `Q`, or until `stop` says that a signal asked koalaty to end.
pub async fn run(
    terminal: &mut DefaultTerminal,
    kitty: bool,
    config: Config,
    problems: Vec<Problem>,
    stop: Arc<Notify>,
) -> Result<()> {
    let size = terminal.size()?;
    let (jobs_tx, mut jobs_rx) = mpsc::unbounded_channel();
    let started = async {
        let (core, incoming) = Core::connect().await?;
        let mut app = App::new(core, config, kitty, (size.width, size.height), jobs_tx);
        app.start().await?;
        anyhow::Ok((app, incoming))
    };
    let (mut app, mut incoming) = tokio::select! {
        started = started => started?,
        _ = stop.notified() => return Ok(()),
    };
    app.say_problems(&problems);
    let mut events = EventStream::new();
    let mut tick = tokio::time::interval(Duration::from_millis(50));
    log_info!(
        "started: {} spaces, {} terminals, {} machines",
        app.state.spaces.len(),
        app.terms.len(),
        app.machines.len()
    );
    while !app.quit {
        if app.dirty {
            app.draw(terminal)?;
        }
        tokio::select! {
            event = events.next() => match event {
                Some(Ok(event)) => app.on_terminal_event(event).await?,
                Some(Err(e)) => bail!("cannot read the terminal: {e}"),
                None => break,
            },
            message = incoming.recv() => {
                let Some(message) = message else { break };
                app.on_core(message).await?;
                for _ in 0..BATCH {
                    let Ok(message) = incoming.try_recv() else { break };
                    app.on_core(message).await?;
                }
            }
            Some(job) = jobs_rx.recv() => app.on_job(job).await,
            _ = tick.tick() => app.on_tick().await,
            _ = stop.notified() => break,
        }
    }
    // A signal ends koalaty as Q does: it lets go of the terminals and the core keeps them running.
    for view in app.views.values().chain(&app.overlay) {
        let _ = app.core.close(view.channel).await;
    }
    app.stop_plugins().await;
    log_info!("quit");
    Ok(())
}

impl App {
    /// An app on a connected core, with nothing read from it yet.
    pub fn new(
        core: Arc<Core>,
        config: Config,
        kitty: bool,
        size: (u16, u16),
        jobs_tx: mpsc::UnboundedSender<Job>,
    ) -> App {
        App {
            core,
            config,
            state: State::default(),
            private_version: 0,
            private_written: Value::Null,
            unconverted: Vec::new(),
            slots: BTreeMap::new(),
            strays: HashMap::new(),
            missing: HashMap::new(),
            tended: Instant::now(),
            reread: Instant::now(),
            offline: HashSet::new(),
            loaded: false,
            mode: Mode::Normal,
            before_overlay: Mode::Normal,
            kitty,
            terms: Vec::new(),
            machines: Vec::new(),
            views: HashMap::new(),
            overlay: None,
            overlay_keys: None,
            overlay_name: String::new(),
            history: History::default(),
            git: HashMap::new(),
            statuses: HashMap::new(),
            polls: HashMap::new(),
            status_since: HashMap::new(),
            submitted: None,
            save_due: false,
            window_focused: true,
            looked: HashMap::new(),
            polling: HashSet::new(),
            polled: Instant::now(),
            pane_errors: HashMap::new(),
            visual: None,
            thaw: None,
            last_search: None,
            pending: None,
            one_shot: None,
            help: false,
            message: None,
            message_held: false,
            modal: None,
            jobs: Vec::new(),
            jobs_tx,
            size,
            frame: Buffer::empty(Rect::new(0, 0, size.0, size.1)),
            refresh: false,
            cursor_shape: None,
            machines_checked: Instant::now(),
            dirty: true,
            quit: false,
            plugins: Default::default(),
        }
    }

    /// Says what of the config files was not used, until a key is pressed. The count and where the rest is come
    /// first, so that a short row still shows them. All of it is in the log and in `koalaty doctor`.
    pub fn say_problems(&mut self, problems: &[Problem]) {
        let Some(first) = problems.first() else { return };
        let count = match problems.len() {
            1 => "1 config mistake".to_string(),
            count => format!("{count} config mistakes"),
        };
        let file = first.file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let place = if first.key.is_empty() { file } else { format!("{file}: {}", first.key) };
        self.message_held = false;
        self.say(format!("{count}, see koalaty doctor: {place}: {}", first.reason));
        self.message_held = true;
    }

    /// Shows a message in the bottom row. One that is held until a key is pressed is not replaced.
    pub fn say(&mut self, text: impl Into<String>) {
        if self.message_held {
            return;
        }
        self.message = Some((text.into(), Instant::now()));
        self.dirty = true;
    }

    /// A key was pressed: a message that waited for that goes.
    pub fn release_message(&mut self) {
        if std::mem::take(&mut self.message_held) {
            self.message = None;
            self.dirty = true;
        }
    }

    /// Shows the error of a failed step instead of ending the app.
    pub fn report<T>(&mut self, result: Result<T>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            // Not logged: the error may quote what was typed or what a terminal shows, such as a search word
            // or the output of git. A failed call to the core is logged where it is made, by its name.
            Err(e) => {
                self.say(format!("{e:#}"));
                None
            }
        }
    }

    // ---- layout ----

    /// The sidebar's width: the one set with the keys, else the config's.
    pub fn sidebar_width(&self) -> u16 {
        self.state.sidebar_width.unwrap_or(self.config.sidebar_width)
    }

    pub fn geometry(&self) -> Geometry {
        let (width, height) = self.size;
        let body = height.saturating_sub(1);
        let side = self.sidebar_width();
        // The sidebar runs the full height. The status row is under the panes only, like herdr's.
        let sidebar = (self.state.sidebar && width >= side + MAIN_MIN).then(|| Rect::new(0, 0, side, height));
        let left = sidebar.map_or(0, |s| s.width);
        let status = Rect::new(left, body, width - left, height.min(1));
        let bar = if body >= 4 { 1 } else { 0 };
        let top = Rect::new(left, 0, width - left, bar);
        let main = Rect::new(left, bar, width - left, body - bar);
        let mut rects = Vec::new();
        let mut panes = Vec::new();
        if let Some(tab) = self.state.active().and_then(Space::tab) {
            if tab.zoom {
                rects.push((tab.focus.clone(), main));
            } else {
                tab.layout.rects(main, &mut rects);
            }
            // Like herdr: a lone pane fills the area, several each get a frame with the title in it.
            let several = tab.layout.panes().len() > 1;
            for (id, outer) in rects {
                let framed = several && outer.width >= FRAME_MIN && outer.height >= FRAME_MIN;
                let content =
                    if framed { Rect::new(outer.x + 1, outer.y + 1, outer.width - 2, outer.height - 2) } else { outer };
                panes.push(PaneGeometry { id, outer, framed, content });
            }
        }
        Geometry { sidebar, top, main, status, panes }
    }

    /// What a space is called, as in the Herdr app: the name someone gave
    /// it, else the checkout its first terminal is in, else its folder. The
    /// home folder is `~`.
    pub fn space_name(&self, space: &Space) -> String {
        let home = std::env::home_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        info::space_name(&space.name, self.git.get(&space.id).map(|git| git.top.as_str()), &space.path, &home)
    }

    /// The icon of a machine: the one picked for it, or a laptop for this machine and a server for others.
    pub fn machine_icon(&self, machine: &str) -> &str {
        let picked = self.state.machine_icons.get(machine).map(String::as_str);
        crate::icons::machine(picked, machine == LOCAL, crate::icons::get())
    }

    /// The headings of the sidebar in its order: this machine, then the others, each with its spaces.
    pub fn groups(&self) -> Vec<Group<'_>> {
        let mut groups: Vec<Group> = Vec::new();
        for space in self.shown_spaces() {
            match groups.last_mut().filter(|group| group.machine == space.machine) {
                Some(group) => group.spaces.push(space),
                None => groups.push(Group { machine: space.machine.clone(), spaces: vec![space] }),
            }
        }
        groups
    }

    /// The spaces `j` and `k` step through, in the sidebar's order.
    pub fn space_cycle(&self) -> Vec<String> {
        self.shown_spaces().into_iter().map(|s| s.id.clone()).collect()
    }

    /// The project a space belongs to: its repository by name, worktrees
    /// included. Before git has answered it is the folder's name.
    pub fn project_of(&self, space: &Space) -> String {
        let home = std::env::home_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        self.state.projects.get(&space.id).cloned().unwrap_or_else(|| info::project_name(&space.path, &home))
    }

    /// Whether the sidebar's scope takes a space in.
    pub fn in_scope(&self, space: &Space) -> bool {
        self.state.scope.is_empty() || self.state.scope.contains(&self.project_of(space))
    }

    /// The spaces the sidebar lists, in its order: the ones of the scope,
    /// and the visible one wherever it is. A worktree's space comes under
    /// the first space of its repository's main checkout, as in the Herdr app.
    pub fn shown_spaces(&self) -> Vec<&Space> {
        let visible = self.state.active_space.as_deref();
        let listed: Vec<&Space> = self
            .state
            .ordered_spaces()
            .into_iter()
            .filter(|space| self.in_scope(space) || visible == Some(space.id.as_str()))
            .collect();
        let checkouts: Vec<Option<(&str, &str)>> = listed
            .iter()
            .map(|space| self.git.get(&space.id).map(|git| (git.repo.as_str(), git.top.as_str())))
            .collect();
        let machines: Vec<&str> = listed.iter().map(|space| space.machine.as_str()).collect();
        nest(&machines, &checkouts).into_iter().map(|(at, _)| listed[at]).collect()
    }

    /// Whether the sidebar lists a space under the main checkout of its repository.
    pub fn nested(&self, space: &Space) -> bool {
        let Some(git) = self.git.get(&space.id).filter(|git| git.top != git.repo) else { return false };
        let main = |other: &&Space| {
            other.machine == space.machine
                && self.git.get(&other.id).is_some_and(|g| g.repo == git.repo && g.top == g.repo)
        };
        self.shown_spaces().into_iter().any(|other| main(&other))
    }

    /// Notes when each agent's status last changed, to tell how long it has waited.
    pub fn note_statuses(&mut self) {
        self.status_since.retain(|address, _| self.terms.iter().any(|t| t.address == *address));
        for term in &self.terms {
            let status = term.status.clone().unwrap_or_default();
            if self.status_since.get(&term.address).is_none_or(|(known, _)| *known != status) {
                self.status_since.insert(term.address.clone(), (status, Instant::now()));
            }
        }
    }

    /// The focused pane of the visible tab.
    pub fn focus(&self) -> Option<&str> {
        self.state.active().and_then(Space::tab).map(|t| t.focus.as_str())
    }

    pub fn focused_view(&self) -> Option<&View> {
        self.views.get(self.focus()?)
    }

    pub fn term_of_pane(&self, pane: &str) -> Option<&TermInfo> {
        self.terms.iter().find(|t| t.pane.as_deref() == Some(pane))
    }

    /// The most urgent status among a space's terminals.
    pub fn space_status(&self, space: &str) -> Option<&'static str> {
        let of_space = self.terms.iter().filter(|t| t.space.as_deref() == Some(space));
        of_space.filter_map(TermInfo::shown).max_by_key(|s| urgency(Some(s)))
    }

    /// Every agent that has a pane, in the order the Herdr app lists them:
    /// pinned ones, then the most urgent, and within a status the one that
    /// changed last.
    pub fn agents(&self) -> Vec<Agent> {
        let mut agents: Vec<Agent> = Vec::new();
        for term in &self.terms {
            let (Some(status), Some(pane)) = (term.shown(), &term.pane) else { continue };
            let Some((space, tab)) = self.state.find_pane(pane) else { continue };
            let named = space.tabs.get(tab).map(|t| t.name.clone()).filter(|name| !name.is_empty());
            agents.push(Agent {
                address: term.address.clone(),
                pane: pane.clone(),
                space_id: space.id.clone(),
                status,
                pinned: term.pinned(),
                space: self.space_name(space),
                detail: named.unwrap_or_else(|| self.agent_title(pane)),
                machine: space.machine.clone(),
                program: term.agent().to_string(),
                app: term.agent_id().to_string(),
                since_ms: term.since_ms,
            });
        }
        agents.sort_by(|a, b| {
            let rank = |agent: &Agent| (agent.pinned, urgency(Some(agent.status)), agent.since_ms.unwrap_or(0));
            rank(b).cmp(&rank(a)).then(a.address.cmp(&b.address))
        });
        agents
    }

    /// Tells the other Herdr clients which agent the person has read, as
    /// the label `herdr.seen`: the agent of the focused pane, once the
    /// person is in input or visual mode there while koalaty's terminal has
    /// the keyboard. Passing by in normal mode reads nothing. Once per turn
    /// while it stays so. Only ever raises it.
    pub fn share_seen(&mut self) {
        let reading = self.window_focused && matches!(self.mode, Mode::Input | Mode::Visual);
        let on_screen: HashSet<String> = match reading {
            true => {
                self.focus().and_then(|pane| self.term_of_pane(pane)).map(|t| t.address.clone()).into_iter().collect()
            }
            false => HashSet::new(),
        };
        self.looked.retain(|address, _| on_screen.contains(address));
        for address in on_screen {
            let Some(term) = self.terms.iter_mut().find(|t| t.address == address) else { continue };
            let turn = term.turn;
            if term.status.is_none() || self.looked.get(&address) == Some(&turn) {
                continue;
            }
            self.looked.insert(address.clone(), turn);
            if term.seen().is_some_and(|seen| seen >= turn) {
                continue;
            }
            // Shown as seen now, not after the core's round trip.
            term.labels.insert(SEEN_LABEL.to_string(), turn.to_string());
            self.dirty = true;
            let core = self.core.clone();
            tokio::spawn(async move {
                let _ = core
                    .call("terminal.label", json!({"terminal": address, "labels": {SEEN_LABEL: turn.to_string()}}))
                    .await;
            });
        }
    }

    /// Pins the focused pane's agent to the top of the agent lists of every Herdr client, or unpins it.
    pub async fn toggle_pin(&mut self) -> Result<()> {
        let Some(pane) = self.focus().map(String::from) else { bail!("no pane is focused") };
        let Some(term) = self.terms.iter_mut().find(|t| t.pane.as_deref() == Some(pane.as_str())) else {
            bail!("this pane has no terminal")
        };
        if term.status.is_none() {
            bail!("no agent reports its status in this pane");
        }
        let pin = !term.pinned();
        match pin {
            true => term.labels.insert(PINNED_LABEL.to_string(), "1".to_string()),
            false => term.labels.remove(PINNED_LABEL),
        };
        let address = term.address.clone();
        self.core
            .call("terminal.label", json!({"terminal": address, "labels": {PINNED_LABEL: if pin { "1" } else { "" }}}))
            .await?;
        self.say(if pin { "pinned" } else { "unpinned" });
        Ok(())
    }

    // ---- startup and persistence ----

    async fn start(&mut self) -> Result<()> {
        let snapshot = self.core.call("events.subscribe", json!({})).await?;
        self.set_terms(&snapshot["terminals"]);
        self.refresh_machines().await;
        self.load().await?;
        self.flush();
        if self.state.active().is_none() {
            self.state.active_space = self.state.ordered_spaces().first().map(|s| s.id.clone());
        }
        // With nothing open there is a shell in the home folder.
        if self.state.spaces.is_empty() {
            let home = std::env::home_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            let opened = self.open_space(Space { path: home, ..Space::default() }).await;
            self.state.active_space = self.report(opened);
        }
        if let Some(id) = self.state.active_space.clone() {
            self.activate(&id).await;
        }
        self.load_plugins(true);
        self.preload_nvim().await;
        self.record().await;
        Ok(())
    }

    /// Starts the Neovim of every space that keeps one loaded, so it opens at once.
    pub async fn preload_nvim(&mut self) {
        let wanted = |s: &&Space| s.nvim && self.machine_online(&s.machine);
        let ready: Vec<String> = self.state.spaces.iter().filter(wanted).map(|s| s.id.clone()).collect();
        for space in ready {
            let started = self.ensure_overlay(&space, NVIM).await;
            self.report(started);
        }
    }

    pub fn set_terms(&mut self, records: &Value) {
        self.terms = records.as_array().into_iter().flatten().filter_map(TermInfo::from_record).collect();
        self.reindex();
    }

    /// Opens a new space: gives it an id and its first tab, with a shell or
    /// its command. Any number of spaces can be in one folder. Returns the id.
    pub async fn open_space(&mut self, mut space: Space) -> Result<String> {
        space.id = qualify(&fresh_id("sp"), &space.machine);
        let id = space.id.clone();
        self.state.spaces.push(space);
        if let Err(e) = self.new_tab(&id, None, "", true).await {
            // Without a terminal there is no space.
            self.state.spaces.retain(|s| s.id != id);
            return Err(e);
        }
        Ok(id)
    }

    pub async fn refresh_machines(&mut self) {
        self.machines_checked = Instant::now();
        let Ok(list) = self.core.call("machine.list", json!({})).await else { return };
        let machines: Vec<MachineInfo> = list["machines"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| {
                let text = |key: &str| m[key].as_str().unwrap_or("").to_string();
                Some(MachineInfo {
                    name: m["name"].as_str()?.to_string(),
                    state: text("state"),
                    version: text("version"),
                })
            })
            .collect();
        if machines != self.machines {
            for machine in &machines {
                let before = self.machines.iter().find(|known| known.name == machine.name);
                if before.is_none_or(|known| known.state != machine.state || known.version != machine.version) {
                    let was = before.map_or("new", |known| known.state.as_str());
                    let version = if machine.version.is_empty() { "unknown" } else { machine.version.as_str() };
                    log_info!("machine {}: {was} -> {}, herdr-core {version}", machine.name, machine.state);
                }
            }
            for gone in self.machines.iter().filter(|known| !machines.iter().any(|m| m.name == known.name)) {
                log_info!("machine {}: no longer listed", gone.name);
            }
            self.machines = machines;
            self.dirty = true;
        }
        // A machine that just connected has a document to read, and maybe spaces to start Neovim in.
        let mut joined = false;
        for machine in self.machines.iter().filter(|m| m.state == "connected") {
            if !self.slots.contains_key(&machine.name) || self.offline.remove(&machine.name) {
                self.slots.entry(machine.name.clone()).or_default().stale = true;
                joined = true;
            }
        }
        for machine in self.machines.iter().filter(|m| m.state != "connected") {
            self.offline.insert(machine.name.clone());
        }
        let known: Vec<String> = self.slots.keys().filter(|name| *name != LOCAL).cloned().collect();
        for name in known {
            if !self.machines.iter().any(|m| m.name == name) {
                self.offline.insert(name);
            }
        }
        if joined && self.loaded {
            self.convert_waiting().await;
            self.flush();
            self.preload_nvim().await;
            // Panes that could not show a terminal there try again.
            self.pane_errors.clear();
            self.sync_views().await;
        }
    }

    // ---- terminals behind panes ----

    /// Makes a space the visible one.
    pub async fn activate(&mut self, space: &str) {
        if self.state.space(space).is_none() {
            return;
        }
        self.state.active_space = Some(space.to_string());
        if self.mode == Mode::Visual {
            self.set_mode(Mode::Normal);
        }
        self.save().await;
        self.sync_views().await;
    }

    /// Attaches the panes of the visible tab, detaches the rest, and fits
    /// every terminal to its pane.
    pub async fn sync_views(&mut self) {
        self.dirty = true;
        let geometry = self.geometry();
        let gone: Vec<String> = self.views.keys().filter(|id| geometry.pane(id).is_none()).cloned().collect();
        for id in gone {
            if let Some(view) = self.views.remove(&id) {
                let _ = self.core.close(view.channel).await;
            }
        }
        let focus = self.focus().map(String::from);
        for pane in &geometry.panes {
            let size = (pane.content.width.max(1), pane.content.height.max(1));
            if let Some(view) = self.views.get_mut(&pane.id) {
                if view.size != size {
                    view.size = size;
                    view.vt.resize(size.0, size.1);
                    view.forget_page();
                    let _ = self.core.resize(view.channel, size.0, size.1).await;
                }
                continue;
            }
            if self.pane_errors.contains_key(&pane.id) {
                continue;
            }
            match self.open_pane(&pane.id, size).await {
                Ok(view) => {
                    let _ = self.core.focus(view.channel, focus.as_deref() == Some(pane.id.as_str())).await;
                    self.views.insert(pane.id.clone(), view);
                }
                Err(e) => {
                    log_warn!("pane {} has no terminal: {e:#}", pane.id);
                    self.pane_errors.insert(pane.id.clone(), format!("{e:#}"));
                }
            }
        }
    }

    async fn open_pane(&mut self, pane: &str, size: (u16, u16)) -> Result<View> {
        let Some(address) = self.state.address_of(pane).map(String::from) else {
            bail!("this pane holds something only the Herdr app shows");
        };
        self.attach(&address, size).await
    }

    pub async fn attach(&self, address: &str, size: (u16, u16)) -> Result<View> {
        let params = json!({"terminal": address, "cols": size.0, "rows": size.1, "history": HISTORY});
        let reply = self.core.call("terminal.attach", params).await?;
        let Some(channel) = reply["channel"].as_u64() else {
            log_warn!("terminal.attach of {address} answered without a channel");
            bail!("the core attached {address} without a channel");
        };
        Ok(View::new(address, channel as u32, size))
    }

    /// The address of an overlay program, started if it is not running:
    /// the one of `space`, or the single one of an overlay that is the same everywhere.
    pub async fn ensure_overlay(&mut self, space: &str, name: &str) -> Result<String> {
        let Some(overlay) = self.config.overlay(name).cloned() else { bail!("no overlay named {name}") };
        let owner = (!overlay.global).then_some(space);
        let running = self.terms.iter().find(|t| t.role.as_deref() == Some(name) && t.space.as_deref() == owner);
        if let Some(term) = running {
            return Ok(term.address.clone());
        }
        let line = overlay.command.clone();
        let home = std::env::home_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let (machine, path, mut labels, mut env) =
            (LOCAL.to_string(), home, json!({LABEL.0: LABEL.1, "role": name}), json!({}));
        let (mut machine, mut path) = (machine, path);
        if !overlay.global {
            let Some(found) = self.state.space(space) else { bail!("no such space") };
            // An overlay that only runs here starts in the home folder for a space on another machine.
            if !(overlay.local && found.machine != LOCAL) {
                // Where the space is now. A space from the shared document has no folder of its own.
                (machine, path) = (found.machine.clone(), self.space_folder(space).await);
            }
            let Some(found) = self.state.space(space) else { bail!("no such space") };
            labels["space"] = json!(space);
            env = json!({"KOALATY_SPACE": found.local_id()});
        }
        if !self.machine_online(&machine) {
            bail!("{machine} is offline");
        }
        // No space label: an overlay is in no pane, and no other client gives it one.
        let params = json!({
            "argv": [],
            "line": line,
            "cwd": Some(&path).filter(|p| !p.is_empty()),
            "on": Some(&machine).filter(|m| *m != LOCAL),
            "labels": labels,
            "env": env,
            "no_parent": true,
            "size": {"cols": self.size.0.max(1), "rows": self.size.1.max(1)},
        });
        let record = self.core.call("terminal.run", params).await?;
        let Some(address) = record["address"].as_str().map(String::from) else {
            bail!("the core started {name} without an address");
        };
        self.terms.retain(|t| t.address != address);
        self.terms.push(TermInfo {
            address: address.clone(),
            space: owner.map(String::from),
            role: Some(name.to_string()),
            ..TermInfo::default()
        });
        Ok(address)
    }

    /// Takes a pane whose terminal ended out of its tab.
    pub async fn drop_pane(&mut self, pane: &str) {
        self.pane_errors.remove(pane);
        if let Some(view) = self.views.remove(pane) {
            let _ = self.core.close(view.channel).await;
        }
        let emptied =
            self.state.spaces.iter_mut().find_map(|s| s.remove_pane(pane).then(|| (s.id.clone(), s.parked())));
        // A finished command may have changed what the top row shows.
        self.refresh_info();
        if let Some((space, gone)) = emptied {
            // A space goes with its last pane, as in the Herdr app.
            if gone {
                self.state.spaces.retain(|s| s.id != space);
                self.forget_space(&space);
                if self.state.active_space.as_deref() == Some(space.as_str()) {
                    self.state.active_space = self.space_after(&[space]);
                }
            }
            self.save().await;
            self.sync_views().await;
            self.refocus().await;
            // The space's last pane went: nothing is left to type into, and the commands are in normal mode.
            if self.mode == Mode::Input && self.focus().is_none() {
                self.set_mode(Mode::Normal);
            }
        }
    }

    /// Tells the core which attached pane has the keyboard.
    pub async fn refocus(&mut self) {
        let focus = self.focus().map(String::from);
        for (id, view) in &self.views {
            let _ = self.core.focus(view.channel, focus.as_deref() == Some(id.as_str())).await;
        }
    }

    // ---- events ----

    async fn on_core(&mut self, message: Incoming) -> Result<()> {
        self.dirty = true;
        match message {
            Incoming::Output { channel, bytes } => {
                let view = self.views.values_mut().chain(&mut self.overlay).find(|v| v.channel == channel);
                if let Some(view) = view {
                    view.vt.write(&bytes);
                    view.forget_page();
                    // A program's own copy, such as a yank in Neovim, goes on to the terminal koalaty runs in.
                    if let Some(text) = view.vt.take_copied()
                        && let Err(error) = crate::actions::copy_to_clipboard(&text)
                    {
                        log_debug!("clipboard: {error}");
                    }
                    self.core.credit(channel, bytes.len()).await?;
                }
                // A full-screen program is on the alternate screen once it reads keys itself.
                if let Some(view) = self.overlay.as_ref().filter(|v| v.channel == channel && v.vt.dec_mode(1049))
                    && let Some(keys) = self.overlay_keys.take()
                {
                    self.core.input(view.channel, &keys).await?;
                }
            }
            Incoming::Closed { channel, reason } => {
                let why = reason["reason"].as_str().unwrap_or("closed").to_string();
                log_debug!("channel {channel} ended: {why}");
                if self.overlay.as_ref().is_some_and(|v| v.channel == channel) {
                    self.overlay = None;
                    self.overlay_keys = None;
                    if self.mode == Mode::Overlay {
                        self.mode = self.before_overlay;
                    }
                    return Ok(());
                }
                let Some(pane) = self.views.iter().find(|(_, v)| v.channel == channel).map(|(id, _)| id.clone()) else {
                    return Ok(());
                };
                if matches!(why.as_str(), "exited" | "killed") {
                    if let Some(address) = self.views.get(&pane).map(|view| view.address.clone()) {
                        self.terms.retain(|t| t.address != address);
                    }
                    self.drop_pane(&pane).await;
                } else {
                    log_warn!("pane {pane} lost its terminal: {why}");
                    // A kept terminal comes back as a new shell: the `restarted` event reattaches.
                    self.views.remove(&pane);
                    self.pane_errors.insert(pane, format!("terminal {why}. enter tries again"));
                }
            }
            Incoming::Event(event) => self.on_event(&event).await,
            Incoming::Lost(why) => bail!("lost the core: {why}"),
        }
        Ok(())
    }

    async fn on_event(&mut self, event: &Value) {
        let params = &event["params"];
        if event["method"].as_str() == Some("missed") {
            log_info!("the core dropped events: reading the terminals and the layouts again");
            self.set_terms(&params["terminals"]);
            self.slots.values_mut().for_each(|slot| slot.stale = true);
            self.flush();
            return;
        }
        let Some(kind) = params["type"].as_str() else { return };
        let data = &params["data"];
        if kind == "doc" {
            let machine = params["machine"].as_str().unwrap_or(LOCAL);
            // A write of this client is known already: its version is the slot's.
            let slot = self.slots.get_mut(machine).filter(|_| data["name"].as_str() == Some(shared::DOC));
            if let Some(slot) = slot.filter(|slot| data["version"].as_u64() != Some(slot.version) || slot.busy) {
                slot.stale = true;
                self.flush();
            }
            return;
        }
        let Some(address) = params["terminal"].as_str() else { return };
        // Which terminal and what kind of news. Never the news itself: a title is what a program wrote.
        if !matches!(kind, "title" | "status" | "turn" | "foreground" | "labels") {
            log_debug!("event {kind} for {address}");
        }
        match kind {
            "created" | "restarted" => {
                let Some(info) = TermInfo::from_record(data) else { return };
                match self.terms.iter_mut().find(|t| t.address == info.address) {
                    // An overlay started here is known before its labels arrive.
                    Some(known) => {
                        let (space, role) = (known.space.take(), known.role.take());
                        *known = info;
                        if known.role.is_none() {
                            (known.space, known.role) = (space, role);
                        }
                    }
                    None => self.terms.push(info),
                }
                self.reindex();
                let pane = self.state.pane_of(address).map(String::from);
                if kind == "restarted"
                    && let Some(pane) = pane
                    && self.pane_errors.remove(&pane).is_some()
                {
                    self.sync_views().await;
                }
            }
            "removed" | "finished" => {
                self.terms.retain(|t| t.address != address);
                if let Some(pane) = self.state.pane_of(address).map(String::from) {
                    self.drop_pane(&pane).await;
                }
            }
            _ => {
                let Some(term) = self.terms.iter_mut().find(|t| t.address == address) else { return };
                match kind {
                    "status" => {
                        let word = data["status"]["state"].as_str().map(String::from);
                        match data["status_ms"].as_u64().filter(|ms| *ms > 0) {
                            Some(ms) => term.since_ms = Some(ms),
                            None if word != term.status => term.since_ms = Some(now_ms()),
                            None => {}
                        }
                        let started = word.as_deref() == Some("working") && term.status.as_deref() != Some("working");
                        term.status = word;
                        if let Some(app) = data["status"]["app"].as_str() {
                            term.app = app.to_string();
                        }
                        // Enter set the agent to work: the message is sent, typing is over.
                        let sent =
                            self.submitted.as_ref().is_some_and(|(to, at)| to == address && at.elapsed() < SUBMIT);
                        if started && sent {
                            self.submitted = None;
                            let here = self
                                .focus()
                                .and_then(|pane| self.term_of_pane(pane))
                                .is_some_and(|t| t.address == address);
                            if here && self.mode == Mode::Input {
                                self.set_mode(Mode::Normal);
                            }
                        }
                    }
                    "turn" => term.turn = data["turn"].as_u64().unwrap_or(term.turn),
                    "title" => term.title = data["title"].as_str().unwrap_or("").to_string(),
                    "foreground" => {
                        term.foreground = data["name"].as_str().map(String::from);
                        term.running = data["cwd"].as_str().filter(|cwd| !cwd.is_empty()).map(String::from);
                    }
                    "labels" => term.labels = labels_of(&data["labels"]),
                    _ => {}
                }
            }
        }
    }

    async fn on_tick(&mut self) {
        if !self.message_held && self.message.as_ref().is_some_and(|(_, since)| since.elapsed() > MESSAGE) {
            self.message = None;
            self.dirty = true;
        }
        // A held frame has to be drawn once the hold ends or times out.
        if self.views.values().chain(&self.overlay).any(|v| v.hold_since.is_some()) {
            self.dirty = true;
        }
        if self.machines_checked.elapsed() > MACHINES_EVERY {
            self.refresh_machines().await;
        }
        if self.tended.elapsed() > Duration::from_millis(500) {
            self.tended = Instant::now();
            if std::mem::take(&mut self.save_due) {
                self.save().await;
            }
            self.share_seen();
            self.tend().await;
            self.flush();
        }
        // Another machine's document changes are passed on by this machine's core. This catches a lost one.
        if self.reread.elapsed() > Duration::from_secs(30) {
            self.reread = Instant::now();
            self.slots.iter_mut().filter(|(machine, _)| *machine != LOCAL).for_each(|(_, slot)| slot.stale = true);
        }
        if self.polled.elapsed() > Duration::from_secs(1) {
            self.polled = Instant::now();
            self.poll();
        }
        self.plugins_tick();
    }

    /// Whether a background check is due. Marks it as started when it is.
    fn due(&mut self, key: &str, every: Duration) -> bool {
        let due = !self.polling.contains(key) && self.polls.get(key).is_none_or(|at| at.elapsed() >= every);
        if due {
            self.polls.insert(key.to_string(), Instant::now());
            self.polling.insert(key.to_string());
        }
        due
    }

    /// Makes the next `poll` read the visible space's git state and status lines again.
    pub fn refresh_info(&mut self) {
        let space = self.state.active_space.clone().unwrap_or_default();
        self.polls.retain(|key, _| !key.ends_with(&format!(":{space}")));
    }

    /// Starts the checks that are due: git for every space, and
    /// action status lines for the visible one.
    fn poll(&mut self) {
        self.note_statuses();
        let active = self.state.active_space.clone();
        let home = std::env::home_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        // Each space is where its first terminal is, as in the Herdr app.
        let spaces: Vec<(String, info::Whereabouts, bool)> = self
            .state
            .spaces
            .iter()
            .filter(|s| self.machine_online(&s.machine))
            .map(|s| {
                let first = s.tabs.iter().flat_map(|tab| tab.layout.terminals()).next();
                let term = first.and_then(|(_, address)| self.terms.iter().find(|t| t.address == address));
                let at = info::Whereabouts {
                    machine: s.machine.clone(),
                    running: term.and_then(|t| t.running.clone()),
                    pid: term.and_then(|t| t.pid),
                    started: term
                        .map(|t| t.cwd.clone())
                        .filter(|cwd| !cwd.is_empty())
                        .unwrap_or_else(|| s.path.clone()),
                    home: home.clone(),
                };
                (s.id.clone(), at, Some(&s.id) == active.as_ref())
            })
            .collect();
        for (space, at, visible) in spaces {
            let every = Duration::from_secs(if visible { 3 } else { 30 });
            let key = format!("git:{space}");
            if self.due(&key, every) {
                let (core, done) = (self.core.clone(), self.jobs_tx.clone());
                tokio::spawn(async move {
                    let info = info::git(&core, &at).await.ok();
                    let _ = done.send(Job::Git { key, space, info });
                });
            }
        }
        let Some(space) = self.state.active().cloned() else { return };
        // The plugins' files are read at most once here, before the first status line of a plugin that is due.
        let mut as_allowed = false;
        for index in 0..self.config.actions.len() {
            let action = &self.config.actions[index];
            let Some(line) = action.status.clone().filter(|_| action.show && action.applies(&self.space_name(&space)))
            else {
                continue;
            };
            let (every, slot) = (Duration::from_secs(action.interval), format!("{index}:{}", space.id));
            let key = format!("status:{slot}");
            if self.due(&key, every) {
                if self.plugin_action(index) && !as_allowed {
                    if let Err(error) = self.plugins_as_allowed() {
                        // The plugins were loaded again and the actions are other ones now.
                        self.say(format!("{error}"));
                        return;
                    }
                    as_allowed = true;
                }
                let (core, done) = (self.core.clone(), self.jobs_tx.clone());
                let (machine, path) = (space.machine.clone(), space.path.clone());
                tokio::spawn(async move {
                    let text = info::status(&core, &machine, &path, &line).await;
                    let _ = done.send(Job::Status { key, slot, text });
                });
            }
        }
    }

    /// Stores what a background check found.
    pub fn on_info(&mut self, job: Job) {
        match job {
            Job::Git { key, space, info } => {
                self.polling.remove(&key);
                if let Some(info) = info.as_ref().filter(|info| !info.repo.is_empty()) {
                    let home = std::env::home_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                    let project = info::project_name(&info.repo, &home);
                    if self.state.projects.get(&space) != Some(&project) {
                        self.state.projects.insert(space.clone(), project);
                        (self.save_due, self.dirty) = (true, true);
                    }
                }
                let changed = match info {
                    Some(info) => self.git.insert(space, info.clone()) != Some(info),
                    None => self.git.remove(&space).is_some(),
                };
                self.dirty |= changed;
            }
            Job::Status { key, slot, text } => {
                self.polling.remove(&key);
                self.dirty |= self.statuses.insert(slot, text.clone()) != Some(text);
            }
            _ => {}
        }
    }

    async fn on_terminal_event(&mut self, event: Event) -> Result<()> {
        self.dirty = true;
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => self.on_key(key).await?,
            Event::Paste(text) => {
                self.plugins_saw_key();
                if let Some(modal) = &mut self.modal {
                    modal.paste(&text);
                } else if self.plugins.live.panel.is_some() {
                    // A plugin's panel is in front: the paste is not for the pane behind it.
                } else if let Some(view) = self.typing_view() {
                    self.core.input(view.channel, &keys::encode_paste(&view.vt, &text)).await?;
                }
            }
            Event::Resize(cols, rows) => {
                self.size = (cols, rows);
                if self.mode == Mode::Visual {
                    self.set_mode(Mode::Normal);
                }
                self.sync_views().await;
                if let Some(view) = &mut self.overlay {
                    view.size = (cols.max(1), rows.max(1));
                    view.vt.resize(view.size.0, view.size.1);
                    let _ = self.core.resize(view.channel, view.size.0, view.size.1).await;
                }
            }
            Event::FocusGained | Event::FocusLost => {
                self.window_focused = matches!(event, Event::FocusGained);
                if let Some(view) = self.typing_view().or(self.focused_view()) {
                    self.core.focus(view.channel, matches!(event, Event::FocusGained)).await?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// The terminal that gets typed keys right now, if any.
    pub fn typing_view(&self) -> Option<&View> {
        match self.mode {
            Mode::Overlay => self.overlay.as_ref(),
            Mode::Input => self.focused_view(),
            _ => None,
        }
    }

    pub fn set_mode(&mut self, mode: Mode) {
        if mode == self.mode {
            return;
        }
        self.pending = None;
        self.help = false;
        if self.mode == Mode::Visual {
            self.visual = None;
            for view in self.views.values_mut() {
                view.vt.scroll_to_bottom();
                view.forget_page();
            }
        }
        // Typing is at the end of the pane: a pane scrolled in normal mode goes back there.
        if mode == Mode::Input {
            for view in self.views.values_mut() {
                view.vt.scroll_to_bottom();
            }
        }
        if mode == Mode::Visual {
            let geometry = self.geometry();
            let focused = self.focus().and_then(|id| Some((geometry.pane(id)?.content, self.views.get(id)?)));
            let cursor = match focused {
                Some((rect, view)) => {
                    let (x, y) = view.render.cursor().map_or((0, rect.height.saturating_sub(1)), |c| (c.x, c.y));
                    (rect.x + x.min(rect.width.saturating_sub(1)), rect.y + y.min(rect.height.saturating_sub(1)))
                }
                None => (geometry.main.x, geometry.main.y),
            };
            self.visual = Some(Visual::new(cursor));
        }
        self.mode = mode;
        self.dirty = true;
    }

    // ---- drawing ----

    fn draw(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        self.dirty = false;
        let thawed = self.thaw.is_some_and(|until| Instant::now() < until);
        let frozen = self.mode == Mode::Visual && !std::mem::take(&mut self.refresh) && !thawed;
        if !frozen {
            for view in self.views.values_mut().chain(&mut self.overlay) {
                view.refresh();
            }
        }
        let mut cursor = None;
        terminal.draw(|frame| {
            let area = frame.area();
            self.size = (area.width, area.height);
            if self.mode == Mode::Overlay {
                if let Some(view) = &mut self.overlay {
                    ui::draw_view(frame.buffer_mut(), area, view);
                    cursor = view.render.cursor().map(|c| (c.x, c.y, c.shape));
                }
            } else {
                let geometry = self.geometry();
                ui::draw(frame.buffer_mut(), &geometry, self);
                self.frame = frame.buffer_mut().clone();
                if let Some(visual) = &mut self.visual {
                    // A program that scrolls itself: the selection goes with its rows.
                    match thawed {
                        true => visual.followed(&self.frame),
                        false => visual.stop_waiting(),
                    }
                }
                if let Some(visual) = &self.visual {
                    ui::draw_selection(frame.buffer_mut(), visual);
                }
                cursor = match self.mode {
                    Mode::Visual => self.visual.as_ref().map(|v| (v.cursor.0, v.cursor.1, CursorShape::Block)),
                    Mode::Input => self.focus().and_then(|id| {
                        let rect = geometry.pane(id)?.content;
                        let c = self.views.get(id)?.render.cursor()?;
                        (c.x < rect.width && c.y < rect.height).then_some((rect.x + c.x, rect.y + c.y, c.shape))
                    }),
                    _ => None,
                };
                if let Some(at) = crate::plugins::panel::draw(frame.buffer_mut(), self) {
                    cursor = at.map(|at| (at.0, at.1, CursorShape::Bar));
                }
                if let Some(at) = ui::draw_modal(frame.buffer_mut(), self) {
                    cursor = Some((at.0, at.1, CursorShape::Bar));
                }
            }
            if let Some((x, y, _)) = cursor {
                frame.set_cursor_position(Position::new(x, y));
            }
        })?;
        let shape = cursor.map(|(_, _, shape)| shape);
        if shape.is_some() && shape != self.cursor_shape {
            self.cursor_shape = shape;
            let style = match shape {
                Some(CursorShape::Bar) => SetCursorStyle::SteadyBar,
                Some(CursorShape::Underline) => SetCursorStyle::SteadyUnderScore,
                _ => SetCursorStyle::SteadyBlock,
            };
            crossterm::execute!(std::io::stdout(), style)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod render_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_live_terminal_is_tracked_and_only_koalatys_overlays_have_a_role() {
        let record = json!({
            "address": "t3", "name": "", "title": "vim", "state": "live", "cwd": "/w",
            "labels": {"herdr.space": "sp1", "herdr.tab": "tb1"},
            "status": {"state": "working", "app": "claude-code"},
            "foreground": {"name": "node"},
        });
        let info = TermInfo::from_record(&record).unwrap();
        assert_eq!(
            (info.label(), info.status.as_deref(), info.label_value("herdr.space"), info.cwd.as_str()),
            ("node", Some("working"), "sp1", "/w")
        );
        // The pane comes from the layout, not from a label.
        assert_eq!((info.pane.as_deref(), info.space.as_deref(), info.role.as_deref()), (None, None, None));
        assert!(info.runs("claude") && info.runs("VIM") && !info.runs("codex"));
        // An agent goes by the name both Herdr clients have for it, a named terminal by its name.
        assert_eq!((info.agent(), info.program(), info.agent_id()), ("Claude Code", "Claude Code", "claude-code"));
        let named = TermInfo { name: "review".into(), ..info.clone() };
        assert_eq!((named.agent(), named.program(), named.agent_id()), ("Claude Code", "review", "claude-code"));
        // Without a report that names it, the foreground program tells.
        let quiet = TermInfo { app: String::new(), foreground: Some("agent".into()), ..info.clone() };
        assert_eq!((quiet.agent(), quiet.program(), quiet.agent_id()), ("Cursor", "Cursor", "agent"));
        // A name someone gave is never read as a program: a terminal called `agent` is not Cursor.
        let called =
            TermInfo { name: "agent".into(), app: String::new(), foreground: Some("node".into()), ..info.clone() };
        assert_eq!((called.agent(), called.program(), called.agent_id()), ("agent", "agent", "node"));
        assert_eq!(crate::agents::icon(called.agent_id()).0, "\u{f06a9}");
        // A program that reports no status keeps its process name.
        let plain = TermInfo { app: String::new(), status: None, foreground: Some("claude".into()), ..info.clone() };
        assert_eq!(plain.program(), "claude");
        let mut named = record.clone();
        named["name"] = json!("web");
        assert_eq!(TermInfo::from_record(&named).unwrap().label(), "web");
        let mut bare = record.clone();
        bare["foreground"] = Value::Null;
        bare["status"] = Value::Null;
        let bare = TermInfo::from_record(&bare).unwrap();
        assert_eq!((bare.label(), bare.status.as_deref()), ("shell", None));
        let mut finished = record.clone();
        finished["state"] = json!("finished");
        assert_eq!(TermInfo::from_record(&finished), None);
        let mut overlay = record.clone();
        overlay["labels"] = json!({"app": "koalaty", "role": "nvim", "space": "box/sp2"});
        let overlay = TermInfo::from_record(&overlay).unwrap();
        assert_eq!((overlay.role.as_deref(), overlay.space.as_deref()), (Some("nvim"), Some("box/sp2")));
        // Another program's `role` label does not make an overlay.
        let mut foreign = record.clone();
        foreign["labels"] = json!({"role": "nvim", "space": "sp1"});
        assert_eq!(TermInfo::from_record(&foreign).unwrap().role, None);
    }

    #[test]
    fn blocked_agents_come_first() {
        let mut order = [None, Some("working"), Some("blocked"), Some("idle"), Some("done")];
        order.sort_by_key(|s| std::cmp::Reverse(urgency(*s)));
        assert_eq!(order, [Some("blocked"), Some("done"), Some("working"), Some("idle"), None]);
    }

    #[test]
    fn worktrees_are_listed_under_their_main_checkout() {
        let machines = ["", "", "", "", "box", ""];
        let checkouts = [
            Some(("/w/alpha", "/wt/alpha/login")),
            Some(("/w/koalaty", "/w/koalaty")),
            Some(("/w/alpha", "/w/alpha")),
            None,
            Some(("/w/alpha", "/wt/alpha/remote")),
            Some(("/w/alpha", "/wt/alpha/fix")),
        ];
        // The two local worktrees follow alpha. The one on box has no main checkout there and stays.
        assert_eq!(nest(&machines, &checkouts), [(1, false), (2, false), (0, true), (5, true), (3, false), (4, false)]);
        // Two spaces in the main checkout: the worktrees come under the first.
        let twice = [Some(("/r", "/r")), Some(("/r", "/r")), Some(("/r", "/wt/x"))];
        assert_eq!(nest(&["", "", ""], &twice), [(0, false), (2, true), (1, false)]);
    }

    #[test]
    fn an_agent_is_done_until_someone_looked() {
        let agent = |word: &str, turn: u64, seen: Option<&str>| {
            let mut record =
                json!({"address": "t1", "state": "live", "status": {"state": word}, "turn": turn, "labels": {}});
            if let Some(seen) = seen {
                record["labels"]["herdr.seen"] = json!(seen);
            }
            TermInfo::from_record(&record).unwrap().shown()
        };
        assert_eq!(
            (agent("working", 3, Some("3")), agent("blocked", 3, Some("3")), agent("error", 0, None)),
            (Some("working"), Some("blocked"), Some("blocked"))
        );
        // The turn went past what a person saw: done. Seen on any client: idle.
        assert_eq!(
            (
                agent("idle", 3, Some("2")),
                agent("done", 3, Some("2")),
                agent("done", 3, Some("3")),
                agent("idle", 0, Some("0"))
            ),
            (Some("done"), Some("done"), Some("idle"), Some("idle"))
        );
        // Without the label the program's own word counts.
        assert_eq!((agent("done", 3, None), agent("idle", 3, None)), (Some("done"), Some("idle")));
        let shell = TermInfo::from_record(&json!({"address": "t1", "state": "live"})).unwrap();
        assert_eq!((shell.shown(), shell.pinned()), (None, false));
        let pinned =
            TermInfo::from_record(&json!({"address": "t1", "state": "live", "labels": {"herdr.pinned": "1"}})).unwrap();
        assert!(pinned.pinned());
    }
}
