//! `koalaty doctor`: checks the setup and prints what a bug report needs.
//! Text on a terminal, JSON when piped or with `--json`. It starts no core
//! and changes nothing but one line in the log.

use crate::config::Config;
use crate::core::{self, Core};
use crate::{compat, hooks, log};
use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::time::Duration;

const USAGE: &str = "Usage: koalaty doctor [--json] [--debug]

Checks the setup and prints what a bug report needs: the versions of
koalaty, hc and the core, the terminal, the config files, the log, the
clipboard tools, the hooks of coding agents and the plugins. Prints text on a terminal
and JSON when piped or with --json. Ends with status 1 when a check failed.
It names no machines and no values of variables, and folders are written
as ~ or as the variable that points at them, so the output can be pasted as it is.";

/// How long the core and `hc` get to answer.
const PATIENCE: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Status {
    Ok,
    /// Nothing to check: a fact for the report.
    Info,
    /// Koalaty runs, with something missing or different.
    Warn,
    /// Koalaty cannot run as it is.
    Fail,
}

impl Status {
    fn word(self) -> &'static str {
        match self {
            Status::Ok => "ok",
            Status::Info => "info",
            Status::Warn => "warn",
            Status::Fail => "fail",
        }
    }
}

/// One line of the report.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub name: &'static str,
    pub status: Status,
    pub text: String,
    /// What to do about it. One line each.
    pub hint: String,
    /// The same as fields, for the JSON.
    pub data: Value,
}

fn check(name: &'static str, status: Status, text: impl Into<String>, data: Value) -> Check {
    Check { name, status, text: text.into(), hint: String::new(), data }
}

impl Check {
    fn hint(mut self, hint: impl Into<String>) -> Check {
        self.hint = hint.into();
        self
    }
}

/// The folders a report names in short, so that it carries no user name and no folder someone chose: the home
/// folder as `~`, and what a variable such as `XDG_CONFIG_HOME` points at as that variable.
pub struct Places {
    /// A folder and what stands for it, the longest folder first.
    known: Vec<(PathBuf, String)>,
    /// The name of the core session, which is the name of its socket.
    session: Option<String>,
}

impl Places {
    fn new(home: &Path, named: &[(&str, Option<PathBuf>)], session: Option<String>) -> Places {
        let mut known: Vec<(PathBuf, String)> = vec![(home.to_path_buf(), "~".to_string())];
        known.extend(named.iter().filter_map(|(name, folder)| Some((folder.clone()?, format!("${name}")))));
        // Nothing is short for the root or for no folder at all.
        known.retain(|(folder, _)| folder.is_absolute() && folder != Path::new("/"));
        known.sort_by_key(|(folder, _)| std::cmp::Reverse(folder.as_os_str().len()));
        Places { known, session: session.filter(|session| !session.trim().is_empty()) }
    }

    /// The places of this process.
    fn of_env() -> Places {
        let folder = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
        let names = [
            "XDG_CONFIG_HOME",
            "XDG_STATE_HOME",
            "XDG_RUNTIME_DIR",
            "XDG_DATA_HOME",
            "XDG_CACHE_HOME",
            "HC_SOCKET",
            "TMPDIR",
            // Where a harness was told to keep its settings, which the hooks check names.
            "CLAUDE_CONFIG_DIR",
            "CODEX_HOME",
            "COPILOT_HOME",
            "CURSOR_CONFIG_DIR",
            "GEMINI_CLI_HOME",
            "GOOSE_PATH_ROOT",
            "QWEN_HOME",
        ];
        let named: Vec<(&str, Option<PathBuf>)> = names.iter().map(|name| (*name, folder(name))).collect();
        Places::new(&std::env::home_dir().unwrap_or_default(), &named, std::env::var("HC_SESSION").ok())
    }

    /// Text with every known folder in it written short, and the session's name out of the socket's.
    fn short(&self, text: &str) -> String {
        let mut out = text.to_string();
        for (folder, stands) in &self.known {
            let Some(folder) = folder.to_str() else { continue };
            let folder = folder.trim_end_matches('/');
            let mut done = String::new();
            let mut rest = out.as_str();
            while let Some(at) = rest.find(folder) {
                let after = &rest[at + folder.len()..];
                // `/home/someone-else` is not under `/home/someone`.
                let whole = after.chars().next().is_none_or(|next| !(next.is_alphanumeric() || "-_.".contains(next)));
                done.push_str(&rest[..at]);
                done.push_str(if whole { stands } else { folder });
                rest = after;
            }
            done.push_str(rest);
            out = done;
        }
        match &self.session {
            Some(session) => out.replace(&format!("/{session}.sock"), "/$HC_SESSION.sock"),
            None => out,
        }
    }
}

