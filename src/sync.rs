//! Keeps the state and the shared documents in step. Koalaty and the Herdr
//! app both write a machine's `herdr-app` document. A change here is
//! written with the version last read. When the core holds a newer one,
//! it is read, merged with what changed here, and written again only if
//! the merge differs from it. Reads and writes run apart from the event
//! loop: a document on another machine takes a moment to reach.

use crate::actions::Job;
use crate::app::{App, Slot, TermInfo};
use crate::compat;
use crate::core::{self, Core};
use crate::keys::Mode;
use crate::migrate::{self, Placed};
use crate::shared::{self, DOC, Document, LAUNCH_LABEL, SEEN_LABEL, SPACE_LABEL, TAB_LABEL, on};
use crate::state::{LOCAL, Node, State, Tab, fresh_id, local, machine_of, qualify};
use crate::store::{self, Private};
use anyhow::{Result, bail};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

/// How long a pane's terminal may be missing from the live ones before the core is asked about it.
const MISSING: Duration = Duration::from_secs(2);
/// How long a labelled terminal may be without a pane before koalaty gives
/// it one. The client that started it writes its pane within that time.
const STRAY: Duration = Duration::from_secs(3);
/// How long a terminal that carries `herdr.launch` may be without a pane.
/// The app sets the label on a terminal it starts and puts the pane in once
/// the start has answered, which takes up to this long on a slow machine
/// (the reply timeout of its launch commands). The app never clears the
/// label, so such a terminal that loses its pane later waits this long too.
const LAUNCHING: Duration = Duration::from_secs(45);
const RETRY: Duration = Duration::from_secs(5);

/// How one read or write of a shared document ended.
pub enum DocOutcome {
    Read(Value, u64),
    Written(Document, u64),
    /// Someone wrote first. This is what the core holds now.
    Conflict(Value, u64),
    Failed(String),
}

/// What is said about a document koalaty cannot read. `why` is the reason `Document::parse` gave.
pub fn unreadable(machine: &str, why: &str) -> String {
    format!(
        "the layout of {} has a shape koalaty cannot read ({why}). It is left as it is",
        crate::ops::machine_label(machine)
    )
}

/// The document to write for a machine: what the state says, when that
/// differs from `base`, the document as last read. None when nothing changed here.
pub fn pending(state: &State, machine: &str, base: &Document) -> Option<Document> {
    Some(Document::capture(state, machine, Some(base))).filter(|wanted| wanted != base)
}

/// What a machine's spaces are once the core's copy `theirs` arrived:
/// theirs, with what changed here since `base` merged into it.
pub fn merged(state: &State, machine: &str, base: &Document, theirs: &Document) -> Document {
    match pending(state, machine, base) {
        Some(ours) => shared::merge(base, &ours, theirs),
        None => theirs.clone(),
    }
}

/// What to do next about a machine's document.
#[derive(Debug, PartialEq)]
pub enum Step {
    Read,
    Write(Document),
    Nothing,
}

/// Decides between a read, a write and nothing for a machine's document.
/// This is the only place a write of the TUI comes from. `read_only` says
/// the machine's core is one koalaty writes no layout on.
pub fn step(slot: &Slot, read_only: bool, state: &State, machine: &str) -> Step {
    match (&slot.base, slot.stale) {
        // Nothing is written before a copy is known, or over a version that was not read.
        (None, _) | (_, true) => Step::Read,
        // A document koalaty cannot read is not written over.
        (Some(_), false) if slot.error.is_some() => Step::Nothing,
        // Nor is any layout on a core of a series koalaty does not know.
        (Some(_), false) if read_only => Step::Nothing,
        (Some(base), false) => pending(state, machine, base).map_or(Step::Nothing, Step::Write),
    }
}

/// The terminals placed here since `base` that the merge left without a
/// pane: the app closed their tab or space meanwhile. Addresses as the document names them.
pub fn orphaned(base: &Document, ours: &Document, merged: &Document) -> Vec<String> {
    let placed = |document: &Document| {
        document.placed().into_iter().map(|(address, _, _)| address.to_string()).collect::<HashSet<_>>()
    };
    let (before, after) = (placed(base), placed(merged));
    let mut gone: Vec<String> =
        placed(ours).into_iter().filter(|address| !before.contains(address) && !after.contains(address)).collect();
    gone.sort();
    gone
}

