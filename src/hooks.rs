//! `koalaty hooks`: makes coding agents report their status.
//!
//! An agent's status reaches koalaty as OSC 7501, which herdr-core reads from
//! the terminal. Most harnesses write it themselves. For the ones that do
//! not, or did not in older versions, koalaty ships a script and wires it to
//! the harness's hook events. The script and the wiring are in `hooks/` and
//! built into the binary.
//!
//! Installing never drops what is in a settings file. Only the value of its
//! `hooks` key is written anew: koalaty's entries of before come out, the
//! current ones go in, and every other byte of the file stays as it is. The
//! file it replaces is kept beside it under a name with the time in it.

mod json;

use crate::agents;
use anyhow::{Context, Result, anyhow, bail};
use json::{Document, Json, Text, field};
use serde_json::json;
use std::collections::HashMap;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The script every hook runs.
const SCRIPT: &str = include_str!("../hooks/koalaty-status.sh");
/// Where the script is, under koalaty's data folder.
const SCRIPT_PATH: &str = "hooks/koalaty-status.sh";
/// What tells a hook entry of koalaty's from any other: the end of the
/// script's path, wherever the data folder is.
const MARK: &str = "/koalaty/hooks/koalaty-status.sh";
/// Status scripts someone wired up by hand: this script somewhere else, and the one for Claude Code of before.
const BY_HAND: [&str; 2] = ["koalaty-status.sh", "claude-status.sh"];
/// What the wiring files have where the script's path goes.
const PLACE: &str = "{script}";
/// How long a harness may take to say its version.
const VERSION_WAIT: Duration = Duration::from_secs(3);

// ---- merging hook entries into a settings file ----

/// Whether a hook entry runs a script whose path has `mark` in it.
fn runs(entry: &Json, mark: &str) -> bool {
    let Json::Object(fields) = entry else { return false };
    fields.iter().any(|(_, value)| matches!(value, Json::Text(text) if text.value.contains(mark)))
}

/// Whether a hook entry runs koalaty's script.
fn ours(entry: &Json) -> bool {
    runs(entry, MARK)
}

/// Takes koalaty's entries out of a `hooks` object, whatever events they are
/// under. A group or an event that held nothing else goes with them. True
/// when something was taken out.
fn strip(hooks: &mut Vec<(Text, Json)>) -> bool {
    let mut any = false;
    hooks.retain_mut(|(_, groups)| {
        let Json::List(groups) = groups else { return true };
        let mut touched = false;
        groups.retain_mut(|group| {
            if ours(group) {
                touched = true;
                return false;
            }
            // A group is a matcher with its handlers under `hooks`.
            let Json::Object(fields) = group else { return true };
            let Some(Json::List(handlers)) = field(fields, "hooks") else { return true };
            let had = handlers.len();
            handlers.retain(|handler| !ours(handler));
            touched |= handlers.len() < had;
            handlers.len() == had || !handlers.is_empty()
        });
        any |= touched;
        !(touched && groups.is_empty())
    });
    any
}

/// The hook entries of a `hooks` object that run a status script koalaty did
/// not install: the commands, as written.
fn by_hand(hooks: &Json) -> Vec<String> {
    let mut found = Vec::new();
    let mut look = |entry: &Json| {
        let Json::Object(fields) = entry else { return };
        for (_, value) in fields {
            if let Json::Text(text) = value
                && BY_HAND.iter().any(|name| text.value.contains(name))
                && !text.value.contains(MARK)
            {
                found.push(text.value.clone());
            }
        }
    };
    let Json::Object(events) = hooks else { return found };
    for (_, groups) in events {
        let Json::List(groups) = groups else { continue };
        for group in groups {
            look(group);
            let Json::Object(fields) = group else { continue };
            for (key, handlers) in fields {
                if let (true, Json::List(handlers)) = (key.value == "hooks", handlers) {
                    handlers.iter().for_each(&mut look);
                }
            }
        }
    }
    found
}

/// The `hooks` object of a settings file with koalaty's entries taken out
/// and, with `wiring`, the current ones added at the end of each event.
/// `wiring` is an object of events, each with the groups to add.
fn rewired(old: Option<&Json>, wiring: Option<&Json>) -> Result<Json> {
    let mut hooks = match old {
        Some(Json::Object(hooks)) => hooks.clone(),
        Some(_) => bail!("its \"hooks\" is not an object"),
        None => Vec::new(),
    };
    strip(&mut hooks);
    if let Some(Json::Object(events)) = wiring {
        for (event, groups) in events {
            let Json::List(groups) = groups else { continue };
            if field(&mut hooks, &event.value).is_none() {
                hooks.push((event.clone(), Json::List(Vec::new())));
            }
            match field(&mut hooks, &event.value) {
                Some(Json::List(list)) => list.extend(groups.iter().cloned()),
                _ => bail!("its hooks for {} are not a list", event.value),
            }
        }
    }
    Ok(Json::Object(hooks))
}