/// A path as a report names it.
fn tilde(path: &Path, home: &Places) -> String {
    home.short(&path.display().to_string())
}

/// The first file called `name` in the folders of `PATH` that can be run.
fn find_program(name: &str, folders: &[PathBuf]) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let runs = |path: &PathBuf| {
        std::fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
    };
    folders.iter().map(|folder| folder.join(name)).find(runs)
}

fn path_folders() -> Vec<PathBuf> {
    std::env::var_os("PATH").map(|path| std::env::split_paths(&path).collect()).unwrap_or_default()
}

/// The first line a program prints for `args`, when it answers in time.
async fn first_line(program: &Path, args: &[&str]) -> Option<String> {
    let run =
        tokio::process::Command::new(program).args(args).stdin(std::process::Stdio::null()).kill_on_drop(true).output();
    let out = tokio::time::timeout(PATIENCE, run).await.ok()?.ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().next().map(|line| line.trim().to_string()).filter(|line| !line.is_empty())
}

fn koalaty() -> Check {
    let data = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "matches": {"herdr_app": compat::APP, "herdr_core": compat::CORE, "generation": compat::GENERATION},
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
    });
    let text = format!(
        "{}, made for {}, on {} {}",
        env!("CARGO_PKG_VERSION"),
        compat::matched(),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    check("koalaty", Status::Ok, text, data)
}

async fn hc(home: &Places) -> (Check, Option<String>) {
    let Some(path) = find_program("hc", &path_folders()) else {
        let missing = check("hc", Status::Fail, "not found in PATH", json!({"path": null, "version": null}));
        return (
            missing
                .hint("Koalaty runs on herdr-core. Install it, then try again: https://github.com/herdrdev/herdr-core"),
            None,
        );
    };
    let version = first_line(&path, &["--version"]).await;
    let data = json!({"path": tilde(&path, home), "version": version});
    let found = match &version {
        Some(version) => check("hc", Status::Ok, format!("{version} at {}", tilde(&path, home)), data),
        None => check("hc", Status::Warn, format!("{} did not say its version", tilde(&path, home)), data),
    };
    (found, version.map(|line| line.trim_start_matches("hc ").to_string()))
}

/// The core that is running, and what it says about itself and its machines. None is started.
async fn core_checks(home: &Places, hc_version: Option<&str>) -> Vec<Check> {
    let socket = core::socket_path();
    let shown = tilde(&socket, home);
    // The name of a session is someone's own word: only whether one is set.
    let session = std::env::var("HC_SESSION").is_ok_and(|session| !session.trim().is_empty());
    let connected = tokio::time::timeout(PATIENCE, Core::connect_to(&socket)).await;
    let core = match connected {
        Ok(Ok((core, _incoming))) => core,
        Ok(Err(error)) if !socket.exists() => {
            let data = json!({"socket": shown, "session_set": session, "reachable": false, "error": home.short(&format!("{error:#}"))});
            let none = check("core", Status::Warn, format!("no core is running at {shown}"), data);
            return vec![none.hint("Koalaty starts one with `hc server start` when it opens.")];
        }
        Ok(Err(error)) => {
            let data = json!({"socket": shown, "session_set": session, "reachable": false, "error": home.short(&format!("{error:#}"))});
            return vec![check(
                "core",
                Status::Fail,
                format!("the core at {shown} cannot be used: {}", home.short(&format!("{error:#}"))),
                data,
            )];
        }
        Err(_) => {
            let data = json!({"socket": shown, "session_set": session, "reachable": false, "error": "no answer"});
            let silent = check(
                "core",
                Status::Fail,
                format!("the core at {shown} did not answer in {} s", PATIENCE.as_secs()),
                data,
            );
            return vec![silent];
        }
    };
    let hello = &core.hello;
    let version = if hello.version.is_empty() { "unknown version" } else { hello.version.as_str() };
    let data = json!({
        "socket": shown, "session_set": session, "reachable": true, "version": hello.version,
        "notice": hello.notice, "read_only": hello.read_only,
    });
    let said = hello.read_only.clone().or_else(|| hello.notice.clone());
    let mut checks = vec![match said {
        Some(said) => check("core", Status::Warn, format!("herdr-core {version} at {shown}"), data).hint(said),
        None => check("core", Status::Ok, format!("herdr-core {version} at {shown}"), data),
    }];
    // `hc` on the PATH and the core that runs are updated together. A core started before an update stays the old one.
    if let Some(client) = hc_version.filter(|client| !hello.version.is_empty() && *client != hello.version) {
        let data = json!({"hc": client, "core": hello.version});
        let differs =
            check("versions", Status::Warn, format!("hc is {client} and the running core is {}", hello.version), data);
        checks
            .push(differs.hint("The core was started by another hc. It becomes the new one when it is next started."));
    }
    let listed = tokio::time::timeout(PATIENCE, core.call("machine.list", json!({}))).await;
    let machines = match listed {
        Ok(Ok(listed)) => listed["machines"].as_array().cloned().unwrap_or_default(),
        _ => {
            checks.push(check("machines", Status::Warn, "the core did not list its machines", Value::Null));
            return checks;
        }
    };
    let rows: Vec<(String, String)> = machines
        .iter()
        .map(|machine| {
            let text = |key: &str| machine[key].as_str().unwrap_or("").to_string();
            (text("state"), text("version"))
        })
        .collect();
    let (text, data, notes) = machines_said(&rows);
    let status = if notes.is_empty() { Status::Ok } else { Status::Warn };
    checks.push(check("machines", status, text, data).hint(notes.join("\n")));
    checks
}