/// Why koalaty writes no layout on a machine: the reason of `compat::read_only`
/// for the core there. This machine's core gave its version in `hello`,
/// another machine's is in `machine.list`. A machine whose version the core
/// does not know is written as before.
pub async fn read_only(core: &Core, machine: &str) -> Option<String> {
    if machine == LOCAL {
        return core.hello.read_only.clone();
    }
    let listed = core.call("machine.list", json!({})).await.ok()?;
    let found = listed["machines"].as_array()?.iter().find(|known| known["name"] == machine)?;
    remote_read_only(machine, found["version"].as_str().unwrap_or(""))
}

fn remote_read_only(machine: &str, version: &str) -> Option<String> {
    if version.is_empty() {
        return None;
    }
    compat::read_only(&format!("herdr-core {version} on {machine}"), version)
}

async fn read(core: &Core, machine: &str) -> Result<(Value, u64)> {
    let doc = core.call("doc.get", json!({"name": DOC, "on": on(machine)})).await?;
    let Some(version) = doc["version"].as_u64() else { bail!("the layout document has no version") };
    Ok((doc["value"].clone(), version))
}

/// Writes `write` if the document is still at `version`, or reads it.
pub async fn round(core: &Core, machine: &str, version: u64, write: Option<Document>) -> DocOutcome {
    let failed = |e: anyhow::Error| DocOutcome::Failed(format!("{e:#}"));
    let Some(document) = write else {
        return read(core, machine).await.map_or_else(failed, |(value, version)| DocOutcome::Read(value, version));
    };
    let params = json!({"name": DOC, "on": on(machine), "version": version, "value": document.value()});
    match core.call("doc.set", params).await {
        Ok(reply) => match reply["version"].as_u64() {
            Some(version) => DocOutcome::Written(document, version),
            None => DocOutcome::Failed("the layout write gave no version".into()),
        },
        Err(e) if core::kind(&e) == "conflict" => {
            read(core, machine).await.map_or_else(failed, |(value, version)| DocOutcome::Conflict(value, version))
        }
        Err(e) => failed(e),
    }
}

/// Adds spaces to a machine's document, reading and writing until no one wrote in between.
pub async fn write_spaces(core: &Core, machine: &str, change: impl Fn(&Document) -> Document) -> Result<Document> {
    if let Some(why) = read_only(core, machine).await {
        bail!("{why}");
    }
    for _ in 0..5 {
        let (value, version) = read(core, machine).await?;
        let existing = match Document::parse(&value) {
            Ok(existing) => existing,
            Err(why) => bail!("{}", unreadable(machine, &why)),
        };
        let wanted = change(&existing);
        if wanted == existing {
            return Ok(wanted);
        }
        match round(core, machine, version, Some(wanted)).await {
            DocOutcome::Written(written, _) => return Ok(written),
            DocOutcome::Failed(why) => bail!("{why}"),
            DocOutcome::Read(..) | DocOutcome::Conflict(..) => {}
        }
    }
    bail!("the layout document of {} keeps changing", crate::ops::machine_label(machine))
}

impl App {
    /// Why koalaty writes no layout on a machine. See `read_only`.
    pub fn read_only(&self, machine: &str) -> Option<String> {
        if machine == LOCAL {
            return self.core.hello.read_only.clone();
        }
        let known = self.machines.iter().find(|known| known.name == machine)?;
        remote_read_only(machine, &known.version)
    }

    pub fn machine_online(&self, machine: &str) -> bool {
        machine == LOCAL || self.machines.iter().any(|m| m.name == machine && m.state == "connected")
    }

    /// Tells each terminal which pane shows it.
    pub fn reindex(&mut self) {
        let mut placed: HashMap<String, (String, String)> = HashMap::new();
        for space in &self.state.spaces {
            for (pane, address) in space.terminals() {
                placed.insert(address.to_string(), (pane.to_string(), space.id.clone()));
            }
        }
        for term in self.terms.iter_mut().filter(|term| term.role.is_none()) {
            let found = placed.remove(&term.address);
            (term.pane, term.space) = (found.as_ref().map(|f| f.0.clone()), found.map(|f| f.1));
        }
    }

    // ---- koalaty's own document ----