/// What a file's top object is indented with, or None for a file on one line.
fn indent_of(text: &str, doc: &Document) -> Option<String> {
    if !text[doc.open..doc.close].contains('\n') && !doc.members.is_empty() {
        return None;
    }
    let before = doc.members.first().map_or("", |first| &text[doc.open + 1..first.key_at]);
    let indent = before.rsplit('\n').next().filter(|_| before.contains('\n')).unwrap_or("");
    Some(if indent.is_empty() { "  ".to_string() } else { indent.to_string() })
}

/// A settings file with its hooks rewired: see `rewired`. Only the value of
/// its `hooks` key is written anew. Everything else in the file stays byte
/// for byte. None when the hooks are the same after, however they are laid out.
fn merged(text: &str, wiring: Option<&Json>) -> Result<Option<String>> {
    if text.trim().is_empty() {
        // A file that is not there, or is empty: a new one.
        let Some(wiring) = wiring else { return Ok(None) };
        return Ok(Some(format!("{{\n  \"hooks\": {}\n}}\n", rewired(None, Some(wiring))?.print(Some("  "), "  "))));
    }
    let doc = Document::parse(text)?;
    let mut hooks = doc.members.iter().enumerate().filter(|(_, member)| member.key.value == "hooks");
    let found = hooks.next();
    if hooks.next().is_some() {
        bail!("it has \"hooks\" twice");
    }
    let old = found.map(|(_, member)| &member.value);
    let new = rewired(old, wiring)?;
    if old == Some(&new) || (old.is_none() && wiring.is_none()) {
        return Ok(None);
    }
    let indent = indent_of(text, &doc);
    let value = new.print(indent.as_deref(), indent.as_deref().unwrap_or(""));
    let emptied = wiring.is_none() && new == Json::Object(Vec::new());
    let (from, to, with) = match (found, &indent) {
        // Koalaty's entries were all there was: the key goes too, with the comma that set it apart.
        (Some((_, _)), _) if emptied && doc.members.len() == 1 => (doc.open + 1, doc.close, String::new()),
        (Some((0, member)), _) if emptied => (member.key_at, doc.members[1].key_at, String::new()),
        (Some((n, member)), _) if emptied => (doc.members[n - 1].end, member.end, String::new()),
        (Some((_, member)), _) => (member.value_at, member.end, value),
        // No hooks yet: a new key after the last one.
        (None, Some(indent)) => match doc.members.last() {
            Some(last) => (last.end, last.end, format!(",\n{indent}\"hooks\": {value}")),
            None => (doc.open + 1, doc.close, format!("\n{indent}\"hooks\": {value}\n")),
        },
        (None, None) => {
            let Some(last) = doc.members.last() else { bail!("the settings file has no key to add the hooks after") };
            (last.end, last.end, format!(",\"hooks\":{value}"))
        }
    };
    Ok(Some(format!("{}{with}{}", &text[..from], &text[to..])))
}

/// The `hooks` object of a settings file, when it can be read.
fn hooks_of(text: &str) -> Option<Json> {
    let doc = Document::parse(text).ok()?;
    doc.members.into_iter().find(|member| member.key.value == "hooks").map(|member| member.value)
}

/// Whether a settings file has hook entries of koalaty's.
fn has_ours(text: &str) -> bool {
    match hooks_of(text) {
        Some(Json::Object(mut hooks)) => strip(&mut hooks),
        _ => false,
    }
}

// ---- where things are ----

/// What of the environment the command reads: the home folder, the
/// variables that move a config folder, where programs are looked up, and the time.
pub struct Env {
    pub home: PathBuf,
    pub vars: HashMap<String, String>,
    pub path: Vec<PathBuf>,
    /// Seconds since 1970, for the names of the copies of replaced files.
    pub now: u64,
}

impl Env {
    /// The environment koalaty runs in.
    pub fn real() -> Env {
        let vars = std::env::vars_os()
            .filter_map(|(key, value)| Some((key.into_string().ok()?, value.into_string().ok()?)))
            .collect();
        let path = std::env::var_os("PATH").map(|path| std::env::split_paths(&path).collect()).unwrap_or_default();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
        Env { home: std::env::home_dir().unwrap_or_else(|| "/".into()), vars, path, now }
    }

    /// A folder a variable names, when it is set. `~/` at its start is the home folder.
    fn var(&self, name: &str) -> Option<PathBuf> {
        let value = self.vars.get(name).filter(|value| !value.is_empty())?;
        Some(match value.strip_prefix("~/") {
            Some(rest) => self.home.join(rest),
            None => PathBuf::from(value),
        })
    }

    /// Koalaty's data folder: `$XDG_DATA_HOME/koalaty`, else `~/.local/share/koalaty`.
    fn data(&self) -> PathBuf {
        self.var("XDG_DATA_HOME").unwrap_or_else(|| self.home.join(".local/share")).join("koalaty")
    }

    fn script(&self) -> PathBuf {
        self.data().join(SCRIPT_PATH)
    }