/// The other machines of a core, each as its state and the version of its core. A machine's name is an ssh alias
/// or a host name, so the report has none: it counts the machines by state.
fn machines_said(machines: &[(String, String)]) -> (String, Value, Vec<String>) {
    let mut notes: Vec<String> = Vec::new();
    let mut rows = Vec::new();
    // In the order the states first come in, each with the versions seen in it.
    let mut states: Vec<(&str, usize, Vec<&str>)> = Vec::new();
    for (state, version) in machines {
        let read_only = match version.is_empty() {
            true => None,
            false => compat::read_only(&format!("herdr-core {version} on another machine"), version),
        };
        if let Some(note) = read_only.as_ref().filter(|note| !notes.contains(*note)) {
            notes.push(note.clone());
        }
        rows.push(json!({"state": state, "version": version, "read_only": read_only}));
        let state = if state.is_empty() { "unknown" } else { state.as_str() };
        let at = states.iter().position(|(known, ..)| *known == state).unwrap_or_else(|| {
            states.push((state, 0, Vec::new()));
            states.len() - 1
        });
        states[at].1 += 1;
        if !version.is_empty() && !states[at].2.contains(&version.as_str()) {
            states[at].2.push(version);
        }
    }
    let words: Vec<String> = states
        .iter()
        .map(|(state, count, versions)| match versions.is_empty() {
            true => format!("{count} {state}"),
            false => format!("{count} {state} ({})", versions.join(", ")),
        })
        .collect();
    let text = match machines.len() {
        0 => "this machine only".to_string(),
        1 => format!("1 other machine: {}", words.join(", ")),
        count => format!("{count} other machines: {}", words.join(", ")),
    };
    (text, json!({"count": machines.len(), "machines": rows}), notes)
}

