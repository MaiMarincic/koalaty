//! The panels: lists to search and pick from. `s` and a letter opens one:
//! everything, agents, the spaces by machine. `g p` lists the spaces, last
//! used first. The key settings are a panel too.

use crate::actions::ctrl;
use crate::app::{App, urgency};
use crate::keys::{self, COMMANDS};
use crate::modal::{Intent, Item, Modal, Picker};
use crate::ops::machine_label;
use crate::state::{LOCAL, Space};
use anyhow::{Result, bail};

impl App {
    /// The branch a space's folder is on, as git says. Empty outside git.
    pub fn branch_of(&self, space: &Space) -> String {
        self.git.get(&space.id).map(|g| g.branch.clone()).unwrap_or_default()
    }

    /// What a space is called in a list: its name, with the machine when it is another one.
    fn place_name(&self, space: &Space) -> String {
        let there = if space.machine == LOCAL { String::new() } else { format!(" @{}", space.machine) };
        format!("{}{there}", self.space_name(space))
    }

    /// The space to open for a set of spaces: the one used last, or the first.
    fn last_used<'a>(&self, spaces: &[&'a Space]) -> Option<&'a Space> {
        let recent = self.state.recent.iter().find_map(|id| spaces.iter().find(|s| s.id == *id));
        recent.or(spaces.first()).copied()
    }

    /// The most urgent agent status among some spaces, and how many agents there wait.
    fn waiting_in(&self, spaces: &[&Space]) -> (Option<String>, usize) {
        let here = |space: &Option<String>| space.as_ref().is_some_and(|id| spaces.iter().any(|s| s.id == *id));
        let statuses = self.terms.iter().filter(|t| here(&t.space)).filter_map(|t| t.shown());
        let worst = statuses.clone().max_by_key(|s| urgency(Some(s))).map(String::from);
        (worst, statuses.filter(|s| urgency(Some(s)) >= 3).count())
    }

    /// The spaces panel: one row per space, most recently used first and
    /// the visible one last, so enter alone goes to the space before.
    pub(crate) fn open_spaces(&mut self) {
        let here = self.state.active_space.clone();
        let mut spaces: Vec<&Space> = self.spaces_by_recency();
        spaces.sort_by_key(|space| Some(&space.id) == here.as_ref());
        let mut items = Vec::new();
        for space in spaces {
            let (dot, waiting) = self.waiting_in(&[space]);
            let tabs = match space.tabs.len() {
                1 => String::new(),
                n => format!("{n} tabs"),
            };
            let parts =
                [self.branch_of(space), tabs, if waiting > 0 { format!("{waiting} waiting") } else { String::new() }];
            items.push(Item {
                label: self.place_name(space),
                detail: parts
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(&crate::icons::spaced()),
                value: space.id.clone(),
                hint: String::new(),
                dot,
                code: String::new(),
            });
        }
        let mut picker = Picker::new("Spaces", items, Intent::Spaces);
        picker.quick = true;
        picker.commands = vec![(ctrl('c'), "new space", "new")];
        self.modal = Some(Modal::Picker(picker));
    }

    /// The projects panel: one row per project, which is a repository with
    /// its worktrees, on every machine. Enter narrows the sidebar to the
    /// row. Space marks rows, and enter then keeps all marked ones.
    pub(crate) fn open_projects(&mut self) {
        let mut names: Vec<String> = Vec::new();
        for space in self.spaces_by_recency() {
            let name = self.project_of(space);
            if !names.contains(&name) {
                names.push(name);
            }
        }
        if names.is_empty() {
            return self.say("no space is open");
        }
        let items = names
            .iter()
            .map(|name| {
                let spaces: Vec<&Space> =
                    self.state.spaces.iter().filter(|space| self.project_of(space) == *name).collect();
                let worktrees =
                    spaces.iter().filter(|s| self.git.get(&s.id).is_some_and(|git| git.top != git.repo)).count();
                let mut machines: Vec<&str> =
                    spaces.iter().map(|s| s.machine.as_str()).filter(|m| *m != LOCAL).collect();
                machines.dedup();
                let (dot, _) = self.waiting_in(&spaces);
                let count = |n: usize, one: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") };
                let mut parts = vec![count(spaces.len(), "space")];
                if worktrees > 0 {
                    parts.push(count(worktrees, "worktree"));
                }
                parts.extend(machines.iter().map(|m| format!("@{m}")));
                Item {
                    label: name.clone(),
                    detail: parts.join(&crate::icons::spaced()),
                    value: name.clone(),
                    hint: String::new(),
                    dot,
                    code: String::new(),
                }
            })
            .collect();
        let mut picker = Picker::new(
            &format!("Projects {} space marks, enter narrows the sidebar", crate::icons::get().separator),
            items,
            Intent::Scope,
        );
        picker.marks = Some(self.state.scope.iter().filter(|name| names.contains(name)).cloned().collect());
        self.modal = Some(Modal::Picker(picker));
    }

    /// The navigator: the spaces, machine by machine, in the sidebar's
    /// order. Rows carry codes. It opens on the space before this one, so
    /// enter alone flips back.
    pub(crate) fn open_navigator(&mut self) {
        let previous = self.history.peek_previous();
        let mut groups: Vec<(String, Vec<&Space>)> = Vec::new();
        for group in self.groups() {
            let offline = if self.machine_online(&group.machine) { "" } else { " (offline)" };
            let label = format!("{} {}{offline}", self.machine_icon(&group.machine), machine_label(&group.machine));
            groups.push((label, group.spaces));
        }
        if groups.is_empty() {
            return self.say("no space is open");
        }
        let mut items = Vec::new();
        let mut selected = 0;
        // Rows carry codes: group, then space. `23` is the third space in the second group.
        for (m, (label, spaces)) in groups.into_iter().enumerate() {
            let recent = self.last_used(&spaces).map_or(String::new(), |s| s.id.clone());
            items.push(Item { label, value: recent, code: format!("{}", m + 1), ..Item::default() });
            for (s, space) in spaces.into_iter().enumerate() {
                let counts = self.git.get(&space.id).map_or([0, 0], |g| [g.added, g.deleted]);
                let diff: Vec<String> = [("+", counts[0]), ("-", counts[1])]
                    .iter()
                    .filter(|(_, n)| *n > 0)
                    .map(|(sign, n)| format!("{sign}{n}"))
                    .collect();
                if previous.as_ref().is_some_and(|p| p.space == space.id) {
                    selected = items.len();
                }
                items.push(Item {
                    label: format!("  {}", self.space_name(space)),
                    detail: self.branch_of(space),
                    value: space.id.clone(),
                    hint: diff.join(" "),
                    dot: self.space_status(&space.id).map(String::from),
                    code: format!("{}{}", m + 1, s + 1),
                });
            }
        }
        let mut picker = Picker::new("Go to", items, Intent::Goto);
        picker.filter.hint = "type to filter, or the digits of a row".into();
        picker.selected = selected;
        self.modal = Some(Modal::Picker(picker));
    }

    /// Everything there is to go to: every pane of every space, most recently
    /// used first and this space last, so enter alone goes to the space before.
    pub(crate) fn open_search_all(&mut self) {
        let here = self.state.active_space.clone();
        let mut spaces: Vec<&Space> = self.spaces_by_recency();
        spaces.sort_by_key(|space| Some(&space.id) == here.as_ref());
        let mut items = Vec::new();
        for space in spaces {
            let place = self.place_name(space);
            for (index, tab) in space.tabs.iter().enumerate() {
                for pane in tab.layout.panes() {
                    let term = self.term_of_pane(pane);
                    let program = term.map_or("starting", |t| t.label()).to_string();
                    let parts = [tab.name.clone(), program, self.agent_title(pane)];
                    let several = space.tabs.len() > 1;
                    let hint = if several { format!("tab {}", index + 1) } else { String::new() };
                    items.push(Item {
                        label: place.clone(),
                        detail: parts
                            .into_iter()
                            .filter(|part| !part.is_empty())
                            .collect::<Vec<_>>()
                            .join(&crate::icons::spaced()),
                        value: format!("{}|{}|{pane}", space.id, tab.id),
                        hint,
                        dot: term.and_then(|t| t.shown()).map(String::from),
                        code: String::new(),
                    });
                }
            }
        }
        let mut picker = Picker::new("Everything", items, Intent::Goto);
        picker.filter.hint = "a space, program or what an agent is doing".into();
        self.modal = Some(Modal::Picker(picker));
    }

    /// How long an agent has had its status: `<1m`, `5m`, `2h`, `3d`. Empty when that is not known.
    pub(crate) fn agent_since(&self, agent: &crate::app::Agent) -> String {
        let known = agent.since_ms.map(|ms| std::time::Duration::from_millis(crate::app::now_ms().saturating_sub(ms)));
        let waited = known.or_else(|| self.status_since.get(&agent.address).map(|(_, since)| since.elapsed()));
        let Some(minutes) = waited.map(|d| d.as_secs() / 60) else { return String::new() };
        match minutes {
            0 => "<1m".to_string(),
            1..60 => format!("{minutes}m"),
            60..1440 => format!("{}h", minutes / 60),
            _ => format!("{}d", minutes / 1440),
        }
    }

    /// Every agent in the sidebar's order: pinned, then the ones that need you, done, working and idle.
    pub(crate) fn open_agents(&mut self) {
        self.note_statuses();
        let agents = self.agents();
        if agents.is_empty() {
            return self.say("no agent is running");
        }
        let count = |status: &str| agents.iter().filter(|a| a.status == status).count();
        let title = format!(
            "Agents {0} {1} need you {0} {2} done {0} {3} working",
            crate::icons::get().separator,
            count("blocked"),
            count("done"),
            count("working")
        );
        let items = agents
            .iter()
            .map(|agent| {
                let program = agent.program.as_str();
                let there = if agent.machine == LOCAL { String::new() } else { format!("@{}", agent.machine) };
                let detail = [program, agent.detail.as_str(), if agent.pinned { "pinned" } else { "" }];
                Item {
                    label: format!("{}{there}", agent.space),
                    detail: detail
                        .into_iter()
                        .filter(|part| !part.is_empty())
                        .collect::<Vec<_>>()
                        .join(&crate::icons::spaced()),
                    value: agent.pane.clone(),
                    hint: format!("{} {}", crate::app::section(agent.status).to_lowercase(), self.agent_since(agent)),
                    dot: Some(agent.status.to_string()),
                    code: String::new(),
                }
            })
            .collect();
        let mut picker = Picker::new(&title, items, Intent::GoToPane);
        picker.quick = true;
        self.modal = Some(Modal::Picker(picker));
    }

    // ---- keys ----

    /// The keys of normal mode: every command with its key. Enter on a row asks for a new one.
    pub(crate) fn open_key_settings(&mut self, select: usize) {
        let keymap = &self.config.keymap;
        let items: Vec<Item> = COMMANDS
            .iter()
            .enumerate()
            .map(|(index, command)| {
                let current = keymap.keys(index);
                let detail = match (current == command.key, command.key.is_empty()) {
                    (true, _) => String::new(),
                    (false, true) => "changed. no key by default".to_string(),
                    (false, false) => format!("changed. default {}", keys::show_keys(command.key)),
                };
                Item {
                    label: command.name.to_string(),
                    detail,
                    value: index.to_string(),
                    hint: keys::show_keys(current),
                    ..Item::default()
                }
            })
            .collect();
        let mut picker = Picker::new(
            &format!("Settings {} keys of normal mode", crate::icons::get().separator),
            items,
            Intent::Keys,
        );
        picker.header =
            "     enter asks for the new key. keys with ctrl, such as the layer, are in config.toml".to_string();
        picker.filter.hint = "type a command or a key".into();
        picker.selected = select.min(COMMANDS.len() - 1);
        picker.commands = vec![(ctrl('r'), "default", "default"), (ctrl('u'), "no key", "none")];
        self.modal = Some(Modal::Picker(picker));
    }

    /// Enter or a command key on a row of the key settings.
    pub(crate) fn keys_command(&mut self, picked: &str, tag: &str) -> Result<()> {
        let Some(index) = picked.parse::<usize>().ok().filter(|index| *index < COMMANDS.len()) else { return Ok(()) };
        match tag {
            "default" => self.rebind(index, COMMANDS[index].key),
            "none" => self.rebind(index, ""),
            _ => {
                let title = format!("Key for {}", COMMANDS[index].name);
                self.modal =
                    Some(Modal::Capture { title, keys: String::new(), intent: Intent::Rebind { command: index } });
                Ok(())
            }
        }
    }

    /// Gives a command a key and writes `keys.toml`. Back to the key settings either way.
    pub(crate) fn rebind(&mut self, index: usize, keys: &str) -> Result<()> {
        // A file that was read with a mistake holds more than the keymap does. Nothing is changed, so that what
        // the screen shows and what the file says stay the same thing.
        if let Some(trouble) = &self.config.keys_trouble {
            let refusal = crate::config::keys_refusal(trouble);
            self.open_key_settings(index);
            bail!(refusal);
        }
        let changed = self.config.keymap.set(index, keys).map_err(|e| anyhow::anyhow!(e));
        let saved = changed.and_then(|()| crate::config::save_keys(&self.config.keymap));
        // A plugin may have had the key that a command has now.
        self.load_plugins(false);
        self.open_key_settings(index);
        saved
    }
}