    /// Reads koalaty's own document and each machine's last known layout.
    /// An older document is converted first.
    pub async fn load(&mut self) -> Result<()> {
        let doc = self.core.call("doc.get", json!({"name": store::DOC})).await?;
        self.private_version = doc["version"].as_u64().unwrap_or(0);
        let value = &doc["value"];
        let private = if migrate::needed(value) {
            self.convert(value).await?
        } else if value.is_null() {
            Private::default()
        } else {
            match serde_json::from_value::<Private>(value.clone()) {
                Ok(private) => private,
                // Starting empty would write over it.
                Err(e) => bail!("the saved document {} is unreadable: {e}", store::DOC),
            }
        };
        log_info!(
            "read {} at version {}: {} spaces in its order",
            store::DOC,
            self.private_version,
            private.order.len()
        );
        self.unconverted = private.unconverted.clone();
        self.state = private.restore();
        if let Some(said) = self.core.hello.read_only.clone().or_else(|| self.core.hello.notice.clone()) {
            self.say(said);
        }
        for (machine, value) in &private.cache {
            let slot = self.slots.entry(machine.clone()).or_default();
            (slot.base, slot.stale) = (Document::read(value), true);
        }
        // This machine's document is read before the first frame. The others follow.
        let outcome = round(&self.core, LOCAL, 0, None).await;
        if let DocOutcome::Failed(why) = &outcome {
            bail!("cannot read this machine's layout: {why}");
        }
        self.slots.entry(LOCAL.to_string()).or_default();
        self.on_doc(LOCAL.to_string(), outcome).await;
        private.arrange(&mut self.state);
        self.loaded = true;
        Ok(())
    }

    /// Writes koalaty's own document when it changed, and starts whatever
    /// the shared documents need.
    pub async fn save(&mut self) {
        self.reindex();
        if !self.loaded {
            return;
        }
        let cache: BTreeMap<String, Value> = self
            .slots
            .iter()
            .filter_map(|(machine, slot)| Some((machine.clone(), slot.base.as_ref()?.value())))
            .collect();
        let private = Private::capture(&self.state, cache, self.unconverted.clone());
        match serde_json::to_value(&private) {
            Ok(value) if value != self.private_written => self.write_private(value).await,
            Ok(_) => {}
            Err(e) => self.say(format!("cannot save: {e}")),
        }
        self.flush();
    }

    async fn write_private(&mut self, value: Value) {
        for _ in 0..2 {
            let params = json!({"name": store::DOC, "value": value, "version": self.private_version});
            match self.core.call("doc.set", params).await {
                Ok(reply) => {
                    self.private_version = reply["version"].as_u64().unwrap_or(self.private_version + 1);
                    self.private_written = value;
                    return;
                }
                // Only this client writes it: take the version number and write again.
                Err(_) => match self.core.call("doc.get", json!({"name": store::DOC})).await {
                    Ok(doc) => self.private_version = doc["version"].as_u64().unwrap_or(0),
                    Err(e) => return self.say(format!("cannot save: {e:#}")),
                },
            }
        }
        log_warn!("{} was not saved: its version changed twice while it was written", store::DOC);
        self.say("cannot save: the state document keeps changing");
    }

    // ---- shared documents ----

    /// Starts a read or a write for every machine that needs one.
    pub fn flush(&mut self) {
        let machines: Vec<String> = self.slots.keys().cloned().collect();
        for machine in machines {
            let Some(slot) = self.slots.get(&machine) else { continue };
            if slot.busy || slot.retry.is_some_and(|at| Instant::now() < at) || !self.machine_online(&machine) {
                continue;
            }
            let write = match step(slot, self.read_only(&machine).is_some(), &self.state, &machine) {
                Step::Read => None,
                Step::Write(wanted) => Some(wanted),
                Step::Nothing => continue,
            };
            let version = slot.version;
            let Some(slot) = self.slots.get_mut(&machine) else { continue };
            (slot.busy, slot.stale) = (true, false);
            let named = crate::ops::machine_label(&machine);
            match &write {
                Some(_) => log_debug!("layout of {named}: writing over version {version}"),
                None => log_debug!("layout of {named}: reading, version {version} is known"),
            }
            let (core, done) = (self.core.clone(), self.jobs_tx.clone());
            tokio::spawn(async move {
                let outcome = round(&core, &machine, version, write).await;
                let _ = done.send(Job::Doc { machine, outcome });
            });
        }
    }