fn terminal() -> Vec<Check> {
    let var = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    let set = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    let (term, program) = (var("TERM"), var("TERM_PROGRAM"));
    let size = crossterm::terminal::size().ok();
    let tty = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    let data = json!({
        "TERM": term, "TERM_PROGRAM": program, "TERM_PROGRAM_VERSION": var("TERM_PROGRAM_VERSION"),
        "COLORTERM": var("COLORTERM"), "NO_COLOR": set("NO_COLOR"), "columns": size.map(|s| s.0), "rows": size.map(|s| s.1),
        "is_terminal": tty, "tmux": set("TMUX"), "ssh": set("SSH_CONNECTION"),
    });
    let mut words = vec![format!("TERM={}", term.as_deref().unwrap_or("(not set)"))];
    words.push(format!("TERM_PROGRAM={}", program.as_deref().unwrap_or("(not set)")));
    if let Some(version) = var("TERM_PROGRAM_VERSION") {
        words.push(format!("version {version}"));
    }
    if let Some(colors) = var("COLORTERM") {
        words.push(format!("COLORTERM={colors}"));
    }
    if let Some((columns, rows)) = size {
        words.push(format!("{columns}x{rows}"));
    }
    words.extend(
        [("TMUX", "in tmux"), ("SSH_CONNECTION", "over ssh"), ("NO_COLOR", "NO_COLOR is set")]
            .iter()
            .filter(|(name, _)| set(name))
            .map(|(_, word)| word.to_string()),
    );
    let dumb = term.as_deref().is_none_or(|term| term == "dumb");
    let about = match dumb {
        true => check("terminal", Status::Warn, words.join(", "), data)
            .hint("TERM says this terminal cannot draw a full-screen program."),
        false => check("terminal", Status::Ok, words.join(", "), data),
    };
    // The question is put to the terminal itself, so it needs one to ask.
    // The answer is read from the terminal and the question is written to it: when the output goes to a file or
    // a pipe, the question would end up there, in front of the report.
    let kitty = match tty {
        true => Some(crossterm::terminal::supports_keyboard_enhancement().ok()),
        false => None,
    };
    let keyboard = match kitty.flatten() {
        None if kitty.is_some() => check(
            "keyboard",
            Status::Warn,
            "the terminal did not say whether it speaks the kitty keyboard protocol",
            json!({"kitty": null}),
        )
        .hint("Koalaty then takes it that it does not: input mode ends on ctrl+\\ instead of ctrl+;."),
        Some(true) => {
            check("keyboard", Status::Ok, "the terminal speaks the kitty keyboard protocol", json!({"kitty": true}))
        }
        Some(false) => check(
            "keyboard",
            Status::Warn,
            "the terminal does not speak the kitty keyboard protocol",
            json!({"kitty": false}),
        )
        .hint("ctrl+; and ctrl+' cannot arrive. Input mode ends on ctrl+\\ instead. In tmux, set `extended-keys on`."),
        None => check(
            "keyboard",
            Status::Info,
            "not asked: the output of doctor does not go to a terminal",
            json!({"kitty": null}),
        ),
    };
    vec![about, keyboard]
}

/// The colours and the glyphs koalaty draws with, given the config and whether `NO_COLOR` is set.
fn look(config: Option<&Config>, no_color: bool) -> Check {
    use crate::theme::{BUILT_IN, Theme};
    let configured = config.and_then(|config| config.theme.as_ref());
    let theme = Theme::choose(configured, no_color);
    let changed = !BUILT_IN.iter().any(|known| **known == theme);
    let icons = config.map_or(crate::icons::Set::Nerd, |config| config.icons);
    let why = match (configured.is_some(), no_color) {
        (true, true) => ", from [theme], which counts for more than NO_COLOR",
        (true, false) => ", from [theme]",
        (false, true) => ", as NO_COLOR is set",
        (false, false) => ", the default",
    };
    let named = format!("theme {}{}{why}", theme.name, if changed { " with changed colours" } else { "" });
    let colors: serde_json::Map<String, Value> = theme
        .colors()
        .into_iter()
        .map(|(key, color)| (key.to_string(), json!(crate::theme::color_name(color))))
        .collect();
    let data =
        json!({"theme": theme.name, "changed": changed, "no_color": no_color, "icons": icons.word(), "colors": colors});
    let hint = match icons {
        crate::icons::Set::Nerd => {
            "Boxes or question marks in the sidebar mean the font is no Nerd Font: set icons = \"unicode\" or \"ascii\" under [ui]."
        }
        _ => "",
    };
    check("look", Status::Info, format!("{named}. Icons: {}", icons.word()), data).hint(hint)
}

fn config_files(home: &Places) -> (Vec<Check>, Option<Config>) {
    let (config, keys) = (crate::config::path(), crate::config::keys_path());
    let named = |path: &Path| {
        format!("{}{}", tilde(path, home), if path.exists() { "" } else { " (not there: the defaults are used)" })
    };
    let data =
        |problems: &[String]| json!({"path": tilde(&config, home), "exists": config.exists(), "problems": problems});
    let keys_data =
        |problems: &[String]| json!({"path": tilde(&keys, home), "exists": keys.exists(), "problems": problems});
    match Config::load() {
        Err(error) => {
            let why = home.short(&format!("{error:#}"));
            let broken = check("config", Status::Fail, named(&config), data(std::slice::from_ref(&why)));
            (vec![broken.hint(format!("{why}. Koalaty does not start until the file is TOML again."))], None)
        }
        Ok((loaded, problems)) => {
            let of = |file: &Path| -> Vec<String> {
                let mine = problems.iter().filter(|problem| problem.file == file);
                mine.map(|p| if p.key.is_empty() { p.reason.clone() } else { format!("{}: {}", p.key, p.reason) })
                    .collect()
            };
            let one = |name: &'static str, path: &Path, found: Vec<String>, data: Value| match found.is_empty() {
                true => check(name, Status::Ok, named(path), data),
                false => check(name, Status::Warn, named(path), data)
                    .hint(found.iter().map(|problem| format!("not used: {problem}")).collect::<Vec<_>>().join("\n")),
            };
            let (in_config, in_keys) = (of(&config), of(&keys));
            (
                vec![
                    one("config", &config, in_config.clone(), data(&in_config)),
                    one("keys", &keys, in_keys.clone(), keys_data(&in_keys)),
                ],
                Some(loaded),
            )
        }
    }
}