    /// A program on the path.
    fn which(&self, program: &str) -> Option<PathBuf> {
        self.path.iter().map(|dir| dir.join(program)).find(|file| file.is_file())
    }

    /// What `program --version` says, as three numbers. None when it is not there, or takes too long.
    fn version(&self, program: &str) -> Option<[u32; 3]> {
        use std::process::{Command, Stdio};
        let mut child = Command::new(self.which(program)?)
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let started = Instant::now();
        while child.try_wait().ok()?.is_none() {
            if started.elapsed() > VERSION_WAIT {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        version(&String::from_utf8_lossy(&child.wait_with_output().ok()?.stdout))
    }
}

/// The first `1.2.3` in a text.
fn version(text: &str) -> Option<[u32; 3]> {
    text.split(|c: char| !c.is_ascii_digit() && c != '.').find_map(|word| {
        let mut parts = word.split('.').map(|part| part.parse::<u32>().ok());
        Some([parts.next()??, parts.next()??, parts.next()??])
    })
}

/// A path as a word of a shell command.
fn quoted(path: &Path) -> String {
    let text = path.to_string_lossy();
    let plain = !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || "_./-+".contains(c));
    if plain { text.into_owned() } else { format!("'{}'", text.replace('\'', "'\\''")) }
}

/// A time as `20261217-221530`, in UTC.
fn stamp(seconds: u64) -> String {
    let (days, rest) = (seconds / 86400, seconds % 86400);
    // Days since 1970 to a date, after Howard Hinnant's civil_from_days.
    let z = days as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}{month:02}{day:02}-{:02}{:02}{:02}", rest / 3600, rest % 3600 / 60, rest % 60)
}

// ---- the harnesses ----

