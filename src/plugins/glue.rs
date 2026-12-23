//! Where the plugins meet the app: loading them into the config, their rows
//! in the palette, and the dialogs that list and review them.

use super::{Ask, MANIFEST, Plugin, Row, Status, dir, discover, enabled, key_free, read, stamp, trust};
use crate::app::App;
use crate::modal::{Intent, Item, Modal, Picker};
use crate::ui::chord_name;
use anyhow::{Result, bail};
use std::time::{Duration, Instant};

/// How often the plugins' files are looked at for a change.
const LOOK: Duration = Duration::from_secs(2);
/// The most of a line the review shows in one row. A narrow screen gets less.
const REVIEW_COLUMNS: usize = 96;

/// A plugin's own words as its review shows them. A character that draws nothing, or that turns the reading
/// direction around, is written out as its number: with it a line could show one thing and run another.
fn shown(text: &str) -> String {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}')
            || matches!(c, '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')
    };
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match hidden(c) {
            true => out.push_str(&format!("<U+{:04X}>", c as u32)),
            false => out.push(c),
        }
    }
    out
}

impl App {
    /// Reads the plugins and puts the allowed ones' actions and overlays
    /// after the config's own. `fresh` says the config was just read, so
    /// nothing of a plugin is in it yet.
    pub fn load_plugins(&mut self, fresh: bool) {
        if !enabled() {
            return;
        }
        if fresh {
            self.plugins.base_actions = None;
            self.plugins.added_overlays.clear();
        }
        let root = dir();
        self.plugins.checked = Instant::now();
        // Without the folder there is nothing to read, not even the answers.
        if !root.is_dir() && self.plugins.list.is_empty() {
            self.plugins.stamp = stamp(&root, &[]);
            return;
        }
        // A list of answers that cannot be read allows nothing, and no answer is written over it.
        match trust::Trust::load(&trust::path()) {
            Ok(trust) => {
                self.plugins.trust = trust;
                self.plugins.trust_error = None;
            }
            Err(e) => {
                let why = format!("{e:#}");
                if self.plugins.trust_error.as_ref() != Some(&why) {
                    self.say(format!("plugins are off: {}", why.lines().next().unwrap_or_default()));
                }
                self.plugins.trust = trust::Trust::default();
                self.plugins.trust_error = Some(why);
            }
        }
        let mut list = discover(&root, &self.plugins.trust);
        // A manifest that broke while its plugin was loaded: the last good one stays, as in the Herdr app.
        let mut kept = Vec::new();
        for plugin in list.iter_mut() {
            let Status::Broken(why) = &plugin.status else { continue };
            let Some(good) = self.plugins.list.iter().find(|p| p.name == plugin.name && p.status == Status::Loaded)
            else {
                continue;
            };
            let note = format!(
                "the new {MANIFEST} is broken, the last good one stays: {}",
                why.lines().next().unwrap_or_default()
            );
            if !good.notes.contains(&note) {
                kept.push(format!("plugin {}: {note}", plugin.name));
            }
            *plugin = Plugin { notes: vec![note], ..good.clone() };
        }
        for note in kept {
            self.say(note);
        }
        // Out with what the plugins added last time.
        let had = self.plugins.base_actions.is_some_and(|base| base < self.config.actions.len());
        if let Some(base) = self.plugins.base_actions {
            self.config.actions.truncate(base);
        }
        let added = std::mem::take(&mut self.plugins.added_overlays);
        self.config.overlays.retain(|overlay| !added.contains(&overlay.name));
        let base = self.config.actions.len();
        self.plugins.base_actions = Some(base);
        for plugin in list.iter_mut().filter(|p| p.status == Status::Loaded) {
            let Some(manifest) = &plugin.manifest else { continue };
            for mut action in manifest.actions.iter().cloned() {
                if let Some(key) = action.key.filter(|key| !key_free(&self.config, *key, action.any_mode)) {
                    plugin.notes.push(format!("{} is taken: action {:?} has no key", chord_name(key), action.name));
                    action.key = None;
                }
                self.config.actions.push(action);
            }
            for overlay in manifest.overlays.iter().cloned() {
                if self.config.overlay(&overlay.name).is_some() {
                    plugin.notes.push(format!("overlay {:?} is there already", overlay.name));
                } else if !key_free(&self.config, overlay.key, true) {
                    plugin.notes.push(format!(
                        "{} is taken: overlay {:?} is left out",
                        chord_name(overlay.key),
                        overlay.name
                    ));
                } else {
                    self.plugins.added_overlays.push(overlay.name.clone());
                    self.config.overlays.push(overlay);
                }
            }
        }
        // The keys of palette entries, each only when nothing has it.
        let mut keys: Vec<(crate::keys::Chord, bool, String, usize)> = Vec::new();
        for plugin in list.iter_mut().filter(|p| p.status == Status::Loaded) {
            let Some(manifest) = &plugin.manifest else { continue };
            for (index, entry) in manifest.palette.iter().enumerate() {
                let Some(key) = entry.key else { continue };
                if key_free(&self.config, key, entry.any_mode) && !keys.iter().any(|(known, ..)| *known == key) {
                    keys.push((key, entry.any_mode, plugin.name.clone(), index));
                } else {
                    plugin.notes.push(format!("{} is taken: {:?} has no key", chord_name(key), entry.title));
                }
            }
        }
        self.plugins.keys = keys;
        // Status lines are kept by the action's place in the list, which may have moved.
        if had || self.config.actions.len() > base {
            self.polls.retain(|key, _| !key.starts_with("status:"));
            self.statuses.clear();
        }
        self.plugins.stamp = stamp(&root, &list);
        let waiting: Vec<String> = list
            .iter()
            .filter(|p| p.status != Status::Loaded && p.status != Status::Off)
            .map(|p| p.name.clone())
            .collect();
        if waiting.iter().any(|name| !self.plugins.told.contains(name)) {
            let review = list.iter().filter(|p| p.status == Status::Review).count();
            let broken = waiting.len() - review;
            let mut parts = Vec::new();
            if review > 0 {
                parts.push(format!("{review} to review"));
            }
            if broken > 0 {
                parts.push(format!("{broken} broken"));
            }
            self.say(format!("plugins: {}. Commands: Plugins", parts.join(", ")));
        }
        self.plugins.told = waiting;
        self.plugins.list = list;
        self.sync_plugin_programs();
        self.dirty = true;
    }