    /// Takes the result of a read or a write.
    pub async fn on_doc(&mut self, machine: String, outcome: DocOutcome) {
        self.dirty = true;
        let slot = self.slots.entry(machine.clone()).or_default();
        (slot.busy, slot.retry) = (false, None);
        let named = crate::ops::machine_label(&machine);
        match &outcome {
            DocOutcome::Written(_, version) => log_debug!("layout of {named}: written as version {version}"),
            DocOutcome::Read(_, version) => {
                log_debug!("layout of {named}: read version {version}, version {} was known", slot.version)
            }
            DocOutcome::Conflict(_, version) => {
                log_info!("layout of {named}: someone wrote first. Merging with version {version}")
            }
            DocOutcome::Failed(why) => log_warn!("layout of {named}: {why}. Trying again in {} s", RETRY.as_secs()),
        }
        match outcome {
            DocOutcome::Written(document, version) => {
                (slot.base, slot.version, slot.error) = (Some(document), version, None)
            }
            DocOutcome::Read(value, version) | DocOutcome::Conflict(value, version) => match Document::parse(&value) {
                Ok(theirs) => {
                    slot.error = None;
                    self.absorb(&machine, theirs, version).await;
                }
                Err(reason) => {
                    let why = unreadable(&machine, &reason);
                    let told = slot.error.is_some();
                    (slot.version, slot.error) = (version, Some(why.clone()));
                    if !told {
                        log_warn!("{why}");
                        self.say(why);
                    }
                }
            },
            DocOutcome::Failed(_) => (slot.stale, slot.retry) = (true, Some(Instant::now() + RETRY)),
        }
        self.label_placed(&machine);
        self.save().await;
    }

    /// Takes what the core holds for a machine: merges it with what changed
    /// here since the last read, and shows the result.
    async fn absorb(&mut self, machine: &str, theirs: Document, version: u64) {
        let base = self.slots.get(machine).and_then(|slot| slot.base.clone());
        let first = base.is_none();
        let base = base.unwrap_or_default();
        let known: HashSet<String> = self.state.spaces.iter().map(|s| s.id.clone()).collect();
        let ours = Document::capture(&self.state, machine, Some(&base));
        let merged = merged(&self.state, machine, &base, &theirs);
        // The app closed a space or tab while a terminal was placed in it here.
        // Closing ends the terminals, so this one ends too.
        let ended: Vec<String> =
            orphaned(&base, &ours, &merged).iter().map(|address| qualify(address, machine)).collect();
        if ours != base {
            let kept = if merged == theirs { "theirs has all of it" } else { "merged into theirs" };
            log_info!("layout of {}: changes here met version {version}: {kept}", crate::ops::machine_label(machine));
        }
        if !ended.is_empty() {
            log_info!("ending {}: the tab or space they were placed in was closed by another client", ended.join(", "));
            let core = self.core.clone();
            tokio::spawn(async move {
                for address in ended {
                    let _ = core.call("terminal.kill", json!({"terminal": address})).await;
                }
            });
        }
        let gone = merged.apply(&mut self.state, machine);
        let slot = self.slots.entry(machine.to_string()).or_default();
        (slot.base, slot.version, slot.stale) = (Some(theirs), version, false);
        for id in &gone {
            self.forget_space(id);
        }
        let made: Vec<String> = self
            .state
            .spaces
            .iter()
            .filter(|s| s.machine == machine && !known.contains(&s.id))
            .map(|s| self.space_name(s))
            .collect();
        if !first && !made.is_empty() {
            self.say(format!("{} is ready", made.join(", ")));
            self.preload_nvim().await;
        }
        if self.state.active().is_none() {
            self.state.active_space = self.space_after(&[]);
        }
        self.reindex();
        self.sync_views().await;
        self.refocus().await;
        if self.mode == Mode::Input && self.focus().is_none() {
            self.set_mode(Mode::Normal);
        }
    }

    /// Drops what koalaty remembers about a space that is gone.
    pub fn forget_space(&mut self, id: &str) {
        self.history.forget(|l| l.space == id);
        self.git.remove(id);
        self.state.recent.retain(|known| known != id);
    }