/// How a harness comes to report its status.
enum Wiring {
    /// It always wrote OSC 7501 itself, or koalaty has no hook for the versions that did not.
    Native,
    /// Entries in the `hooks` object of a JSON settings file. `events` is the object to merge in.
    Settings { file: fn(&Env) -> PathBuf, events: &'static str },
    /// Files of koalaty's own in a folder the harness reads. With `folder`,
    /// the folder is koalaty's too and goes when it is empty.
    Files { files: fn(&Env) -> Vec<(PathBuf, &'static str)>, folder: Option<fn(&Env) -> PathBuf> },
    /// It has nothing koalaty could hook.
    Nothing,
}

/// A coding agent harness.
struct Harness {
    /// What it is called on the command line.
    id: &'static str,
    name: &'static str,
    /// What it reports as `app`. The hook reports the same.
    app: &'static str,
    /// Its program, to tell whether it is installed and which version it is.
    program: &'static str,
    /// Its config folders, to tell the same.
    folders: fn(&Env) -> Vec<PathBuf>,
    /// The first version that reports its status itself, for a harness that has a hook for the ones before.
    since: Option<[u32; 3]>,
    wiring: Wiring,
    /// What to know about it, in one or two sentences.
    note: &'static str,
}

impl Harness {
    fn hooked(&self) -> bool {
        matches!(self.wiring, Wiring::Settings { .. } | Wiring::Files { .. })
    }

    /// Its version, when it is one that reports its status itself.
    fn reports_itself(&self, env: &Env) -> Option<[u32; 3]> {
        let since = self.since?;
        env.version(self.program).filter(|found| *found >= since)
    }
}

fn claude_folder(env: &Env) -> PathBuf {
    env.var("CLAUDE_CONFIG_DIR").unwrap_or_else(|| env.home.join(".claude"))
}

fn gemini_folder(env: &Env) -> PathBuf {
    env.var("GEMINI_CLI_HOME").unwrap_or_else(|| env.home.clone()).join(".gemini")
}

fn copilot_folder(env: &Env) -> PathBuf {
    env.var("COPILOT_HOME").unwrap_or_else(|| env.home.join(".copilot"))
}

fn qwen_folder(env: &Env) -> PathBuf {
    env.var("QWEN_HOME").unwrap_or_else(|| env.home.join(".qwen"))
}

/// goose keeps everything under `GOOSE_PATH_ROOT` when that is an absolute path.
fn goose_root(env: &Env) -> Option<PathBuf> {
    env.var("GOOSE_PATH_ROOT").filter(|root| root.is_absolute())
}

fn goose_plugin(env: &Env) -> PathBuf {
    goose_root(env).unwrap_or_else(|| env.home.clone()).join(".agents/plugins/koalaty-status")
}

fn config(env: &Env, name: &str) -> PathBuf {
    env.var("XDG_CONFIG_HOME").unwrap_or_else(|| env.home.join(".config")).join(name)
}

const HARNESSES: &[Harness] = &[
    Harness {
        id: "claude",
        name: "Claude Code",
        app: "claude-code",
        program: "claude",
        folders: |env| vec![claude_folder(env)],
        since: Some([2, 1, 295]),
        wiring: Wiring::Settings {
            file: |env| claude_folder(env).join("settings.json"),
            events: include_str!("../hooks/claude.json"),
        },
        note: "Reports itself since 2.1.295. The hook is for older versions.",
    },
    Harness {
        id: "codex",
        name: "Codex CLI",
        app: "codex",
        program: "codex",
        folders: |env| vec![env.var("CODEX_HOME").unwrap_or_else(|| env.home.join(".codex"))],
        since: None,
        wiring: Wiring::Native,
        note: "Reports itself since 0.163.0.",
    },
    Harness {
        id: "opencode",
        name: "opencode",
        app: "opencode",
        program: "opencode",
        folders: |env| vec![config(env, "opencode")],
        since: None,
        wiring: Wiring::Native,
        note: "Reports itself since 2.0.29. It says done only with experimental.terminal-results set.",
    },
    Harness {
        id: "pi",
        name: "pi",
        app: "pi",
        program: "pi",
        folders: |env| vec![env.home.join(".pi")],
        since: None,
        wiring: Wiring::Native,
        note: "Reports itself.",
    },
    Harness {
        id: "omp",
        name: "oh-my-pi",
        app: "omp",
        program: "omp",
        folders: |env| vec![env.home.join(".omp")],
        since: None,
        wiring: Wiring::Native,
        note: "Reports itself.",
    },
    Harness {
        id: "crush",
        name: "Crush",
        app: "crush",
        program: "crush",
        folders: |env| vec![config(env, "crush")],
        since: None,
        wiring: Wiring::Native,
        note: "Reports itself.",
    },
    Harness {
        id: "amp",
        name: "Amp",
        app: "amp",
        program: "amp",
        folders: |env| vec![config(env, "amp")],
        since: None,
        wiring: Wiring::Native,
        note: "Reports itself.",
    },
    Harness {
        id: "goose",
        name: "goose",
        app: "goose",
        program: "goose",
        folders: |env| match goose_root(env) {
            Some(root) => vec![root.join("config")],
            None => vec![config(env, "goose"), env.home.join("Library/Application Support/Block/goose")],
        },
        since: Some([1, 56, 0]),
        wiring: Wiring::Files {
            files: |env| {
                let plugin = goose_plugin(env);
                vec![
                    (plugin.join("plugin.json"), include_str!("../hooks/goose-plugin.json")),
                    (plugin.join("hooks/hooks.json"), include_str!("../hooks/goose-hooks.json")),
                ]
            },
            folder: Some(goose_plugin),
        },
        note: "Reports itself since 1.56.0. The hook is for older versions and never says blocked.",
    },
    Harness {
        id: "qwen",
        name: "Qwen Code",
        app: "qwen-code",
        program: "qwen",
        folders: |env| vec![qwen_folder(env)],
        since: Some([0, 27, 0]),
        wiring: Wiring::Settings {
            file: |env| qwen_folder(env).join("settings.json"),
            events: include_str!("../hooks/qwen.json"),
        },
        note: "Reports itself since 0.27.0. The hook is for older versions.",
    },
    Harness {
        id: "copilot",
        name: "GitHub Copilot CLI",
        app: "copilot",
        program: "copilot",
        folders: |env| vec![copilot_folder(env)],
        since: Some([1, 0, 107]),
        wiring: Wiring::Files {
            files: |env| vec![(copilot_folder(env).join("hooks/koalaty.json"), include_str!("../hooks/copilot.json"))],
            folder: None,
        },
        note: "Reports itself since 1.0.107, by its changelog. The hook is for older versions.",
    },
    Harness {
        id: "gemini",
        name: "Gemini CLI",
        app: "gemini",
        program: "gemini",
        folders: |env| vec![gemini_folder(env)],
        since: None,
        wiring: Wiring::Settings {
            file: |env| gemini_folder(env).join("settings.json"),
            events: include_str!("../hooks/gemini.json"),
        },
        note: "",
    },
    Harness {
        id: "cursor",
        name: "Cursor CLI",
        app: "cursor",
        program: "cursor-agent",
        folders: |env| vec![env.var("CURSOR_CONFIG_DIR").unwrap_or_else(|| env.home.join(".cursor"))],
        since: None,
        wiring: Wiring::Nothing,
        note: "Its hooks have no event for waiting on the person. No status.",
    },
    Harness {
        id: "aider",
        name: "Aider",
        app: "aider",
        program: "aider",
        folders: |env| vec![env.home.join(".aider")],
        since: None,
        wiring: Wiring::Nothing,
        note: "It can run a command when it waits, and nothing when it starts to work. No status.",
    },
];

fn harness(id: &str) -> Result<&'static Harness> {
    let known = || HARNESSES.iter().map(|h| h.id).collect::<Vec<_>>().join(", ");
    let by_id = HARNESSES.iter().find(|h| h.id == id || h.app == id);
    // Any name of the agent will do: `claude-code`, `oh-my-pi`.
    let by_name = || agents::find(id).and_then(|agent| HARNESSES.iter().find(|h| h.id == agent.key));
    by_id.or_else(by_name).ok_or_else(|| anyhow!("unknown harness {id:?}. Known: {}", known()))
}

// ---- what to change ----

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Create,
    Update,
    Remove,
    Unchanged,
}

impl Action {
    fn word(self) -> &'static str {
        match self {
            Action::Create => "create",
            Action::Update => "update",
            Action::Remove => "remove",
            Action::Unchanged => "unchanged",
        }
    }
}

