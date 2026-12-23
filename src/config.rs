//! `~/.config/koalaty/config.toml`. Everything has a default; the file only
//! holds what differs.

use crate::icons::Set;
use crate::keys::{Chord, Keymap, parse_chord};
use crate::theme::Theme;
use anyhow::{Context, Result, anyhow};
use crossterm::event::KeyModifiers;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Something in a config file that koalaty could not use. It says so and goes on without it.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub file: PathBuf,
    /// The key in the file, such as `keys.leave_input`.
    pub key: String,
    pub reason: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.key.is_empty() {
            true => write!(f, "{}: {}", self.file.display(), self.reason),
            false => write!(f, "{}: {}: {}", self.file.display(), self.key, self.reason),
        }
    }
}

/// A key of a file and why it was not used.
type Flaw = (String, String);

/// The tables of the config file.
const SECTIONS: [&str; 7] = ["keys", "nvim", "worktrees", "ovis", "sidebar", "theme", "ui"];
/// Its lists of tables.
const LISTS: [&str; 2] = ["overlay", "action"];
/// Tables of earlier versions: read and not used, so a file that has them still loads. The first was a built-in
/// overlay, which `[[overlay]]` now adds. The second chose the layout, which is always the Herdr app's.
const RETIRED: [&str; 2] = ["aven", "herdr_app"];
/// Keys of `[keys]` of earlier versions, read and not used in the same way: the key of that overlay, and the
/// any-mode keys of the panels, which `s s` and `s r` open now. They are taken out before the table is read, so
/// no message about another key lists them.
const RETIRED_KEYS: [&str; 4] = ["aven_toggle", "finder", "spaces", "projects"];

/// Why a value did not fit, in one line.
fn reason(error: toml::de::Error) -> String {
    error.message().lines().next().unwrap_or("not valid").to_string()
}

/// One table of the file. A key in it that is unknown or has a value of
/// the wrong kind is left out and noted: the other keys still count.
fn section<T: DeserializeOwned + Default>(file: &mut toml::Table, name: &str, flaws: &mut Vec<Flaw>) -> T {
    let mut fields = match file.remove(name) {
        None => return T::default(),
        Some(toml::Value::Table(fields)) => fields,
        Some(_) => {
            flaws.push((name.to_string(), format!("is not a table. Write it as [{name}]")));
            return T::default();
        }
    };
    let read = |fields: &toml::Table| toml::Value::Table(fields.clone()).try_into::<T>();
    if let Ok(whole) = read(&fields) {
        return whole;
    }
    let keys: Vec<String> = fields.keys().cloned().collect();
    for key in keys {
        let alone: toml::Table =
            fields.iter().filter(|(known, _)| **known == key).map(|(k, v)| (k.clone(), v.clone())).collect();
        if let Err(error) = read(&alone) {
            flaws.push((format!("{name}.{key}"), reason(error)));
            fields.remove(&key);
        }
    }
    read(&fields).unwrap_or_else(|error| {
        flaws.push((name.to_string(), reason(error)));
        T::default()
    })
}