    /// Writes the labels of the terminals a machine's document places:
    /// which space and tab each is in, and for Ovis what those are called.
    /// Only labels that differ are sent. They go out after the document is
    /// written, so no other client takes a new terminal for one without a pane.
    fn label_placed(&mut self, machine: &str) {
        // They are the layout too: none are written where the document is not.
        if self.read_only(machine).is_some() {
            return;
        }
        let Some(base) = self.slots.get(machine).and_then(|slot| slot.base.as_ref()) else { return };
        let mut calls = Vec::new();
        for (address, space, tab) in base.placed() {
            let full = qualify(address, machine);
            let mut wanted = vec![(SPACE_LABEL, space.to_string()), (TAB_LABEL, tab.to_string())];
            if self.config.ovis && machine == LOCAL {
                let found = self.state.space(space);
                let name = found.and_then(|s| s.tabs.iter().find(|t| t.id == tab)).map_or("", |t| t.name.as_str());
                wanted.push(("ovis.workspace", found.map(|space| self.space_name(space)).unwrap_or_default()));
                wanted.push(("ovis.tab", name.to_string()));
            }
            let Some(term) = self.terms.iter_mut().find(|term| term.address == full) else { continue };
            let mut labels = Map::new();
            for (key, value) in wanted {
                if term.label_value(key) != value {
                    term.labels.insert(key.to_string(), value.clone());
                    labels.insert(key.to_string(), Value::String(value));
                }
            }
            if !labels.is_empty() {
                calls.push(json!({"terminal": full, "labels": labels}));
            }
        }
        if calls.is_empty() {
            return;
        }
        let core = self.core.clone();
        tokio::spawn(async move {
            for params in calls {
                let _ = core.call("terminal.label", params).await;
            }
        });
    }

    // ---- terminals ----

    /// The folder a space is in now: where the focused pane of its tab is,
    /// else the folder the space was made in. Empty when neither is known.
    pub(crate) async fn space_folder(&self, space: &str) -> String {
        let Some(found) = self.state.space(space) else { return String::new() };
        let here = match found.tab().and_then(|tab| self.term_of_pane(&tab.focus)) {
            Some(term) => {
                let at = crate::info::Whereabouts {
                    machine: found.machine.clone(),
                    running: term.running.clone(),
                    pid: term.pid,
                    started: term.cwd.clone(),
                    home: String::new(),
                };
                crate::info::folder(&self.core, &at).await.ok().filter(|folder| !folder.is_empty())
            }
            None => None,
        };
        here.unwrap_or_else(|| found.path.clone())
    }

    /// Starts a terminal for a space, in the folder its focused pane is in
    /// now, as the Herdr app does. A space without a pane uses its own
    /// folder. The pane goes into the layout right after, and the space
    /// and tab labels once that is written.
    pub async fn start_terminal(&mut self, space: &str, program: Option<String>) -> Result<String> {
        let Some(found) = self.state.space(space) else { bail!("no such space") };
        let machine = found.machine.clone();
        if !self.machine_online(&machine) {
            bail!("{machine} is offline");
        }
        match self.slots.get(&machine) {
            Some(slot) if slot.error.is_some() => bail!("{}", slot.error.clone().unwrap_or_default()),
            Some(slot) if slot.base.is_some() => {}
            _ => bail!("the layout of {} is not read yet. Try again in a moment", crate::ops::machine_label(&machine)),
        }
        if let Some(why) = self.read_only(&machine) {
            bail!("{why}");
        }
        let main = self.geometry().main;
        let folder = self.space_folder(space).await;
        let Some(found) = self.state.space(space) else { bail!("no such space") };
        let params = json!({
            "argv": [],
            "line": program,
            "cwd": Some(&folder).filter(|p| !p.is_empty()),
            "on": on(&machine),
            "labels": {SEEN_LABEL: "0"},
            // Agents in the pane use these to open tabs beside themselves (see `koalaty --skill`).
            "env": {"KOALATY_SPACE": found.local_id()},
            "keep": program.is_none(),
            "no_parent": true,
            "size": {"cols": main.width.max(1), "rows": main.height.max(1)},
        });
        let record = self.core.call("terminal.run", params).await?;
        let Some(address) = record["address"].as_str().map(String::from) else {
            bail!("the core started a terminal without an address");
        };
        // The `created` event fills in the rest.
        if !self.terms.iter().any(|t| t.address == address) {
            let known = TermInfo::from_record(&record);
            self.terms.push(known.unwrap_or(TermInfo { address: address.clone(), ..TermInfo::default() }));
        }
        Ok(address)
    }