/// One file and what happens to it.
#[derive(Debug, PartialEq)]
struct Change {
    path: PathBuf,
    action: Action,
    /// What it held when the change was planned. None when it was not there.
    old: Option<String>,
    /// What it holds after.
    content: Option<String>,
    /// It is a program.
    runs: bool,
    /// Where the copy of the file it replaces goes. Files koalaty made get none.
    backup: Option<PathBuf>,
    /// A folder to remove after, when nothing is left in it.
    tidy: Option<PathBuf>,
}

impl Change {
    /// The change that makes a file of koalaty's own hold `content`.
    fn own(path: PathBuf, content: String, runs: bool) -> Result<Change> {
        let old = read(&path)?;
        let action = match &old {
            Some(old) if *old == content => Action::Unchanged,
            Some(_) => Action::Update,
            None => Action::Create,
        };
        Ok(Change { path, action, old, content: Some(content), runs, backup: None, tidy: None })
    }
}

/// A file's text. None when it is not there.
fn read(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
    }
}

/// The file a path leads to, through links. A link to a file that is not there yet leads to where it would be.
fn target(path: &Path) -> PathBuf {
    let mut path = path.to_path_buf();
    for _ in 0..16 {
        let Ok(link) = std::fs::read_link(&path) else { break };
        path = path.parent().map_or(link.clone(), |folder| folder.join(&link));
    }
    path
}

/// A name for the copy of a file that is about to be replaced, with the time in it. Never one that is taken.
fn backup_of(path: &Path, env: &Env) -> PathBuf {
    let name = |n: u32| {
        let again = if n > 1 { format!("-{n}") } else { String::new() };
        PathBuf::from(format!("{}.koalaty.{}{again}.bak", path.display(), stamp(env.now)))
    };
    (1..).map(name).find(|name| !name.exists()).expect("a free name")
}

/// A wiring file's text with the script's path filled in.
fn filled(template: &str, env: &Env) -> Json {
    Json::parse(template).expect("a wiring file is JSON").replaced(PLACE, &quoted(&env.script()))
}

/// A file of koalaty's own, as text.
fn own_text(template: &str, env: &Env) -> String {
    filled(template, env).print(Some("  "), "") + "\n"
}

/// The files that change when a harness's hooks go in, or out with `remove`.
fn plan(harness: &Harness, env: &Env, remove: bool) -> Result<Vec<Change>> {
    use std::os::unix::fs::PermissionsExt;
    let mut changes = Vec::new();
    if !remove && harness.hooked() {
        changes.push(Change::own(env.script(), SCRIPT.to_string(), true)?);
    }
    match &harness.wiring {
        Wiring::Native | Wiring::Nothing => {}
        Wiring::Settings { file, events } => {
            let path = file(env);
            let old = read(&path)?;
            let wiring = (!remove).then(|| filled(events, env));
            let new = merged(old.as_deref().unwrap_or(""), wiring.as_ref()).with_context(|| {
                let by_hand =
                    format!("Add the hooks by hand: `koalaty hooks install {} --print` shows them", harness.id);
                format!("cannot read {} as JSON. Nothing was changed. {by_hand}", path.display())
            });
            let new = match new {
                Ok(new) => new,
                // What cannot be read holds no hooks koalaty wrote.
                Err(_) if remove => None,
                Err(e) => return Err(e),
            };
            let action = match (&new, &old) {
                (Some(_), Some(_)) => Action::Update,
                (Some(_), None) => Action::Create,
                (None, _) => Action::Unchanged,
            };
            if action == Action::Update {
                let mode = std::fs::metadata(&path).map_or(0o644, |file| file.permissions().mode());
                if mode & 0o222 == 0 {
                    bail!("{} is read-only. Nothing was changed", path.display());
                }
            }
            if old.is_some() || !remove {
                let backup = (action == Action::Update).then(|| backup_of(&path, env));
                let content = new.or_else(|| old.clone());
                changes.push(Change { path, action, old, content, runs: false, backup, tidy: None });
            }
        }
        Wiring::Files { files, folder } => {
            for (path, template) in files(env) {
                if !remove {
                    changes.push(Change::own(path, own_text(template, env), false)?);
                    continue;
                }
                let Some(old) = read(&path)? else { continue };
                // In a folder of koalaty's every file is. Elsewhere only one that runs the script.
                if folder.is_none() && !old.contains(MARK) {
                    bail!(
                        "{} is not koalaty's: it does not run the status script. Nothing was changed",
                        path.display()
                    );
                }
                let tidy = folder.map(|folder| folder(env));
                changes.push(Change {
                    path,
                    action: Action::Remove,
                    old: Some(old),
                    content: None,
                    runs: false,
                    backup: None,
                    tidy,
                });
            }
        }
    }
    Ok(changes)
}