fn log_file(home: &Places) -> Check {
    let path = log::path();
    // One line, whatever the level: it shows the file can be written, and when doctor ran.
    let sink = log::Sink { path: path.clone(), max: log::MAX_BYTES };
    let writable = sink.append(log::Level::Info, &format!("koalaty {} doctor ran", env!("CARGO_PKG_VERSION")));
    let bytes = std::fs::metadata(&path).map(|meta| meta.len()).ok();
    let data = json!({"path": tilde(&path, home), "level": log::level().word(), "bytes": bytes, "writable": writable});
    let text = format!("{}, level {}", tilde(&path, home), log::level().word());
    match writable {
        true => check("log", Status::Ok, text, data)
            .hint("--debug or KOALATY_LOG=debug logs everything. Add this file to a bug report."),
        false => check("log", Status::Warn, format!("{text}, cannot be written"), data)
            .hint("Without it a crash leaves nothing to read. Check the folder's owner, or set XDG_STATE_HOME."),
    }
}

/// How text gets out and images get in. `found` says whether a program is on the PATH.
fn clipboard(macos: bool, ssh: bool, found: &dyn Fn(&str) -> bool) -> Check {
    let wanted: &[&str] = if macos { &["pbcopy", "osascript", "sips"] } else { &["wl-paste", "xclip"] };
    let tools: Vec<&str> = wanted.iter().copied().filter(|tool| found(tool)).collect();
    let data = json!({"copy": "OSC 52", "tools": tools, "ssh": ssh, "images": !ssh && (if macos { found("osascript") } else { !tools.is_empty() })});
    let copy = "text is copied through the terminal (OSC 52)";
    if ssh {
        return check("clipboard", Status::Info, format!("{copy}. Over ssh an image cannot be pasted"), data);
    }
    match (macos, tools.is_empty()) {
        (true, _) if found("osascript") => {
            check("clipboard", Status::Ok, format!("{copy}. Found {}", tools.join(", ")), data)
        }
        (false, false) => check("clipboard", Status::Ok, format!("{copy}. Images are read with {}", tools[0]), data),
        (true, _) => check("clipboard", Status::Warn, format!("{copy}. osascript is missing"), data)
            .hint("Pasting an image into a pane on another machine needs it."),
        (false, true) => check("clipboard", Status::Info, format!("{copy}. No wl-paste or xclip"), data)
            .hint("Pasting an image into a pane on another machine needs wl-paste (Wayland) or xclip (X11)."),
    }
}

fn hooks_state(home: &Places) -> Check {
    let list = hooks::list(&hooks::Env::real());
    let rows = list["harnesses"].as_array().cloned().unwrap_or_default();
    let detected: Vec<&Value> = rows.iter().filter(|row| row["detected"] == true).collect();
    let words: Vec<String> = detected
        .iter()
        .map(|row| {
            let installed = row["installed"].as_str();
            let state = match (row["hook"] == true, installed) {
                (_, Some(word)) => format!("hook {word}"),
                (true, None) => "no hook".to_string(),
                (false, None) => "reports by itself".to_string(),
            };
            format!("{} ({state})", row["harness"].as_str().unwrap_or("?"))
        })
        .collect();
    let text = if words.is_empty() { "no coding agent found in PATH".to_string() } else { words.join(", ") };
    let mut data = list.clone();
    // The list names files under the home folder.
    let short = |value: &mut Value| {
        if let Some(text) = value.as_str() {
            *value = json!(tilde(Path::new(text), home));
        }
    };
    short(&mut data["script"]);
    for row in data["harnesses"].as_array_mut().into_iter().flatten() {
        row["files"].as_array_mut().into_iter().flatten().for_each(short);
    }
    check("hooks", Status::Info, text, data).hint("`koalaty hooks list` has the whole table.")
}