    /// Adds a tab with one new terminal to a space. A shown tab goes after
    /// the one on screen, another to the end. `program` defaults to the
    /// space's command. Returns the pane id.
    pub async fn new_tab(&mut self, space: &str, program: Option<String>, name: &str, show: bool) -> Result<String> {
        let Some(found) = self.state.space(space) else { bail!("no such space") };
        let machine = found.machine.clone();
        let program = program.or_else(|| Some(found.command.clone()).filter(|command| !command.is_empty()));
        let address = self.start_terminal(space, program).await?;
        let (tab, pane) = (qualify(&fresh_id("tb"), &machine), qualify(&fresh_id("p"), &machine));
        let Some(found) = self.state.space_mut(space) else { bail!("no such space") };
        let tab = Tab::new(&tab, name, Node::block(&pane, &address));
        if show {
            let at = if found.tabs.is_empty() { 0 } else { (found.active_tab + 1).min(found.tabs.len()) };
            found.tabs.insert(at, tab);
            found.active_tab = at;
        } else {
            found.tabs.push(tab);
        }
        self.reindex();
        Ok(pane)
    }

    /// Looks after the panes: takes out those whose terminal ended, and
    /// gives a pane to live terminals that carry a space label and have none.
    pub async fn tend(&mut self) {
        self.reindex();
        let live: HashSet<&str> = self.terms.iter().map(|t| t.address.as_str()).collect();
        let mut shown = HashSet::new();
        let mut ask = None;
        let online: HashSet<String> = self
            .state
            .spaces
            .iter()
            .map(|s| s.machine.clone())
            .filter(|machine| self.machine_online(machine))
            .collect();
        for space in self.state.spaces.iter().filter(|s| online.contains(&s.machine)) {
            for (pane, address) in space.terminals() {
                shown.insert(address.to_string());
                if live.contains(address) {
                    self.missing.remove(address);
                } else if self.missing.entry(address.to_string()).or_insert_with(Instant::now).elapsed() > MISSING {
                    ask = Some((pane.to_string(), address.to_string()));
                }
            }
        }
        self.missing.retain(|address, _| shown.contains(address));
        if let Some((pane, address)) = ask {
            self.check_missing(&pane, &address).await;
        }
        let ready = |machine: &str| {
            self.read_only(machine).is_none()
                && self.machine_online(machine)
                && self.slots.get(machine).is_some_and(|s| s.base.is_some() && !s.busy && !s.stale && s.error.is_none())
        };
        let stray = |t: &&TermInfo| {
            t.role.is_none()
                && t.pane.is_none()
                && !t.label_value(SPACE_LABEL).is_empty()
                && ready(machine_of(&t.address))
        };
        let wait = |t: &TermInfo| if t.label_value(LAUNCH_LABEL).is_empty() { STRAY } else { LAUNCHING };
        let strays: Vec<(String, Duration)> =
            self.terms.iter().filter(stray).map(|t| (t.address.clone(), wait(t))).collect();
        self.strays.retain(|address, _| strays.iter().any(|(known, _)| known == address));
        let mut due = None;
        for (address, wait) in strays {
            if self.strays.entry(address.clone()).or_insert_with(Instant::now).elapsed() > wait {
                due = Some(address);
            }
        }
        if let Some(address) = due {
            self.strays.remove(&address);
            let adopted = self.adopt(&address).await;
            if self.report(adopted) == Some(true) {
                self.changed().await;
            }
        }
    }

    /// Asks the core about a pane's terminal that is not among the live
    /// ones. An ended one takes its pane with it.
    async fn check_missing(&mut self, pane: &str, address: &str) {
        self.missing.insert(address.to_string(), Instant::now());
        match self.core.call("terminal.get", json!({"terminal": address})).await {
            Ok(record) if matches!(record["reason"].as_str(), Some("exited" | "killed")) => self.drop_pane(pane).await,
            Ok(record) => {
                if let Some(known) = TermInfo::from_record(&record) {
                    self.terms.push(known);
                }
            }
            Err(e) if core::kind(&e) == "not_found" => self.drop_pane(pane).await,
            // A failed lookup does not say the program ended.
            Err(_) => {}
        }
    }