/// Writes a file through a temporary one beside it, so a reader never sees
/// half of it. The temporary one has the file's mode from the start: a
/// settings file with secrets in it is never more open than it was.
fn write(change: &Change) -> Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    // A settings file may be a link into a dotfiles folder: write what it points to.
    let path = target(&change.path);
    let folder = path.parent().ok_or_else(|| anyhow!("{} has no folder", path.display()))?;
    // Folders are made on the way to the file koalaty names, never to where a link points.
    if path == change.path {
        std::fs::create_dir_all(folder).with_context(|| format!("cannot make {}", folder.display()))?;
    } else if !folder.is_dir() {
        bail!("{} is a link to {}, whose folder is not there", change.path.display(), path.display());
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temporary = folder.join(format!(".{name}.koalaty.{}", std::process::id()));
    let old = std::fs::metadata(&path).ok().map(|old| old.permissions().mode() & 0o7777);
    let (mode, exact) = mode_for(old, change.runs);
    let done = (|| {
        let _ = std::fs::remove_file(&temporary);
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(mode).open(&temporary)?;
        file.write_all(change.content.as_deref().unwrap_or("").as_bytes())?;
        // The mode given at the start is cut by the umask, which is right for a new file and wrong for one
        // that was there: it keeps the mode it had.
        if exact {
            file.set_permissions(std::fs::Permissions::from_mode(mode))?;
        }
        file.sync_all()?;
        // Someone else may have written the file since it was read: their change must not be lost.
        if read(&path).ok().flatten() != change.old {
            return Err(std::io::Error::other("it changed while koalaty worked. Run the command again"));
        }
        std::fs::rename(&temporary, &path)
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    done.with_context(|| format!("cannot write {}", path.display()))
}

/// The mode a file is written with, and whether it is set exactly. A file that was there keeps its mode, and a
/// program can still be run by everyone who could run it. A new file is as open as the user's umask lets new
/// files be: a settings file may come to hold a key.
fn mode_for(old: Option<u32>, runs: bool) -> (u32, bool) {
    match (old, runs) {
        (Some(old), true) => (old | 0o755, true),
        (Some(old), false) => (old, true),
        (None, true) => (0o755, false),
        (None, false) => (0o644, false),
    }
}

/// Makes the changes. A file of someone else's that is replaced leaves a copy beside it.
fn apply(changes: &[Change]) -> Result<()> {
    for change in changes {
        match change.action {
            Action::Unchanged => {}
            Action::Create | Action::Update => {
                if let Some(backup) = &change.backup {
                    std::fs::copy(&change.path, backup)
                        .with_context(|| format!("cannot write {}", backup.display()))?;
                }
                write(change)?;
            }
            Action::Remove => {
                std::fs::remove_file(&change.path)
                    .with_context(|| format!("cannot remove {}", change.path.display()))?;
                // Only folders that are empty go: remove_dir refuses the others.
                let mut folder = change.path.parent();
                while let (Some(dir), Some(top)) = (folder, &change.tidy) {
                    if !dir.starts_with(top) || std::fs::remove_dir(dir).is_err() {
                        break;
                    }
                    folder = dir.parent();
                }
            }
        }
    }
    Ok(())
}

// ---- what is there ----

/// Whether a harness is on this machine: its program is on the path, or a config folder of its is there.
fn detected(harness: &Harness, env: &Env) -> bool {
    env.which(harness.program).is_some() || (harness.folders)(env).iter().any(|folder| folder.is_dir())
}

/// Whether koalaty's hooks are in: `yes`, `outdated` when a koalaty wrote
/// other ones, `not needed` when they are in and the harness reports itself
/// by now, `no`, or None for a harness that takes none.
fn installed(harness: &Harness, env: &Env) -> Option<&'static str> {
    let script = std::fs::read_to_string(env.script()).is_ok_and(|text| text == SCRIPT);
    let state = match &harness.wiring {
        Wiring::Native | Wiring::Nothing => return None,
        Wiring::Settings { file, events } => {
            let text = std::fs::read_to_string(file(env)).unwrap_or_default();
            let current = matches!(merged(&text, Some(&filled(events, env))), Ok(None));
            match (current, has_ours(&text)) {
                (true, _) if script => "yes",
                (false, false) => "no",
                _ => "outdated",
            }
        }
        Wiring::Files { files, .. } => {
            let files = files(env);
            // The file may have been laid out anew since: what counts is what it says.
            let is = |(path, template): &(PathBuf, &str)| {
                let text = std::fs::read_to_string(path).unwrap_or_default();
                Json::parse(text.trim()).is_ok_and(|json| json == filled(template, env))
            };
            match (files.iter().all(is), files.iter().any(|(path, _)| path.exists())) {
                (true, _) if script => "yes",
                (false, false) => "no",
                _ => "outdated",
            }
        }
    };
    // The version is asked only where a hook is in: asking takes a moment.
    Some(if state != "no" && harness.reports_itself(env).is_some() { "not needed" } else { state })
}

/// What a harness's status comes from, in a word or two.
fn reports(harness: &Harness) -> &'static str {
    match (&harness.wiring, harness.since) {
        (Wiring::Native, _) => "itself",
        (Wiring::Nothing, _) => "nothing",
        (_, Some(_)) => "itself, hook",
        (_, None) => "hook",
    }
}