/// The plugins in the config folder and whether each was allowed.
fn plugins_state(home: &Places) -> Check {
    use crate::plugins::{self, Status as Trust, trust};
    let root = plugins::dir();
    let folder = tilde(&root, home);
    if !plugins::enabled() {
        return check(
            "plugins",
            Status::Info,
            "turned off with KOALATY_NO_PLUGINS",
            json!({"folder": folder, "enabled": false}),
        );
    }
    let answers = match trust::Trust::load(&trust::path()) {
        Ok(answers) => answers,
        Err(error) => {
            let why = home.short(&format!("{error:#}"));
            let data = json!({"folder": folder, "enabled": true, "error": why});
            return check("plugins", Status::Warn, "the file with the answers about plugins cannot be read", data)
                .hint(why);
        }
    };
    let found = plugins::discover(&root, &answers);
    let rows: Vec<Value> = found
        .iter()
        .map(|plugin| {
            let error = match &plugin.status {
                Trust::Broken(why) => Some(home.short(why)),
                _ => None,
            };
            let version = plugin.manifest.as_ref().map(|manifest| manifest.version.clone());
            json!({"name": plugin.name, "status": plugin.status.word(), "error": error, "version": version})
        })
        .collect();
    let words: Vec<String> = found.iter().map(|plugin| format!("{} ({})", plugin.name, plugin.status.word())).collect();
    let broken: Vec<String> =
        rows.iter().filter_map(|row| Some(format!("{}: {}", row["name"].as_str()?, row["error"].as_str()?))).collect();
    let text = if words.is_empty() { format!("none in {folder}") } else { words.join(", ") };
    let status = if broken.is_empty() { Status::Info } else { Status::Warn };
    check("plugins", status, text, json!({"folder": folder, "enabled": true, "plugins": rows})).hint(broken.join("\n"))
}