    /// Whether action `index` of the config is one a plugin added.
    pub(crate) fn plugin_action(&self, index: usize) -> bool {
        self.plugins.base_actions.is_some_and(|base| index >= base)
    }

    /// Whether overlay `name` is one a plugin added.
    pub(crate) fn plugin_overlay(&self, name: &str) -> bool {
        self.plugins.added_overlays.iter().any(|added| added == name)
    }

    /// Asked before an action or an overlay of a plugin runs: every loaded plugin's files are read, and when one
    /// is not what was allowed, the plugins are loaded again, which takes its actions and overlays out until it
    /// is reviewed, and nothing runs.
    pub(crate) fn plugins_as_allowed(&mut self) -> Result<()> {
        let changed = super::changed(&self.plugins.list);
        if changed.is_empty() {
            return Ok(());
        }
        self.load_plugins(false);
        bail!("plugin {} changed on disk since it was allowed. Review it: Commands, Plugins", changed.join(", "))
    }

    /// The palette entry of a plugin on this key, if one has it.
    pub(crate) fn plugin_key(&self, chord: crate::keys::Chord, input_mode: bool) -> Option<Row> {
        let found = self.plugins.keys.iter().find(|(key, any_mode, ..)| *key == chord && (*any_mode || !input_mode));
        found.map(|(_, _, plugin, index)| Row::Entry { plugin: plugin.clone(), index: *index })
    }

    /// Loads the plugins again when one of their files changed. A few `stat` calls every two seconds.
    pub fn plugins_tick(&mut self) {
        self.pulse_plugins();
        if self.plugins.checked.elapsed() < LOOK || !enabled() {
            return;
        }
        self.plugins.checked = Instant::now();
        if stamp(&dir(), &self.plugins.list) != self.plugins.stamp {
            self.load_plugins(false);
        }
    }