    /// Gives a labelled terminal a pane, the way the Herdr app does. The
    /// core is asked first: a listing from just before it ended still shows it running.
    async fn adopt(&mut self, address: &str) -> Result<bool> {
        let record = self.core.call("terminal.get", json!({"terminal": address})).await?;
        let machine = machine_of(address).to_string();
        let label = |key: &str| {
            record["labels"][key].as_str().filter(|value| !value.is_empty()).map(|id| qualify(id, &machine))
        };
        let (Some(space), "live") = (label(SPACE_LABEL), record["state"].as_str().unwrap_or("")) else {
            return Ok(false);
        };
        if record["keep"].as_bool() != Some(true) {
            self.core.call("terminal.keep", json!({"terminal": address, "keep": true})).await?;
        }
        let folder = record["foreground"]["cwd"].as_str().or(record["cwd"].as_str()).unwrap_or("");
        Ok(shared::adopt(&mut self.state, address, &space, label(TAB_LABEL).as_deref(), folder))
    }

    // ---- an older state ----

    /// Converts an older `koalaty` document. A copy of it is kept first.
    async fn convert(&mut self, old: &Value) -> Result<Private> {
        let backup = self.core.call("doc.get", json!({"name": migrate::BACKUP})).await?;
        if backup["value"].is_null() {
            let params = json!({"name": migrate::BACKUP, "value": old, "version": backup["version"]});
            self.core.call("doc.set", params).await?;
        }
        let mut private = migrate::private_of(old);
        let spaces = migrate::old_spaces(old);
        self.convert_spaces(&mut private, &spaces).await?;
        // Overlays name their space by its id, which carries the machine now.
        // They are in no pane, so the labels that would give them one go.
        for term in self.terms.iter().filter(|t| t.role.is_some()) {
            let mut labels = Map::new();
            let machine = spaces
                .iter()
                .find(|s| s["id"].as_str() == term.space.as_deref())
                .map(|s| s["machine"].as_str().unwrap_or(""));
            if let (Some(machine), Some(space)) = (machine, &term.space)
                && qualify(space, machine) != *space
            {
                labels.insert("space".into(), json!(qualify(space, machine)));
            }
            for key in [SPACE_LABEL, TAB_LABEL, "ovis.workspace", "ovis.tab"] {
                if !term.label_value(key).is_empty() {
                    labels.insert(key.into(), json!(""));
                }
            }
            if !labels.is_empty() {
                let _ = self.core.call("terminal.label", json!({"terminal": term.address, "labels": labels})).await;
            }
        }
        let records = self.core.call("terminal.list", json!({})).await?;
        self.set_terms(&records["terminals"]);
        Ok(private)
    }

    /// Writes old spaces into the shared documents of the machines that
    /// can be reached, and labels their terminals. Safe to run again.
    async fn convert_spaces(&mut self, private: &mut Private, spaces: &[Value]) -> Result<()> {
        let old =
            |t: &&TermInfo| t.label_value("app") == "koalaty" && t.role.is_none() && !t.label_value("pane").is_empty();
        let live: Vec<Placed> = self
            .terms
            .iter()
            .filter(old)
            .map(|t| Placed { address: t.address.clone(), pane: t.label_value("pane").to_string() })
            .collect();
        let home = std::env::home_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let converted = migrate::convert(spaces, &live, &|machine| self.machine_online(machine), &home);
        for (machine, shared) in &converted.documents {
            let written =
                write_spaces(&self.core, machine, |existing| migrate::into_document(existing, shared)).await?;
            private.cache.insert(machine.clone(), written.value());
        }
        for (address, space, tab) in &converted.labels {
            let labels = json!({SPACE_LABEL: local(space, machine_of(address)), TAB_LABEL: tab});
            let _ = self.core.call("terminal.label", json!({"terminal": address, "labels": labels})).await;
        }
        private.shown_tabs.extend(converted.shown_tabs);
        private.tabs.extend(converted.tabs);
        private.unconverted = converted.unconverted;
        Ok(())
    }

    /// Converts the old spaces of a machine that was offline until now.
    pub async fn convert_waiting(&mut self) {
        let waiting = |space: &Value| self.machine_online(space["machine"].as_str().unwrap_or(""));
        if !self.unconverted.iter().any(waiting) {
            return;
        }
        let records = self.core.call("terminal.list", json!({})).await;
        if let Some(records) = self.report(records) {
            self.set_terms(&records["terminals"]);
        }
        let mut private = Private::default();
        let spaces = self.unconverted.clone();
        let converted = self.convert_spaces(&mut private, &spaces).await;
        if self.report(converted).is_none() {
            return;
        }
        self.unconverted = private.unconverted;
        for machine in private.cache.keys() {
            self.slots.entry(machine.clone()).or_default().stale = true;
        }
        self.save().await;
    }
}

#[cfg(test)]
mod tests;