/// `koalaty hooks list`, as JSON.
pub fn list(env: &Env) -> serde_json::Value {
    let rows = HARNESSES.iter().map(|h| {
        let files = match &h.wiring {
            Wiring::Settings { file, .. } => vec![file(env)],
            Wiring::Files { files, .. } => files(env).into_iter().map(|(path, _)| path).collect(),
            _ => Vec::new(),
        };
        let installed = installed(h, env);
        let mut note = h.note.to_string();
        if installed == Some("not needed") {
            note = format!(
                "This {} reports itself and the hook reports over it. Take it out: koalaty hooks uninstall {}",
                h.name, h.id
            );
        }
        json!({
            "harness": h.id,
            "name": h.name,
            "app": h.app,
            "native": matches!(h.wiring, Wiring::Native) || h.since.is_some(),
            "native_since": h.since.map(|[a, b, c]| format!("{a}.{b}.{c}")),
            "hook": h.hooked(),
            "detected": detected(h, env),
            "installed": installed,
            "files": files,
            "note": note,
        })
    });
    json!({"script": env.script(), "harnesses": rows.collect::<Vec<_>>()})
}

fn list_text(list: &serde_json::Value) -> String {
    let mut out = format!(
        "{:<10} {:<20} {:<14} {:<9} {:<11} {}\n",
        "HARNESS", "NAME", "REPORTS", "DETECTED", "INSTALLED", "NOTE"
    );
    for (row, harness) in list["harnesses"].as_array().into_iter().flatten().zip(HARNESSES) {
        let detected = if row["detected"] == true { "yes" } else { "no" };
        let (installed, note) = (row["installed"].as_str().unwrap_or("-"), row["note"].as_str().unwrap_or(""));
        let line = format!(
            "{:<10} {:<20} {:<14} {:<9} {:<11} {note}",
            harness.id,
            harness.name,
            reports(harness),
            detected,
            installed
        );
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

// ---- the command ----

const USAGE: &str = "Usage: koalaty hooks [list] [--json]
       koalaty hooks install <harness> [--dry-run] [--print] [--force] [--json]
       koalaty hooks uninstall <harness> [--dry-run] [--print] [--json]
       koalaty hooks script [--json]

Makes coding agents report their status (working, blocked, done, idle), which
koalaty and the Herdr app show. list says for every harness koalaty knows
whether it reports by itself or through a hook, whether it is on this machine
and whether the hook is installed. install puts koalaty's status script in
its data folder and adds it to the harness's hook settings. Only the hooks in
the settings file change, the rest of the file stays byte for byte, and the
file it replaces is kept beside it as <name>.koalaty.<time>.bak. Installing
again changes nothing. A harness that reports by itself gets no hook unless
--force is given: the hook would report over it. uninstall takes the hooks
out again. --dry-run says what would change and --print also prints the
files as they would be. Neither changes anything. For a settings file
koalaty cannot rewrite, such as one with comments, install --print shows
the hooks to add by hand. script installs only the
script and prints its path, for a harness you wire up yourself. Prints JSON
with --json, and when piped for every command but script.";

/// What happened, or would, as JSON.
fn outcome(harness: &Harness, changes: &[Change], notes: &[String], dry: bool, print: bool) -> serde_json::Value {
    let files = changes.iter().map(|change| {
        let mut file = json!({"path": change.path, "action": change.action.word(), "backup": change.backup});
        if print {
            file["content"] = json!(change.content);
        }
        file
    });
    json!({
        "harness": harness.id,
        "changed": changes.iter().any(|change| change.action != Action::Unchanged),
        "dry_run": dry,
        "files": files.collect::<Vec<_>>(),
        "notes": notes,
    })
}

fn outcome_text(harness: &Harness, changes: &[Change], notes: &[String], dry: bool, print: bool) -> String {
    let mut out = String::new();
    let will = if dry { "would " } else { "" };
    for change in changes {
        let backup = change
            .backup
            .as_ref()
            .map(|path| format!(" (copy of the old one: {})", path.display()))
            .unwrap_or_default();
        out.push_str(&format!("{will}{} {}{backup}\n", change.action.word(), change.path.display()));
    }
    if changes.iter().all(|change| change.action == Action::Unchanged) {
        out.push_str(&format!("{}: nothing to change\n", harness.id));
    }
    for change in changes.iter().filter(|change| print && change.action != Action::Unchanged) {
        out.push_str(&format!("\n# {}\n{}", change.path.display(), change.content.as_deref().unwrap_or("(removed)\n")));
    }
    for note in notes {
        out.push_str(&format!("{note}\n"));
    }
    out
}

/// What to tell about the hooks of a harness that went in, or out.
fn notes(harness: &Harness, env: &Env, remove: bool) -> Vec<String> {
    let mut notes = Vec::new();
    match (&harness.wiring, remove) {
        (Wiring::Native, _) => {
            notes.push(format!("{} reports its status itself. There is nothing to install.", harness.name))
        }
        (Wiring::Nothing, _) => notes.push(format!("{} has no hook koalaty can use. {}", harness.name, harness.note)),
        (_, true) => notes.push(format!(
            "The status script stays, other harnesses may use it. Restart {} to drop the hooks.",
            harness.name
        )),
        (_, false) => {
            notes.push(format!("Restart {} to load the hooks.", harness.name));
            if !harness.note.is_empty() {
                notes.push(harness.note.to_string());
            }
        }
    }
    // Hooks someone wired up by hand report as well, and the two would write over each other.
    if let Wiring::Settings { file, .. } = &harness.wiring {
        let path = file(env);
        let others = hooks_of(&std::fs::read_to_string(&path).unwrap_or_default())
            .map(|hooks| by_hand(&hooks))
            .unwrap_or_default();
        if let Some(first) = others.first() {
            let (count, path) = (others.len(), path.display());
            notes.push(format!(
                "{path} has {count} hook entries koalaty did not write that run a status script, such as: {first}"
            ));
            notes.push("They report as well, and the two write over each other. Take them out by hand.".to_string());
        }
    }
    notes
}

/// Runs `koalaty hooks ...` in `env`. Returns the JSON and the text to print.
fn run_in(env: &Env, args: &[String]) -> Result<(serde_json::Value, String)> {
    let mut words = Vec::new();
    let (mut dry, mut print, mut force) = (false, false, false);
    for arg in args {
        match arg.as_str() {
            "--dry-run" => dry = true,
            "--print" => print = true,
            "--force" => force = true,
            "--json" => {}
            flag if flag.starts_with('-') => bail!("unknown option {flag}\n{USAGE}"),
            word => words.push(word),
        }
    }
    let dry = dry || print;
    let remove = match words.as_slice() {
        [] | ["list"] => {
            let list = list(env);
            let text = list_text(&list);
            return Ok((list, text));
        }
        ["script"] => {
            let change = Change::own(env.script(), SCRIPT.to_string(), true)?;
            if !dry {
                apply(std::slice::from_ref(&change))?;
            }
            let path = change.path.display().to_string();
            return Ok((json!({"script": path, "action": change.action.word(), "dry_run": dry}), format!("{path}\n")));
        }
        ["install", _] => false,
        ["uninstall", _] => true,
        _ => bail!("{USAGE}"),
    };
    let harness = harness(words[1])?;
    let mut notes = Vec::new();
    // A harness that reports itself and through a hook writes each status twice, and the hook's has less in it.
    if let (true, false, false, Some([a, b, c])) = (harness.hooked(), remove, force, harness.reports_itself(env)) {
        let why = format!(
            "{} {a}.{b}.{c} reports its status itself. The hook is for older versions and would report over it",
            harness.name
        );
        if !dry {
            bail!("{why}. --force installs it anyway");
        }
        notes.push(format!("{why}. Without --force it is not installed."));
    }
    let changes = match plan(harness, env, remove) {
        Ok(changes) => changes,
        // The settings file cannot be rewritten, for example because it has comments. Its error sends the
        // user here for the hooks to add by hand, so they are shown as they stand in a file with nothing else.
        Err(error) if print && !remove => {
            let Wiring::Settings { events, .. } = &harness.wiring else { return Err(error) };
            let Some(hooks) = merged("", Some(&filled(events, env))).ok().flatten() else { return Err(error) };
            let said = format!("{error:#}");
            let value = json!({
                "harness": harness.id, "changed": false, "dry_run": true, "files": [], "notes": [said], "hooks": hooks,
            });
            return Ok((value, format!("{said}\n\n# the hooks, to add by hand\n{hooks}")));
        }
        Err(error) => return Err(error),
    };
    if !dry {
        apply(&changes)?;
    }
    notes.extend(self::notes(harness, env, remove));
    let text = outcome_text(harness, &changes, &notes, dry, print);
    Ok((outcome(harness, &changes, &notes, dry, print), text))
}

/// `koalaty hooks ...`.
pub fn run(args: Vec<String>) -> Result<()> {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        crate::cli::print(&format!("{USAGE}\n"));
        return Ok(());
    }
    let (value, text) = run_in(&Env::real(), &args)?;
    // `script` prints the path alone also when piped: `$(koalaty hooks script)` is how a harness is wired up.
    let path_only = args.iter().find(|arg| !arg.starts_with("--")).is_some_and(|word| word == "script");
    if args.iter().any(|arg| arg == "--json") || (!path_only && !std::io::stdout().is_terminal()) {
        crate::cli::show(&value);
    } else {
        crate::cli::print(&text);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