fn environment() -> Check {
    environment_of(&|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

/// Which variables that change where koalaty looks are set. Their values are names and paths someone chose, so
/// none is printed.
fn environment_of(set: &dyn Fn(&str) -> bool) -> Check {
    let names = [
        "HC_SESSION",
        "HC_SOCKET",
        "KOALATY_SPACE",
        "KOALATY_LOG",
        "KOALATY_NO_PLUGINS",
        "XDG_CONFIG_HOME",
        "XDG_STATE_HOME",
        "XDG_RUNTIME_DIR",
    ];
    let mut data = serde_json::Map::new();
    let mut words = Vec::new();
    for name in names {
        data.insert(name.to_string(), json!(set(name)));
        words.extend(set(name).then(|| format!("{name} is set")));
    }
    let text =
        if words.is_empty() { "nothing set that changes where koalaty looks".to_string() } else { words.join(", ") };
    check("environment", Status::Info, text, Value::Object(data))
}

/// Every check, in the order of the report.
pub async fn gather() -> Vec<Check> {
    let home = Places::of_env();
    let mut checks = vec![koalaty()];
    let (hc, hc_version) = hc(&home).await;
    checks.push(hc);
    checks.extend(core_checks(&home, hc_version.as_deref()).await);
    checks.extend(terminal());
    let (files, config) = config_files(&home);
    checks.extend(files);
    checks.push(look(config.as_ref(), crate::theme::no_color()));
    checks.push(log_file(&home));
    let folders = path_folders();
    let ssh = std::env::var_os("SSH_CONNECTION").is_some();
    checks.push(clipboard(cfg!(target_os = "macos"), ssh, &|tool| find_program(tool, &folders).is_some()));
    checks.push(hooks_state(&home));
    checks.push(plugins_state(&home));
    checks.push(environment());
    checks
}

/// The report as text: one line per check, with what to do about it under the line.
pub fn text(checks: &[Check]) -> String {
    let width = checks.iter().map(|check| check.name.len()).max().unwrap_or(0);
    let mut out = String::from("koalaty doctor\n\n");
    for check in checks {
        out.push_str(&format!("{:<4}  {:<width$}  {}\n", check.status.word(), check.name, check.text));
        for hint in check.hint.lines() {
            out.push_str(&format!("{:<4}  {:<width$}  {hint}\n", "", ""));
        }
    }
    let count = |status: Status| checks.iter().filter(|check| check.status == status).count();
    let (failed, warned) = (count(Status::Fail), count(Status::Warn));
    out.push('\n');
    out.push_str(&match (failed, warned) {
        (0, 0) => "Everything koalaty needs is there.\n".to_string(),
        (0, warned) => format!("Koalaty runs. {warned} to look at, marked warn.\n"),
        (failed, _) => format!("{failed} failed, marked fail: koalaty cannot run as it is.\n"),
    });
    out
}

/// The report as JSON: whether nothing failed, and every check with its fields.
pub fn report(checks: &[Check]) -> Value {
    let rows: Vec<Value> = checks
        .iter()
        .map(|check| {
            let hint = Some(&check.hint).filter(|hint| !hint.is_empty());
            json!({"name": check.name, "status": check.status.word(), "text": check.text, "hint": hint, "data": check.data})
        })
        .collect();
    json!({"ok": !checks.iter().any(|check| check.status == Status::Fail), "checks": rows})
}

/// `koalaty doctor`.
pub async fn run(args: Vec<String>) -> Result<()> {
    let mut json = !std::io::stdout().is_terminal();
    for arg in &args {
        match arg.as_str() {
            "--help" | "-h" => {
                crate::cli::print(&format!("{USAGE}\n"));
                return Ok(());
            }
            "--json" => json = true,
            other => bail!("unknown option {other}\n{USAGE}"),
        }
    }
    let checks = gather().await;
    match json {
        true => crate::cli::show(&report(&checks)),
        false => crate::cli::print(&text(&checks)),
    }
    if checks.iter().any(|check| check.status == Status::Fail) {
        std::process::exit(1);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_home_folder_is_written_as_a_tilde() {
        let home = &Places::new(Path::new("/home/someone"), &[], None);
        assert_eq!(
            tilde(Path::new("/home/someone/.config/koalaty/config.toml"), home),
            "~/.config/koalaty/config.toml"
        );
        assert_eq!(tilde(Path::new("/home/someone"), home), "~");
        assert_eq!(tilde(Path::new("/home/someone-else/x"), home), "/home/someone-else/x");
        assert_eq!(tilde(Path::new("/run/user/1000/x.sock"), home), "/run/user/1000/x.sock");
        // An error names its file in the middle of a sentence.
        assert_eq!(
            home.short("cannot read /home/someone/a: denied, nor /home/someone/b"),
            "cannot read ~/a: denied, nor ~/b"
        );
        for root in ["/", ""] {
            assert_eq!(tilde(Path::new("/etc/x"), &Places::new(Path::new(root), &[], None)), "/etc/x");
        }
    }

    #[test]
    fn folders_from_variables_and_the_session_are_not_written_out() {
        let named = [
            ("XDG_CONFIG_HOME", Some(PathBuf::from("/data/alice/conf"))),
            ("XDG_RUNTIME_DIR", Some(PathBuf::from("/run/user/1000"))),
            ("XDG_STATE_HOME", None),
            ("TMPDIR", Some(PathBuf::from("/"))),
        ];
        let places = Places::new(Path::new("/data/alice"), &named, Some("client-work".into()));
        // The longest folder wins: the config is under the home folder too.
        assert_eq!(
            tilde(Path::new("/data/alice/conf/koalaty/keys.toml"), &places),
            "$XDG_CONFIG_HOME/koalaty/keys.toml"
        );
        assert_eq!(tilde(Path::new("/data/alice/notes"), &places), "~/notes");
        assert_eq!(
            tilde(Path::new("/run/user/1000/herdr-core/client-work.sock"), &places),
            "$XDG_RUNTIME_DIR/herdr-core/$HC_SESSION.sock"
        );
        assert_eq!(
            places.short("no core at /run/user/1000/herdr-core/client-work.sock"),
            "no core at $XDG_RUNTIME_DIR/herdr-core/$HC_SESSION.sock"
        );
        assert_eq!(tilde(Path::new("/etc/x"), &places), "/etc/x");
    }

    #[test]
    fn machines_are_counted_and_never_named() {
        let machine = |state: &str, version: &str| (state.to_string(), version.to_string());
        assert_eq!(machines_said(&[]).0, "this machine only");
        assert_eq!(machines_said(&[machine("connected", "0.1.23")]).0, "1 other machine: 1 connected (0.1.23)");
        let (text, data, notes) =
            machines_said(&[machine("connected", "0.1.23"), machine("offline", ""), machine("connected", "0.1.23")]);
        assert_eq!(text, "3 other machines: 2 connected (0.1.23), 1 offline");
        assert_eq!(
            data,
            json!({"count": 3, "machines": [
                {"state": "connected", "version": "0.1.23", "read_only": null},
                {"state": "offline", "version": "", "read_only": null},
                {"state": "connected", "version": "0.1.23", "read_only": null},
            ]})
        );
        assert!(notes.is_empty());
    }

    #[test]
    fn the_environment_says_what_is_set_and_never_to_what() {
        let said = environment_of(&|name| ["HC_SESSION", "KOALATY_SPACE", "XDG_STATE_HOME"].contains(&name));
        assert_eq!(said.text, "HC_SESSION is set, KOALATY_SPACE is set, XDG_STATE_HOME is set");
        assert_eq!((said.data["HC_SESSION"].clone(), said.data["HC_SOCKET"].clone()), (json!(true), json!(false)));
        assert_eq!(environment_of(&|_| false).text, "nothing set that changes where koalaty looks");
    }

    #[test]
    fn a_program_is_found_in_the_first_folder_that_can_run_it() {
        use std::os::unix::fs::PermissionsExt;
        let folder = std::env::temp_dir().join(format!("koalaty-doctor-{}", std::process::id()));
        let (first, second) = (folder.join("a"), folder.join("b"));
        for (dir, mode) in [(&first, 0o644), (&second, 0o755)] {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join("tool"), "").unwrap();
            std::fs::set_permissions(dir.join("tool"), std::fs::Permissions::from_mode(mode)).unwrap();
        }
        // A file that cannot be run is passed over, as a shell does.
        assert_eq!(find_program("tool", &[first.clone(), second.clone()]), Some(second.join("tool")));
        assert_eq!(find_program("other", &[first, second]), None);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn the_clipboard_check_says_what_works_where() {
        let none = |_: &str| false;
        let all = |_: &str| true;
        assert_eq!(clipboard(false, false, &none).status, Status::Info);
        assert_eq!(
            clipboard(false, false, &|tool| tool == "xclip").text,
            "text is copied through the terminal (OSC 52). Images are read with xclip"
        );
        assert_eq!(
            (clipboard(true, false, &all).status, clipboard(true, false, &none).status),
            (Status::Ok, Status::Warn)
        );
        // Koalaty reached over ssh cannot see the person's clipboard, whatever is installed.
        let far = clipboard(false, true, &all);
        assert_eq!((far.status, far.data["images"].clone()), (Status::Info, json!(false)));
    }

    #[test]
    fn the_look_says_which_theme_is_drawn_and_why() {
        let plain = Config::parse("").unwrap();
        assert_eq!(look(Some(&plain), false).text, "theme catppuccin-mocha, the default. Icons: nerd");
        assert_eq!(look(Some(&plain), true).text, "theme none, as NO_COLOR is set. Icons: nerd");
        assert_eq!(look(None, false).text, "theme catppuccin-mocha, the default. Icons: nerd");
        let own = Config::parse("[theme]\nname = \"terminal\"\nred = 9\n[ui]\nicons = \"ascii\"").unwrap();
        let said = look(Some(&own), true);
        assert_eq!(
            said.text,
            "theme terminal with changed colours, from [theme], which counts for more than NO_COLOR. Icons: ascii"
        );
        assert_eq!(
            (said.data["colors"]["red"].clone(), said.data["colors"]["accent"].clone(), said.hint.as_str()),
            (json!("9"), json!("blue"), "")
        );
    }

    #[test]
    fn the_report_counts_what_failed_and_keeps_every_field() {
        let checks = vec![
            check("koalaty", Status::Ok, "0.1.0", json!({"version": "0.1.0"})),
            check("keyboard", Status::Warn, "no kitty keyboard protocol", Value::Null)
                .hint("Input mode ends on ctrl+\\."),
        ];
        let said = text(&checks);
        assert!(
            said.contains("ok    koalaty   0.1.0\n") && said.contains("warn  keyboard  no kitty keyboard protocol\n"),
            "{said}"
        );
        assert!(
            said.contains("                Input mode ends on ctrl+\\.\n")
                && said.ends_with("Koalaty runs. 1 to look at, marked warn.\n"),
            "{said}"
        );
        let value = report(&checks);
        assert_eq!(
            (value["ok"].clone(), value["checks"][0]["data"]["version"].clone(), value["checks"][0]["hint"].clone()),
            (json!(true), json!("0.1.0"), Value::Null)
        );
        let failed = vec![check("hc", Status::Fail, "not found in PATH", Value::Null)];
        assert_eq!(report(&failed)["ok"], json!(false));
        assert!(text(&failed).ends_with("1 failed, marked fail: koalaty cannot run as it is.\n"));
    }
}