/// A list of tables of the file, each with what to call it in a message.
/// One that cannot be read is left out and noted.
fn list<T: DeserializeOwned>(file: &mut toml::Table, name: &str, flaws: &mut Vec<Flaw>) -> Vec<(String, T)> {
    let items = match file.remove(name) {
        None => return Vec::new(),
        Some(toml::Value::Array(items)) => items,
        Some(_) => {
            flaws.push((name.to_string(), format!("is not a list of tables. Write each as [[{name}]]")));
            return Vec::new();
        }
    };
    let mut read = Vec::new();
    for (at, item) in items.into_iter().enumerate() {
        let called = ["name", "key"].iter().find_map(|key| item.get(key)?.as_str().filter(|text| !text.is_empty()));
        let label = match called {
            Some(called) => format!("[[{name}]] {} ({called})", at + 1),
            None => format!("[[{name}]] {}", at + 1),
        };
        match item.try_into::<T>() {
            Ok(item) => read.push((label, item)),
            Err(error) => flaws.push((label, reason(error))),
        }
    }
    read
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FileKeys {
    leave_input: String,
    nvim_toggle: String,
    layer: String,
    pane_focus: bool,
    normal_after_submit: bool,
}

impl Default for FileKeys {
    fn default() -> Self {
        FileKeys {
            leave_input: "ctrl+;".into(),
            nvim_toggle: "ctrl+'".into(),
            layer: "ctrl+alt".into(),
            pane_focus: true,
            normal_after_submit: true,
        }
    }
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FileNvim {
    command: Vec<String>,
}

impl Default for FileNvim {
    fn default() -> Self {
        FileNvim { command: vec!["nvim".into()] }
    }
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FileWorktrees {
    directory: String,
    copy: Vec<String>,
}

impl Default for FileWorktrees {
    fn default() -> Self {
        // The Herdr app and the Herdr TUI put their worktrees in the same folder.
        FileWorktrees { directory: "~/.herdr/worktrees".into(), copy: vec![".env".into(), ".envrc".into()] }
    }
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FileOvis {
    enabled: bool,
}

impl Default for FileOvis {
    fn default() -> Self {
        FileOvis { enabled: true }
    }
}

/// The narrowest and the widest sidebar, in columns.
pub const SIDEBAR_MIN: u16 = 16;
pub const SIDEBAR_MAX: u16 = 60;

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FileSidebar {
    width: u16,
}

impl Default for FileSidebar {
    fn default() -> Self {
        FileSidebar { width: 30 }
    }
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FileUi {
    icons: String,
}

impl Default for FileUi {
    fn default() -> Self {
        FileUi { icons: Set::Nerd.word().into() }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileOverlay {
    name: String,
    key: String,
    command: String,
    #[serde(default)]
    local: bool,
    #[serde(default)]
    global: bool,
}

fn default_interval() -> u64 {
    30
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileAction {
    #[serde(default)]
    name: String,
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    agent: Option<String>,
    #[serde(default)]
    send: Option<String>,
    #[serde(default)]
    keys: Vec<String>,
    #[serde(default)]
    run: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    show: bool,
    #[serde(default = "default_interval")]
    interval: u64,
    #[serde(default, alias = "projects")]
    spaces: Vec<String>,
    #[serde(default)]
    description: String,
}

/// Something the user set up: a key that types into the focused pane or
/// runs a command, and optionally a line of status in the top row.
#[derive(Clone, Debug, PartialEq)]
pub struct UserAction {
    /// Label in the top row and the help box.
    pub name: String,
    pub key: Option<Chord>,
    /// Also fires in input mode. Otherwise only in normal mode.
    pub any_mode: bool,
    /// Only fires when the pane's program matches, such as `claude`.
    pub agent: Option<String>,
    /// Text to type, followed by enter.
    pub send: Option<String>,
    /// Keys to press after the text, such as `shift+tab`.
    pub keys: Vec<Chord>,
    /// A shell line the key runs in a new tab of the space.
    pub run: Option<String>,
    /// A shell line whose first line of output is the status.
    pub status: Option<String>,
    /// Shows the status in the top row.
    pub show: bool,
    /// Seconds between two status checks.
    pub interval: u64,
    /// Names of the spaces this is for. Empty means every space.
    pub spaces: Vec<String>,
    pub description: String,
}

impl UserAction {
    /// Whether this applies to a space called `name`.
    pub fn applies(&self, name: &str) -> bool {
        self.spaces.is_empty() || self.spaces.iter().any(|known| known == name)
    }
}

/// A program that fills the screen on a key and hides on the same key,
/// running on in the background. One per space, or one for all of koalaty.
#[derive(Clone, Debug, PartialEq)]
pub struct Overlay {
    /// Also its `role` label on the core terminal.
    pub name: String,
    pub key: Chord,
    /// Shell line.
    pub command: String,
    /// Runs on this machine even in a space on another one.
    pub local: bool,
    /// One terminal for every space, in the home folder of this machine.
    pub global: bool,
}

pub const NVIM: &str = "nvim";

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub leave_input: Chord,
    /// The modifiers of the any-mode layer: with them a letter runs a command. None turns the layer off.
    pub layer: Option<KeyModifiers>,
    /// ctrl+h/j/k/l focus panes in input mode. A pane that runs Neovim gets the keys itself.
    pub pane_focus: bool,
    /// Enter that sets an agent to work leaves input mode.
    pub normal_after_submit: bool,
    pub overlays: Vec<Overlay>,
    /// Folder new worktrees go under, as `<directory>/<repository>/<branch>`, on the space's machine.
    pub worktrees: String,
    /// Files a new worktree gets from the checkout it was made in, when they are there.
    pub worktree_copy: Vec<String>,
    pub sidebar_width: u16,
    pub actions: Vec<UserAction>,
    /// Writes the labels Ovis names spaces and tabs from.
    pub ovis: bool,
    /// The keys of normal mode: the defaults with the changes from `keys.toml`.
    pub keymap: Keymap,
    /// The colours of `[theme]`. None without that table: the default then, or none at all under `NO_COLOR`.
    pub theme: Option<Theme>,
    /// The glyphs koalaty draws with.
    pub icons: Set,
    /// What was wrong with `keys.toml` when it was read, if anything: the first problem. The file then has lines
    /// that are not in the keymap, and writing the keymap would delete them.
    pub keys_trouble: Option<Problem>,
}

/// `keys.toml`: the normal-mode keys that differ from the defaults. The settings screen writes it.
#[derive(Deserialize, serde::Serialize, Default)]
#[serde(default, deny_unknown_fields)]
struct KeysFile {
    normal: BTreeMap<String, String>,
}

pub fn keys_path() -> PathBuf {
    path().with_file_name("keys.toml")
}

/// Why `keys.toml` is not written: it was read with a mistake, so it holds lines the keymap does not.
pub fn keys_refusal(trouble: &Problem) -> String {
    let what =
        if trouble.key.is_empty() { trouble.reason.clone() } else { format!("{}: {}", trouble.key, trouble.reason) };
    format!(
        "{} has a mistake and is not written, so nothing in it is lost: {what}. Fix the file, then pick Config: reload",
        trouble.file.display()
    )
}

/// Writes the keys that differ from the defaults to `keys.toml`.
pub fn save_keys(keymap: &Keymap) -> Result<()> {
    save_keys_to(&keys_path(), keymap)
}

fn save_keys_to(path: &Path, keymap: &Keymap) -> Result<()> {
    let text = toml::to_string(&KeysFile { normal: keymap.changes() })?;
    let note = "# Normal-mode keys that differ from the defaults. Koalaty's settings screen writes this file.\n";
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(path, format!("{note}{text}")).with_context(|| format!("cannot write {}", path.display()))
}

pub fn path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = base.unwrap_or_else(|| std::env::home_dir().unwrap_or_else(|| "/".into()).join(".config"));
    base.join("koalaty/config.toml")
}

/// A word as one shell argument. `~` and `~/x` stay bare, so the shell makes them the home folder. Any other word
/// with `~` in front, such as `~name`, is quoted: the shell would make it another user's home.
pub fn quote(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_./:=@%+,~".contains(c);
    let other_home = word.starts_with('~') && word != "~" && !word.starts_with("~/");
    if !word.is_empty() && word.chars().all(plain) && !other_home {
        return word.to_string();
    }
    format!("'{}'", word.replace('\'', "'\\''"))
}

impl Config {
    /// Reads the config file and the keys file. A missing file gives the
    /// defaults. A key that is unknown or has a value koalaty cannot use is
    /// a `Problem`: it is left out and the rest counts. Only a file that
    /// cannot be read at all, or is not TOML, is an error.
    pub fn load() -> Result<(Config, Vec<Problem>)> {
        Config::load_from(path(), keys_path())
    }

    /// `load`, of a config file and a keys file at these places.
    pub fn load_from(path: PathBuf, keys: PathBuf) -> Result<(Config, Vec<Problem>)> {
        let (mut config, flaws) = match std::fs::read_to_string(&path) {
            Ok(text) => Config::read(&text).with_context(|| format!("in {}", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Config::read("")?,
            Err(e) => return Err(anyhow!("cannot read {}: {e}", path.display())),
        };
        let problem = |file: &PathBuf, (key, reason): Flaw| Problem { file: file.clone(), key, reason };
        let mut problems: Vec<Problem> = flaws.into_iter().map(|flaw| problem(&path, flaw)).collect();
        // The settings screen writes the keys file. One that is broken costs its keys, not the start.
        // The whole file is at fault: there is no key to name.
        let whole = |reason: String| (String::new(), reason);
        match std::fs::read_to_string(&keys) {
            Ok(text) => match toml::from_str::<KeysFile>(&text) {
                Ok(file) => {
                    let (keymap, flaws) = Keymap::with_flaws(&file.normal);
                    config.keymap = keymap;
                    problems
                        .extend(flaws.into_iter().map(|(id, reason)| problem(&keys, (format!("normal.{id}"), reason))));
                }
                Err(error) => {
                    problems.push(problem(&keys, whole(format!("{}. The default keys are used", reason(error)))))
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => problems.push(problem(&keys, whole(format!("cannot be read: {e}. The default keys are used")))),
        }
        config.keys_trouble = problems.iter().find(|problem| problem.file == keys).cloned();
        for problem in &problems {
            log_warn!("config: {problem}");
        }
        Ok((config, problems))
    }

    /// Makes the colours and the glyphs of this config the ones koalaty draws with.
    pub fn dress(&self) {
        crate::theme::set(Theme::choose(self.theme.as_ref(), crate::theme::no_color()));
        crate::icons::set(self.icons);
    }

    pub fn overlay(&self, name: &str) -> Option<&Overlay> {
        self.overlays.iter().find(|o| o.name == name)
    }

    /// `read`, with the first thing that was not used as an error: for what a plugin's manifest adds.
    pub fn parse(text: &str) -> Result<Config> {
        let (config, flaws) = Config::read(text)?;
        match flaws.into_iter().next() {
            Some((key, reason)) => Err(anyhow!("{key}: {reason}")),
            None => Ok(config),
        }
    }

    /// The config a file's text gives, and what of it was not used and
    /// why. An error only for text that is not TOML.
    pub fn read(text: &str) -> Result<(Config, Vec<Flaw>)> {
        let mut file: toml::Table = toml::from_str(text)?;
        let mut flaws: Vec<Flaw> = Vec::new();
        for retired in RETIRED {
            file.remove(retired);
        }
        if let Some(toml::Value::Table(keys)) = file.get_mut("keys") {
            keys.retain(|key, _| !RETIRED_KEYS.contains(&key));
        }
        let keys: FileKeys = section(&mut file, "keys", &mut flaws);
        let nvim: FileNvim = section(&mut file, "nvim", &mut flaws);
        let worktrees: FileWorktrees = section(&mut file, "worktrees", &mut flaws);
        let ovis: FileOvis = section(&mut file, "ovis", &mut flaws);
        let sidebar: FileSidebar = section(&mut file, "sidebar", &mut flaws);
        let ui: FileUi = section(&mut file, "ui", &mut flaws);
        let icons = Set::named(&ui.icons).unwrap_or_else(|| {
            let sets = Set::ALL.map(|set| format!("{:?}", set.word())).join(", ");
            flaws.push((
                "ui.icons".to_string(),
                format!("{:?} is not a set of icons. There are {sets}. \"nerd\" is used", ui.icons),
            ));
            Set::Nerd
        });
        let theme = match file.remove("theme") {
            None => None,
            Some(toml::Value::Table(table)) => {
                let (theme, wrong) = Theme::from_table(&table);
                flaws.extend(wrong);
                Some(theme)
            }
            Some(_) => {
                flaws.push(("theme".to_string(), "is not a table. Write it as [theme]".to_string()));
                None
            }
        };
        let file_overlays: Vec<(String, FileOverlay)> = list(&mut file, "overlay", &mut flaws);
        let file_actions: Vec<(String, FileAction)> = list(&mut file, "action", &mut flaws);
        for unknown in file.keys() {
            let known = SECTIONS.iter().chain(&LISTS).copied().collect::<Vec<_>>().join(", ");
            flaws.push((unknown.clone(), format!("unknown section. Koalaty knows {known}")));
        }
        let chord = |spec: &str| parse_chord(spec).ok_or_else(|| format!("unknown key {spec:?}"));
        // A key of `[keys]` that is no key keeps its default.
        let defaults = FileKeys::default();
        let mut key_or = |name: &str, spec: &str, default: &str| match chord(spec) {
            Ok(chord) => Some(chord),
            Err(why) => {
                flaws.push((format!("keys.{name}"), format!("{why}. {default:?} is used")));
                parse_chord(default)
            }
        };
        let leave_input = key_or("leave_input", &keys.leave_input, &defaults.leave_input);
        let nvim_toggle = key_or("nvim_toggle", &keys.nvim_toggle, &defaults.nvim_toggle);
        // Read with space, the one key that keeps shift: with any other key shift is folded into the character,
        // so a layer with shift would never match a key.
        let layer = match keys.layer.trim() {
            "" => None,
            mods => {
                let why = match chord(&format!("{mods}+space")) {
                    Ok((_, mods)) if !mods.contains(KeyModifiers::SHIFT) => None,
                    Ok(_) => Some(format!("{mods:?} has shift, which cannot be part of the layer")),
                    Err(_) => Some(format!("unknown modifiers {mods:?}")),
                };
                match why {
                    None => chord(&format!("{mods}+space")).ok().map(|chord| chord.1),
                    Some(why) => {
                        flaws.push(("keys.layer".to_string(), format!("{why}. {:?} is used", defaults.layer)));
                        parse_chord(&format!("{}+space", defaults.layer)).map(|chord| chord.1)
                    }
                }
            }
        };
        let mut actions = Vec::new();
        for (label, a) in file_actions {
            // An action that cannot work is left out, with the reason.
            match action(a, &chord) {
                Ok(action) => actions.push(action),
                Err(why) => flaws.push((label, why)),
            }
        }
        let command = match nvim.command.is_empty() {
            true => {
                flaws.push(("nvim.command".to_string(), "is empty. [\"nvim\"] is used".to_string()));
                FileNvim::default().command
            }
            false => nvim.command,
        };
        let nvim: Vec<String> = command.iter().map(|word| quote(word)).collect();
        let mut overlays = Vec::new();
        if let Some(key) = nvim_toggle {
            overlays.push(Overlay { name: NVIM.into(), key, command: nvim.join(" "), local: false, global: false });
        }
        let directory = match worktrees.directory.trim() {
            "" => {
                let default = FileWorktrees::default().directory;
                flaws.push(("worktrees.directory".to_string(), format!("is empty. {default:?} is used")));
                default
            }
            directory => directory.to_string(),
        };
        for (label, o) in file_overlays {
            if o.name.is_empty() || !o.name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                flaws.push((label, format!("overlay name {:?}: use letters, digits and -", o.name)));
                continue;
            }
            let key = match chord(&o.key) {
                Ok(key) => key,
                Err(why) => {
                    flaws.push((label, why));
                    continue;
                }
            };
            let overlay = Overlay { key, name: o.name, command: o.command, local: o.local, global: o.global };
            overlays.retain(|known: &Overlay| known.name != overlay.name);
            overlays.push(overlay);
        }
        let config = Config {
            leave_input: leave_input.ok_or_else(|| anyhow!("the default of keys.leave_input is not a key"))?,
            layer,
            pane_focus: keys.pane_focus,
            normal_after_submit: keys.normal_after_submit,
            overlays,
            worktrees: directory,
            worktree_copy: worktrees.copy,
            sidebar_width: sidebar.width.clamp(SIDEBAR_MIN, SIDEBAR_MAX),
            actions,
            ovis: ovis.enabled,
            keymap: Keymap::default(),
            theme,
            icons,
            keys_trouble: None,
        };
        Ok((config, flaws))
    }
}

/// An action of the file as koalaty runs it, or why it cannot work.
fn action(a: FileAction, chord: &dyn Fn(&str) -> Result<Chord, String>) -> Result<UserAction, String> {
    let label = a.key.clone().unwrap_or_else(|| a.name.clone());
    let any_mode = match a.mode.as_deref() {
        None | Some("normal") => false,
        Some("any") => true,
        Some(other) => return Err(format!("action {label:?}: mode is \"normal\" or \"any\", not {other:?}")),
    };
    let does = a.send.is_some() || !a.keys.is_empty() || a.run.is_some();
    if !does && a.status.is_none() {
        return Err(format!("action {label:?} needs `send`, `keys`, `run` or `status`"));
    }
    if does && a.key.is_none() {
        return Err(format!("action {label:?} needs a `key`"));
    }
    if a.show && a.status.is_none() {
        return Err(format!("action {label:?}: `show` needs a `status` command"));
    }
    Ok(UserAction {
        name: if a.name.is_empty() { a.description.clone() } else { a.name },
        key: a.key.as_deref().map(chord).transpose()?,
        any_mode,
        agent: a.agent,
        send: a.send,
        keys: a.keys.iter().map(|k| chord(k)).collect::<Result<_, String>>()?,
        run: a.run,
        status: a.status,
        show: a.show,
        interval: a.interval.max(2),
        spaces: a.spaces,
        description: a.description,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyModifiers};

    #[test]
    fn an_empty_file_gives_the_defaults() {
        let config = Config::parse("").unwrap();
        assert_eq!(config.leave_input, (KeyCode::Char(';'), KeyModifiers::CONTROL));
        let nvim = config.overlay(NVIM).unwrap();
        assert_eq!((nvim.key, nvim.command.as_str()), ((KeyCode::Char('\''), KeyModifiers::CONTROL), "nvim"));
        assert_eq!(config.overlays.len(), 1);
        assert_eq!((config.worktrees.as_str(), config.worktree_copy.len()), ("~/.herdr/worktrees", 2));
        assert!(config.actions.is_empty());
    }

    #[test]
    fn actions_type_text_or_press_keys() {
        let config = Config::parse(
            r#"
            [keys]
            nvim_toggle = "ctrl+."
            finder = ""

            [nvim]
            command = ["nvim", "--cmd", "let g:x = 1"]

            [[action]]
            key = "M"
            agent = "claude"
            send = "/model opus"
            description = "claude: opus"

            [[action]]
            key = "ctrl+alt+p"
            mode = "any"
            keys = ["shift+tab"]
            "#,
        )
        .unwrap();
        let nvim = config.overlay(NVIM).unwrap();
        assert_eq!(nvim.key, (KeyCode::Char('.'), KeyModifiers::CONTROL));
        assert_eq!(nvim.command, "nvim --cmd 'let g:x = 1'");
        assert_eq!(config.actions[0].key, Some((KeyCode::Char('M'), KeyModifiers::NONE)));
        assert_eq!(config.actions[0].send.as_deref(), Some("/model opus"));
        assert_eq!(config.actions[0].name, "claude: opus");
        assert!(config.actions[1].any_mode);
        assert_eq!(config.actions[1].keys, [(KeyCode::BackTab, KeyModifiers::NONE)]);
    }

    #[test]
    fn actions_show_status_and_run_commands() {
        let config = Config::parse(
            r#"
            [keys]
            aven_toggle = "ctrl+,"
            finder = "ctrl+f"
            spaces = "ctrl+p"
            projects = 3

            [aven]
            enabled = false

            [worktrees]
            directory = "~/wt"
            copy = []

            [[overlay]]
            name = "lazygit"
            key = "ctrl+g"
            command = "lazygit"

            [[action]]
            name = "aws"
            status = "aws sts get-caller-identity --query Account --output text"
            show = true
            interval = 120
            spaces = ["backend"]
            key = "A"
            run = "aws sso login"
            "#,
        )
        .unwrap();
        // The key and the table of an earlier version's built-in overlay still load. Nothing is built in for them.
        assert!(config.overlay("aven").is_none());
        // And no message names them: a mistake beside them lists only the keys there are.
        let (_, flaws) =
            Config::read("[keys]\naven_toggle = \"x\"\nfinder = \"y\"\nleave = \"z\"\n[aven]\na = 1").unwrap();
        assert_eq!(flaws.len(), 1, "{flaws:?}");
        assert!(flaws[0].0 == "keys.leave" && flaws[0].1.contains("`leave_input`"), "{flaws:?}");
        for retired in RETIRED.iter().chain(&RETIRED_KEYS) {
            assert!(!flaws[0].1.contains(retired), "{flaws:?}");
        }
        assert!(config.worktrees == "~/wt" && config.worktree_copy.is_empty());
        assert_eq!(config.overlay("lazygit").unwrap().command, "lazygit");
        let aws = &config.actions[0];
        assert!(aws.show && aws.interval == 120 && aws.run.as_deref() == Some("aws sso login"));
        assert!(aws.applies("backend") && !aws.applies("other") && !aws.applies(""));
    }

    #[test]
    fn the_example_file_is_valid() {
        let config = Config::parse(include_str!("../config.example.toml")).unwrap();
        assert!(config.actions.iter().any(|a| a.show));
        assert_eq!(config.overlay(NVIM).unwrap().key, parse_chord("ctrl+'").unwrap());
    }

    #[test]
    fn mistakes_are_named() {
        let error = |text: &str| format!("{:#}", Config::parse(text).unwrap_err());
        assert!(error("[[action]]\nkey = \"x\"").contains("needs `send`"));
        assert!(error("[[action]]\nsend = \"x\"").contains("needs a `key`"));
        assert!(error("[[action]]\nname = \"x\"\nshow = true\nkey = \"x\"\nrun = \"y\"").contains("`show` needs"));
        assert!(error("[[action]]\nkey = \"hyper+x\"\nsend = \"a\"").contains("unknown key"));
        assert!(error("[keys]\nleave = \"x\"").contains("unknown field"));
    }

    #[test]
    fn a_mistake_costs_its_key_and_nothing_else() {
        let (config, flaws) = Config::read(
            r#"
            colour = "blue"

            [keys]
            leave = "x"
            pane_focus = "yes"
            normal_after_submit = false
            nvim_toggle = "hyper+n"
            layer = "mega"

            [sidebar]
            width = "wide"

            [nvim]
            command = []

            [worktrees]
            directory = " "
            copy = [".env.local"]

            [ovis]
            enabled = false
            extra = 1

            [[overlay]]
            name = "lazy git"
            key = "ctrl+g"
            command = "lazygit"

            [[overlay]]
            name = "btop"
            key = "ctrl+b"
            command = "btop"

            [[action]]
            key = "x"

            [[action]]
            name = "model"
            key = "M"
            send = "/model"
            colour = 3
            "#,
        )
        .unwrap();
        let said = |key: &str| {
            flaws
                .iter()
                .find(|(known, _)| known == key)
                .map(|(_, why)| why.as_str())
                .unwrap_or_else(|| panic!("nothing about {key} in {flaws:?}"))
        };
        assert!(said("colour").starts_with("unknown section. Koalaty knows keys, nvim,"));
        assert!(said("keys.leave").starts_with("unknown field `leave`, expected one of `leave_input`"));
        assert!(said("keys.pane_focus").contains("expected a boolean"));
        assert_eq!(said("keys.nvim_toggle"), "unknown key \"hyper+n\". \"ctrl+'\" is used");
        assert_eq!(said("keys.layer"), "unknown modifiers \"mega\". \"ctrl+alt\" is used");
        assert!(said("sidebar.width").contains("expected u16"));
        assert_eq!(said("nvim.command"), "is empty. [\"nvim\"] is used");
        assert!(said("worktrees.directory").starts_with("is empty."));
        assert!(said("ovis.extra").starts_with("unknown field"));
        assert!(said("[[overlay]] 1 (lazy git)").contains("use letters, digits and -"));
        assert!(said("[[action]] 1 (x)").contains("needs `send`"));
        assert!(said("[[action]] 2 (model)").starts_with("unknown field `colour`"));
        assert_eq!(flaws.len(), 12, "{flaws:?}");
        // What was right in the same tables counts, and what was wrong has its default.
        let defaults = Config::parse("").unwrap();
        assert!(!config.normal_after_submit && config.pane_focus && !config.ovis);
        assert_eq!(
            (config.leave_input, config.layer, config.sidebar_width),
            (defaults.leave_input, defaults.layer, defaults.sidebar_width)
        );
        assert_eq!(
            (config.worktrees.as_str(), config.worktree_copy.as_slice()),
            ("~/.herdr/worktrees", [".env.local".to_string()].as_slice())
        );
        assert_eq!(config.overlay(NVIM), defaults.overlay(NVIM));
        assert!(config.overlay("btop").is_some() && config.overlays.len() == 2 && config.actions.is_empty());
    }

    #[test]
    fn a_word_is_one_shell_argument_and_only_the_own_home_expands() {
        assert_eq!(quote("nvim"), "nvim");
        assert_eq!(quote("--listen=/tmp/x.sock"), "--listen=/tmp/x.sock");
        assert_eq!(quote("two words"), "'two words'");
        assert_eq!(quote("it's"), r"'it'\''s'");
        assert_eq!(quote(""), "''");
        // `~` and `~/x` are the home folder. `~name` would be another user's.
        assert_eq!((quote("~"), quote("~/bin/nvim")), ("~".to_string(), "~/bin/nvim".to_string()));
        assert_eq!(
            (quote("~root"), quote("~root/x"), quote("~+")),
            ("'~root'".into(), "'~root/x'".into(), "'~+'".into())
        );
        assert_eq!(quote("a~b"), "a~b");
    }

    #[test]
    fn a_layer_with_shift_is_refused_and_named() {
        let layer = |spec: &str| {
            let (config, flaws) = Config::read(&format!("[keys]\nlayer = {spec:?}")).unwrap();
            (config.layer, flaws.into_iter().map(|(_, why)| why).collect::<Vec<_>>().join(" "))
        };
        let default = Some(KeyModifiers::CONTROL | KeyModifiers::ALT);
        // Shift is folded into the character of a key, so a layer with it would never match.
        assert_eq!(
            layer("alt+shift"),
            (default, "\"alt+shift\" has shift, which cannot be part of the layer. \"ctrl+alt\" is used".to_string())
        );
        assert_eq!(layer("shift").0, default);
        assert_eq!(layer("alt+super"), (Some(KeyModifiers::ALT | KeyModifiers::SUPER), String::new()));
        assert_eq!(layer("ctrl"), (Some(KeyModifiers::CONTROL), String::new()));
        assert_eq!(layer(""), (None, String::new()));
    }

    #[test]
    fn tables_of_the_wrong_kind_are_named_and_text_that_is_not_toml_is_an_error() {
        let (config, flaws) = Config::read("keys = 3\naction = \"x\"\n[aven]\nenabled = true").unwrap();
        assert_eq!(flaws[0], ("keys".to_string(), "is not a table. Write it as [keys]".to_string()));
        assert_eq!(flaws[1], ("action".to_string(), "is not a list of tables. Write each as [[action]]".to_string()));
        assert_eq!((flaws.len(), config), (2, Config::parse("").unwrap()));
        let error = format!("{:#}", Config::read("[keys\nleave_input = 1").unwrap_err());
        assert!(error.contains("line 1"), "{error}");
    }

    #[test]
    fn the_look_is_the_default_until_the_file_says_otherwise() {
        let plain = Config::parse("").unwrap();
        assert_eq!((plain.theme, plain.icons), (None, Set::Nerd));
        let config =
            Config::parse("[theme]\nname = \"terminal\"\naccent = \"#ff0000\"\n[ui]\nicons = \"ascii\"").unwrap();
        let accent = ratatui::style::Color::Rgb(255, 0, 0);
        assert_eq!((config.theme, config.icons), (Some(Theme { accent, ..crate::theme::TERMINAL }), Set::Ascii));
        // An empty table is still a choice: the default theme, also under NO_COLOR.
        assert_eq!(Config::parse("[theme]").unwrap().theme, Some(crate::theme::MOCHA));
        let (config, flaws) = Config::read("theme = \"dark\"\n[ui]\nicons = \"emoji\"\nfont = 1").unwrap();
        let keys: Vec<&str> = flaws.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!((keys, config.theme, config.icons), (vec!["ui.font", "ui.icons", "theme"], None, Set::Nerd));
        assert!(flaws[1].1.starts_with("\"emoji\" is not a set of icons. There are \"nerd\", \"unicode\", \"ascii\""));
    }

    #[test]
    fn a_problem_names_its_file_its_key_and_the_reason() {
        let problem =
            Problem { file: "/c/koalaty/config.toml".into(), key: "keys.leave".into(), reason: "unknown field".into() };
        assert_eq!(problem.to_string(), "/c/koalaty/config.toml: keys.leave: unknown field");
        let whole =
            Problem { file: "/c/koalaty/keys.toml".into(), key: String::new(), reason: "cannot be read".into() };
        assert_eq!(whole.to_string(), "/c/koalaty/keys.toml: cannot be read");
    }
}