    /// The rows the plugins add to the palette: none while there is no plugin.
    pub(crate) fn plugin_rows(&self) -> Vec<(String, String, Row)> {
        if self.plugins.list.is_empty() {
            return Vec::new();
        }
        let mut rows = vec![("Plugins: status".to_string(), String::new(), Row::Status)];
        if self.plugins.list.iter().any(|p| p.status == Status::Review) {
            rows.push(("Plugins: review the next one".to_string(), String::new(), Row::Review));
        }
        rows.push(("Plugins: reload".to_string(), String::new(), Row::Reload));
        for (plugin, manifest) in self.plugins.loaded() {
            for (index, entry) in manifest.palette.iter().enumerate() {
                let bound = self.plugins.keys.iter().any(|(_, _, name, at)| *name == plugin.name && *at == index);
                let key = entry.key.filter(|_| bound).map_or(String::new(), chord_name);
                rows.push((entry.title.clone(), key, Row::Entry { plugin: plugin.name.clone(), index }));
            }
        }
        rows
    }

    pub(crate) async fn run_plugin_row(&mut self, row: Row) -> Result<()> {
        match row {
            Row::Status => self.open_plugin_status(),
            Row::Review => {
                let next = self.plugins.list.iter().find(|p| p.status == Status::Review).map(|p| p.name.clone());
                match next {
                    Some(name) => self.review_plugin(&name)?,
                    None => self.say("no plugin waits for a review"),
                }
            }
            Row::Reload => {
                self.load_plugins(false);
                let loaded = self.plugins.loaded().count();
                self.say(format!("plugins reloaded: {loaded} of {} loaded", self.plugins.list.len()));
            }
            Row::Entry { plugin, index } => {
                let entry = self
                    .plugins
                    .loaded()
                    .find(|(p, _)| p.name == plugin)
                    .and_then(|(_, m)| m.palette.get(index))
                    .cloned();
                let Some(entry) = entry else { bail!("plugin {plugin} is not loaded") };
                match entry.command.strip_prefix(&format!("{plugin}.")) {
                    Some(command) => {
                        if let Err(why) = self.plugin_command(&plugin, command, &entry.title) {
                            bail!("plugin {plugin}: {why}");
                        }
                    }
                    None => {
                        if let Err((_, why)) = Box::pin(self.run_named(&entry.command, &entry.args)).await {
                            bail!("{}: {why}", entry.title);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Every plugin with where it stands. Enter opens its review.
    fn open_plugin_status(&mut self) {
        let items: Vec<Item> = self
            .plugins
            .list
            .iter()
            .map(|plugin| {
                let manifest = plugin.manifest.as_ref();
                let about = match &plugin.status {
                    Status::Broken(why) => why.clone(),
                    _ => manifest
                        .map(|m| if m.description.is_empty() { m.title.clone() } else { m.description.clone() })
                        .unwrap_or_default(),
                };
                let notes = if plugin.notes.is_empty() {
                    String::new()
                } else {
                    format!("{}{}", crate::icons::spaced(), plugin.notes.join("; "))
                };
                Item {
                    label: plugin.name.clone(),
                    detail: format!("{}{}{about}{notes}", plugin.status.word(), crate::icons::spaced()),
                    value: plugin.name.clone(),
                    hint: manifest.map(|m| m.version.clone()).unwrap_or_default(),
                    dot: Some(match plugin.status {
                        Status::Loaded => "done".to_string(),
                        Status::Review => "working".to_string(),
                        Status::Broken(_) => "blocked".to_string(),
                        Status::Off => "idle".to_string(),
                    }),
                    code: String::new(),
                }
            })
            .collect();
        let mut picker = Picker::new("Plugins", items, Intent::Plugin(Ask::Status));
        picker.header = "     enter reviews a plugin: allow it or leave it off".to_string();
        self.modal = Some(Modal::Picker(picker));
    }

    /// What a plugin is and does, with the two answers: allow it or leave it off.
    fn review_plugin(&mut self, name: &str) -> Result<()> {
        let Some(plugin) = self.plugins.get(name) else { bail!("no plugin {name}") };
        if let Status::Broken(why) = &plugin.status {
            bail!("plugin {name}: {why}");
        }
        let Some(manifest) = &plugin.manifest else { bail!("plugin {name} has no manifest") };
        let fact =
            |label: &str, detail: String| Item { label: label.to_string(), detail: shown(&detail), ..Item::default() };
        // A long line goes on in rows of its own, so nothing of it is cut away.
        let columns = (self.size.0 as usize).saturating_sub(24).clamp(24, REVIEW_COLUMNS);
        let facts = |label: &str, detail: String| -> Vec<Item> {
            let chars: Vec<char> = shown(&detail).chars().collect();
            let rows = chars.chunks(columns).enumerate();
            rows.map(|(row, part)| fact(if row == 0 { label } else { "" }, part.iter().collect())).collect()
        };
        let sep = crate::icons::spaced();
        let mut items = vec![
            Item { detail: "nothing of it loads".into(), ..Item::new("Leave off", "off") },
            Item { detail: "it runs with your permissions. Read it first".into(), ..Item::new("Allow", "allow") },
            fact("folder", plugin.dir.display().to_string()),
        ];
        if !manifest.description.is_empty() {
            items.extend(facts("about", manifest.description.clone()));
        }
        if let Some(process) = &manifest.process {
            items.extend(facts("program", process.command.join(" ")));
            if !process.events.is_empty() {
                items.push(fact("hears", process.events.join(", ")));
            }
        }
        for entry in &manifest.palette {
            let key = entry.key.map_or(String::new(), |key| format!("{}  ", chord_name(key)));
            // What a static entry runs with is part of what is allowed.
            let args = match entry.args.as_object().is_some_and(|map| !map.is_empty()) {
                true => format!(" {}", entry.args),
                false => String::new(),
            };
            items.extend(facts(
                "command",
                format!("{key}{}{}{}{args}", entry.title, crate::icons::spaced(), entry.command),
            ));
        }
        for action in &manifest.actions {
            // Each line with what it is: one runs in a new tab, one for the top row, one is typed into the pane.
            let mut lines: Vec<String> = [("run", &action.run), ("status", &action.status), ("send", &action.send)]
                .into_iter()
                .filter_map(|(what, line)| Some(format!("{what}: {}", line.as_ref()?)))
                .collect();
            if !action.keys.is_empty() {
                let keys: Vec<String> = action.keys.iter().map(|key| chord_name(*key)).collect();
                lines.push(format!("presses: {}", keys.join(" ")));
            }
            let key = action.key.map_or(String::new(), |key| {
                format!("{}{}  ", chord_name(key), if action.any_mode { " in every mode" } else { "" })
            });
            items.extend(facts("action", format!("{key}{}{}{}", action.name, sep, lines.join(&sep))));
        }
        for overlay in &manifest.overlays {
            let place = match (overlay.global, overlay.local) {
                (true, _) => ", one for every space, on this machine",
                (false, true) => ", on this machine",
                (false, false) => "",
            };
            items.extend(facts(
                "overlay",
                format!("{}  {}{place}: {}", chord_name(overlay.key), overlay.name, overlay.command),
            ));
        }
        for note in &plugin.notes {
            items.extend(facts("note", note.clone()));
        }
        let title = if manifest.title.is_empty() {
            format!("Plugin {name}")
        } else {
            format!("Plugin {name}: {}", shown(&manifest.title))
        };
        let ask = Ask::Review { name: name.to_string(), fingerprint: plugin.fingerprint.clone() };
        let mut picker = Picker::new(&title, items, Intent::Plugin(ask));
        picker.header = format!("     now: {}. A plugin is a program that runs as you", plugin.status.word());
        picker.filter.hint = "allow, or leave off".into();
        picker.width = columns as u16 + 16;
        self.modal = Some(Modal::Picker(picker));
        Ok(())
    }

    /// A dialog about plugins closed with an answer.
    pub(crate) async fn on_plugin_done(&mut self, ask: Ask, values: Vec<String>) -> Result<()> {
        let value = values.first().map_or("", String::as_str);
        match ask {
            Ask::Reply { serial } => {
                self.answer_plugin_dialog(serial, Some(values));
                Ok(())
            }
            Ask::Status => self.review_plugin(value),
            Ask::Review { name, fingerprint } => {
                let allow = match value {
                    "allow" => true,
                    "off" => false,
                    // A row that only tells: the review stays.
                    _ => return self.review_plugin(&name),
                };
                let Some(dir) = self.plugins.get(&name).map(|p| p.dir.clone()) else { bail!("plugin {name} is gone") };
                // The answer is for what was shown. A file that changed since is shown again.
                let now: Plugin = read(&name, &dir, &self.plugins.trust);
                if now.fingerprint != fingerprint {
                    self.load_plugins(false);
                    self.say(format!("{name}/{MANIFEST} or its program changed: look again"));
                    return self.review_plugin(&name);
                }
                // The answers are read again first: a file that cannot be read is left as it is.
                let mut answers = trust::Trust::load(&trust::path())?;
                match allow {
                    true => answers.allow(&name, &fingerprint),
                    false => answers.leave_off(&name, &fingerprint),
                }
                answers.save(&trust::path())?;
                self.load_plugins(false);
                self.say(format!("plugin {name} {}", if allow { "allowed" } else { "left off" }));
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::core::{Core, fake::Fake};
    use crate::plugins::tests::{scratch, write};

    #[test]
    fn hidden_characters_are_written_out() {
        assert_eq!(shown("echo hello"), "echo hello");
        assert_eq!(shown("\u{17e}ir \u{4e2d}\u{6587} \u{f06a9}"), "\u{17e}ir \u{4e2d}\u{6587} \u{f06a9}");
        // Right-to-left override, a zero-width space, an escape and a line break.
        assert_eq!(shown("a\u{202e}b\u{200b}c\u{1b}[2Jd\ne"), "a<U+202E>b<U+200B>c<U+001B>[2Jd<U+000A>e");
        assert_eq!(shown("\u{2066}x\u{2069}\u{feff}"), "<U+2066>x<U+2069><U+FEFF>");
    }

    #[tokio::test]
    async fn the_review_says_what_each_line_does_and_hides_nothing() {
        let fake = Fake::start();
        let (core, _inbox) = Core::connect_to(&fake.path).await.unwrap();
        let (jobs, _done) = tokio::sync::mpsc::unbounded_channel();
        let mut app = App::new(core, Config::parse("").unwrap(), true, (200, 50), jobs);
        let root = scratch("review");
        let manifest = "api = 0\ntitle = \"De\u{202e}mo\"\n\
            [[action]]\nname = \"deploy\"\nkey = \"D\"\nmode = \"any\"\nrun = \"sh go.sh # \u{202e}\"\nstatus = \"cat state\"\nsend = \"/deploy\"\nkeys = [\"shift+tab\"]\n\
            [[overlay]]\nname = \"top\"\nkey = \"ctrl+t\"\ncommand = \"btop\"\nglobal = true\n\
            [[overlay]]\nname = \"git\"\nkey = \"ctrl+g\"\ncommand = \"lazygit\"\n";
        write(&root.join("demo"), MANIFEST, manifest);
        app.plugins.list.push(read("demo", &root.join("demo"), &trust::Trust::default()));
        assert_eq!(app.plugins.list[0].status, Status::Review, "{:?}", app.plugins.list[0].status);
        app.review_plugin("demo").unwrap();
        let Some(Modal::Picker(picker)) = &app.modal else { panic!("no review") };
        assert_eq!(picker.title, "Plugin demo: De<U+202E>mo");
        // Leaving it off comes first, so enter alone allows nothing.
        assert_eq!((picker.items[0].value.as_str(), picker.items[1].value.as_str()), ("off", "allow"));
        // A long fact goes on in rows without a label.
        let fact = |label: &str| -> Vec<String> {
            let mut found: Vec<String> = Vec::new();
            let mut within = false;
            for item in &picker.items {
                within = item.label == label || (within && item.label.is_empty());
                match (within, item.label.is_empty(), found.last_mut()) {
                    (true, true, Some(last)) => last.push_str(&item.detail),
                    (true, ..) => found.push(item.detail.clone()),
                    _ => {}
                }
            }
            found
        };
        let sep = crate::icons::spaced();
        let action = format!(
            "D in every mode  deploy{sep}run: sh go.sh # <U+202E>{sep}status: cat state{sep}send: /deploy{sep}presses: shift+tab"
        );
        assert_eq!(fact("action"), [action]);
        assert_eq!(
            fact("overlay"),
            ["ctrl+t  top, one for every space, on this machine: btop", "ctrl+g  git: lazygit"]
        );
        assert!(picker.items.iter().all(|item| !item.detail.contains('\u{202e}')));
        let _ = std::fs::remove_dir_all(root);
    }
}
