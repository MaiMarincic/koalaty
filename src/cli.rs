//! Commands for coding agents and scripts: list the spaces, open a space, a tab or a worktree.
//! They write the machine's layout document themselves, so a running koalaty
//! and the Herdr app show the result at once, and no koalaty has to run.

use crate::core::Core;
use crate::shared::{self, Document, SEEN_LABEL, SPACE_LABEL, SharedSpace, SharedTab, TAB_LABEL, on};
use crate::state::{Axis, LOCAL, Node, Space, State, fresh_id, local};
use crate::store::{self, Private};
use anyhow::{Result, anyhow, bail};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

mod panes;
pub use panes::{agents, close, here as whereabouts, layout, pin, rename, split, tabs};

/// Splits `--flag value` pairs from the other words. With `command`, the
/// first other word starts a command line and nothing after it is a flag.
fn parse(args: Vec<String>, known: &[&str], command: bool) -> Result<(HashMap<String, String>, Vec<String>)> {
    let (mut flags, mut words) = (HashMap::new(), Vec::new());
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == "--" {
            words.extend(args);
            break;
        }
        match arg.strip_prefix("--") {
            Some(name) => {
                if !known.contains(&name) {
                    bail!("unknown option --{name}");
                }
                let value = args.next().ok_or_else(|| anyhow!("--{name} needs a value"))?;
                flags.insert(name.to_string(), value);
            }
            None => {
                words.push(arg);
                if command {
                    words.extend(args);
                    break;
                }
            }
        }
    }
    Ok((flags, words))
}

/// The spaces as they are now: koalaty's own document, then
/// the layout document of every machine that answers. A machine that does
/// not keeps the spaces it had when koalaty last read it. Also says, by
/// machine, why a document could not be read.
async fn load(core: &Core) -> Result<(State, Vec<(String, String)>)> {
    let doc = core.call("doc.get", json!({"name": store::DOC})).await?;
    if crate::migrate::needed(&doc["value"]) {
        bail!("the saved state is from an older koalaty. Start koalaty once to convert it");
    }
    let private: Private = match &doc["value"] {
        Value::Null => Private::default(),
        value => serde_json::from_value(value.clone())?,
    };
    let mut state = private.restore();
    let listed = core.call("machine.list", json!({})).await.unwrap_or_default();
    let connected = listed["machines"].as_array().into_iter().flatten().filter(|m| m["state"] == "connected");
    let mut unreadable = Vec::new();
    let mut machines = vec![LOCAL.to_string()];
    machines.extend(connected.filter_map(|m| m["name"].as_str()).map(String::from));
    for machine in machines {
        let read = core.call("doc.get", json!({"name": shared::DOC, "on": on(&machine)})).await;
        match read {
            Ok(doc) => match Document::parse(&doc["value"]) {
                Ok(document) => {
                    document.apply(&mut state, &machine);
                }
                Err(why) => unreadable.push((machine.clone(), crate::sync::unreadable(&machine, &why))),
            },
            Err(e) if machine == LOCAL => return Err(e),
            Err(_) => {}
        }
    }
    private.arrange(&mut state);
    Ok((state, unreadable))
}

/// The space a command names. When it is not listed and a document could
/// not be read, that is the reason: the space may be in it.
fn find<'a>(state: &'a State, id: &str, unreadable: &[(String, String)]) -> Result<&'a Space> {
    match (state.space(id), unreadable.first()) {
        (Some(space), _) => Ok(space),
        (None, Some((_, why))) => bail!("{why}"),
        (None, None) => bail!("no space {id} (see `koalaty spaces`)"),
    }
}

/// Fails before anything is started when a machine's layout cannot be written.
async fn writable(core: &Core, machine: &str, unreadable: &[(String, String)]) -> Result<()> {
    if let Some((_, why)) = unreadable.iter().find(|(known, _)| known == machine) {
        bail!("{why}");
    }
    if let Some(why) = crate::sync::read_only(core, machine).await {
        bail!("{why}");
    }
    Ok(())
}

fn here() -> Option<String> {
    std::env::var("KOALATY_SPACE").ok().filter(|id| !id.is_empty())
}

/// A space's name as koalaty and the Herdr app show it, from where its first terminal is.
async fn name(core: &Core, space: &Space, terminals: &Value) -> String {
    let home = std::env::home_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let first = space.terminals().first().map(|(_, address)| address.to_string());
    let record = first
        .and_then(|address| terminals.as_array()?.iter().find(|t| t["address"].as_str() == Some(address.as_str())));
    let text = |value: &Value| value.as_str().filter(|s| !s.is_empty()).map(String::from);
    let at = crate::info::Whereabouts {
        machine: space.machine.clone(),
        running: record.and_then(|r| text(&r["foreground"]["cwd"])),
        pid: record.and_then(|r| r["pid"].as_u64()),
        started: record.and_then(|r| text(&r["cwd"])).unwrap_or_else(|| space.path.clone()),
        home: home.clone(),
    };
    let top = if space.name.is_empty() {
        crate::info::top(core, &at).await.ok().map(|(folder, checkout)| checkout.map_or(folder, |c| c.top))
    } else {
        None
    };
    crate::info::space_name(&space.name, top.as_deref(), &space.path, &home)
}

async fn describe(core: &Core, space: &Space, terminals: &Value) -> Value {
    json!({
        "space": space.id,
        "name": name(core, space, terminals).await,
        "machine": Some(&space.machine).filter(|m| *m != LOCAL),
        "path": space.path,
        "tabs": space.tabs.len(),
        "here": here().as_deref() == Some(space.id.as_str()),
    })
}

/// What `koalaty <command> --help` says, for the commands that have no help of their own.
pub fn usage(command: &str) -> Option<&'static str> {
    Some(match command {
        "spaces" => {
            "Usage: koalaty spaces

Lists every space as JSON: its id, name, machine, folder and number of tabs,
and whether it is the one this command runs in. In a pane on another machine
it lists that machine's spaces."
        }
        "space" => {
            "Usage: koalaty space [<folder>] [--on <machine>] [--name <name>] [-- command...]

Opens a new space in a folder, whose first tab runs the command, or a shell,
and prints it as JSON. --on names another machine, one that `hc machine ls`
lists as connected. A folder there is read from the home folder of that
machine. Without a folder the space is in the home folder. Every call opens
one more space, also when the folder has one: see koalaty spaces."
        }
        "tab" => {
            "Usage: koalaty tab [--space <id>] [--name <name>] [command...]

Starts the command, or a shell, as a background tab of a space, and prints
the tab and its terminal as JSON. Without --space it is the space of the
pane the command runs in (KOALATY_SPACE)."
        }
        "worktree" => {
            "Usage: koalaty worktree <branch> [--base <ref>] [--space <id>] [--name <name>] [-- command...]

Makes a git worktree of the repository a space is in, under
~/.herdr/worktrees/<repository>/<branch>, and opens a space in it whose
first tab runs the command, or a shell. Prints the space as JSON. A branch
that exists is checked out, a new one starts from --base, else from where
the space is. A branch that is checked out already gives the space of that
checkout."
        }
        "layout" => {
            "Usage: koalaty layout [--on <machine>]

Prints the core document herdr-app of this machine, or of another one, as it
is: every space with its tabs and splits. Koalaty and the Herdr app share it.
Ids and terminals in it are that machine's own, without its name."
        }
        "here" => {
            "Usage: koalaty here

Prints the space, tab and pane this command runs in, as JSON."
        }
        "tabs" => {
            "Usage: koalaty tabs [--space <id>]

Lists the tabs of a space and the panes in them as JSON: the ids, the
terminal, what runs in it, its status and its folder. Without --space it is
the space of the pane the command runs in."
        }
        "agents" => {
            "Usage: koalaty agents

Lists every agent in a pane as JSON, on every machine, the most urgent first:
blocked, done, working, idle. done means nobody has looked at it yet."
        }
        "rename" => {
            "Usage: koalaty rename space <name> [--space <id>]
       koalaty rename tab <name> [--tab <target>]

Names a space or a tab, by default the ones the command runs in. An empty
name takes the name away. A target is the id of a tab or a pane, or a
terminal's address or name. The terminal keeps its own name."
        }
        "split" => {
            "Usage: koalaty split [--beside <target>] [--side right|down|left|up] [--name <name>] [-- command...]

Starts the command, or a shell, in a new pane beside another one, by default
to the right of the pane the command runs in. A target is the id of a pane,
or a terminal's address or name."
        }
        "close" => {
            "Usage: koalaty close <target>

Ends the terminal of a pane and closes the pane. With the id of a tab it ends
and closes every pane of the tab. A target is the id of a tab or a pane, or a
terminal's address or name. It does not close what it runs in."
        }
        "pin" | "unpin" => {
            "Usage: koalaty pin [<target>]
       koalaty unpin [<target>]

Pins an agent to the top of the agent lists, or takes the pin away. A target
is the id of a pane, or a terminal's address or name. Without one it is the
terminal the command runs in."
        }
        "plugins" => {
            "Usage: koalaty plugins
       koalaty plugins check <folder> [--run]
       koalaty plugins allow <name>

Plugins are folders in ~/.config/koalaty/plugins. Without a word, lists them
as JSON with what each adds and whether it is allowed. check reads one
folder and says what is wrong with it, and with --run also starts its
program and greets it. allow loads a plugin as it is now, without the
dialog."
        }
        _ => return None,
    })
}

/// Prints a value as indented JSON, as every command for scripts does.
pub fn show(value: &Value) {
    print(&format!("{}\n", serde_json::to_string_pretty(value).unwrap_or_default()));
}

/// Writes what a command has to say to standard output. A reader that left, as `head` does after its lines, ends
/// the command quietly: `println!` would panic there, and the panic would be reported as a crash.
pub fn print(text: &str) {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    if let Err(error) = out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        let gone = error.kind() == std::io::ErrorKind::BrokenPipe;
        std::process::exit(if gone { 0 } else { 1 });
    }
}

/// A new tab with one pane in a machine's document. A space that is not in it yet is added with the tab.
fn with_tab(existing: &Document, space: &SharedSpace, tab: &SharedTab) -> Document {
    let mut document = existing.clone();
    match document.spaces.iter_mut().find(|known| known.id == space.id) {
        Some(known) if known.tabs.iter().any(|t| t.id == tab.id) => {}
        Some(known) => known.tabs.push(tab.clone()),
        None => document.spaces.push(SharedSpace { tabs: vec![tab.clone()], ..space.clone() }),
    }
    document
}

/// Starts the command, or a shell, in `folder`, else the space's folder. Nothing shows the terminal yet.
/// Returns its record and its address.
async fn launch(
    core: &Core,
    space: &Space,
    folder: Option<String>,
    command: &[String],
    name: Option<&String>,
) -> Result<(Value, String)> {
    let machine = space.machine.as_str();
    // One word with spaces is a shell line, as it is for `hc run`.
    let line = command.first().filter(|word| command.len() == 1 && word.contains(char::is_whitespace));
    let mut params = json!({
        "argv": if line.is_some() { &[] } else { command },
        "line": line,
        "name": name,
        "keep": command.is_empty(),
    });
    params["cwd"] = json!(folder.or(Some(space.path.clone())).filter(|p| !p.is_empty()));
    params["on"] = json!(on(machine));
    params["labels"] = json!({SEEN_LABEL: "0"});
    params["env"] = json!({"KOALATY_SPACE": space.local_id()});
    params["no_parent"] = json!(true);
    let record = core.call("terminal.run", params).await?;
    let Some(address) = record["address"].as_str().map(String::from) else {
        bail!("the core started a terminal without an address")
    };
    Ok((record, address))
}

/// Starts the command, or a shell, and writes its tab, at the end of
/// the space, into the machine's layout document. Then the terminal gets
/// the labels of its space and tab. Returns the terminal's record.
async fn start_tab(
    core: &Core,
    space: &Space,
    folder: Option<String>,
    command: &[String],
    name: Option<&String>,
) -> Result<Value> {
    let machine = space.machine.as_str();
    let (record, address) = launch(core, space, folder, command, name).await?;
    let address = address.as_str();
    let (tab, pane) = (fresh_id("tb"), fresh_id("p"));
    let root = Node::container(&tab, Axis::Row, vec![Node::block(&pane, local(address, machine))]);
    let tab = SharedTab { id: tab, name: name.cloned().unwrap_or_default(), root, rest: Map::new() };
    let entry = SharedSpace::of(space);
    if let Err(e) = crate::sync::write_spaces(core, machine, |existing| with_tab(existing, &entry, &tab)).await {
        // Nothing shows the terminal: it ends.
        let _ = core.call("terminal.kill", json!({"terminal": address})).await;
        return Err(e);
    }
    let labels = json!({SPACE_LABEL: entry.id, TAB_LABEL: tab.id});
    core.call("terminal.label", json!({"terminal": address, "labels": labels})).await?;
    Ok(record)
}

pub async fn spaces() -> Result<()> {
    let (core, _incoming) = Core::connect().await?;
    let (state, unreadable) = load(&core).await?;
    for (_, why) in &unreadable {
        eprintln!("koalaty: {why}");
    }
    let terminals = core.call("terminal.list", json!({})).await.map(|r| r["terminals"].clone()).unwrap_or_default();
    let mut out = Vec::new();
    for space in &state.spaces {
        out.push(describe(&core, space, &terminals).await);
    }
    show(&Value::Array(out));
    Ok(())
}

/// Prints the folder in `$1`, or the home folder, as a whole path. It fails when there is no such folder.
const FOLDER: &str = r#"d=${1:-$HOME}; case $d in "~"|"~/"*) d=$HOME${d#"~"};; esac; cd -- "$d" && pwd"#;

/// Why no space can be opened on `machine`, from what the core lists.
fn unreachable(listed: &Value, machine: &str) -> Option<String> {
    if machine == LOCAL {
        return None;
    }
    let found = listed["machines"].as_array().into_iter().flatten().find(|known| known["name"] == machine);
    match found.map(|known| known["state"].as_str().unwrap_or("not connected")) {
        Some("connected") => None,
        Some(state) => Some(format!("{machine} is {state} (see `hc machine ls`)")),
        None => Some(format!("no machine {machine} (see `hc machine ls`)")),
    }
}

/// Opens a new space in a folder of this machine or another one. The first tab runs the command, or a shell.
pub async fn space(args: Vec<String>) -> Result<()> {
    // The folder is the one word before `--`. What follows is the command.
    let split = args.iter().position(|arg| arg == "--").unwrap_or(args.len());
    let command = args.get(split + 1..).unwrap_or_default().to_vec();
    let (flags, words) = parse(args[..split].to_vec(), &["on", "name"], false)?;
    if words.len() > 1 {
        bail!("usage: koalaty space [<folder>] [--on <machine>] [--name <name>] [-- command...]");
    }
    let machine = flags.get("on").map_or(LOCAL, String::as_str);
    let (core, _incoming) = Core::connect().await?;
    if let Some(why) = unreachable(&core.call("machine.list", json!({})).await?, machine) {
        bail!("{why}");
    }
    let (_, unreadable) = load(&core).await?;
    writable(&core, machine, &unreadable).await?;
    // A folder on this machine is read from where the caller is, as every command does.
    let here = std::env::current_dir().ok().filter(|_| machine == LOCAL).map(|dir| dir.to_string_lossy().into_owned());
    let folder = words.first().map_or("", String::as_str);
    let found = crate::ops::exec(&core, machine, here.as_deref(), &["sh", "-c", FOLDER, "sh", folder], 20).await?;
    let path = found.stdout.trim_end_matches('\n').to_string();
    if found.code != 0 || path.is_empty() {
        bail!("no folder {folder:?} on {}", crate::ops::machine_label(machine));
    }
    let id = crate::state::qualify(&fresh_id("sp"), machine);
    let fresh = Space { id: id.clone(), machine: machine.to_string(), path, ..Space::default() };
    let record = start_tab(&core, &fresh, None, &command, flags.get("name")).await?;
    let listed = load(&core).await?.0;
    let terminals = core.call("terminal.list", json!({})).await.map(|r| r["terminals"].clone()).unwrap_or_default();
    let mut out = describe(&core, listed.space(&id).unwrap_or(&fresh), &terminals).await;
    out["terminal"] = record["address"].clone();
    out["terminal_name"] = record["name"].clone();
    show(&out);
    Ok(())
}

/// Starts a program, or a shell, as a background tab of a space.
pub async fn tab(args: Vec<String>) -> Result<()> {
    let (flags, command) = parse(args, &["space", "name"], true)?;
    let (core, _incoming) = Core::connect().await?;
    let (state, unreadable) = load(&core).await?;
    let Some(id) = flags.get("space").cloned().or_else(here) else {
        bail!("name the space with --space: this pane is in none")
    };
    let space = find(&state, &id, &unreadable)?;
    writable(&core, &space.machine, &unreadable).await?;
    // From a pane of that space, the tab starts in the folder the caller is in.
    let inside = here().as_deref() == Some(space.local_id()) && space.machine == LOCAL;
    let folder = std::env::current_dir().ok().filter(|_| inside).map(|dir| dir.to_string_lossy().into_owned());
    let record = start_tab(&core, space, folder, &command, flags.get("name")).await?;
    let listed = load(&core).await?.0;
    let terminals = core.call("terminal.list", json!({})).await.map(|r| r["terminals"].clone()).unwrap_or_default();
    let mut out = describe(&core, listed.space(&id).unwrap_or(space), &terminals).await;
    out["terminal"] = record["address"].clone();
    out["terminal_name"] = record["name"].clone();
    show(&out);
    Ok(())
}

/// Makes a git worktree of the repository a space is in and opens a space
/// in it, the way the `a w` key does. The first tab runs the command, or a shell.
pub async fn worktree(args: Vec<String>) -> Result<()> {
    let usage = "usage: koalaty worktree <branch> [--base <ref>] [--space <id>] [--name <name>] [-- command...]";
    let (flags, mut words) = parse(args, &["base", "space", "name"], false)?;
    if words.is_empty() {
        bail!("{usage}");
    }
    let (branch, command) = (words.remove(0), words);
    let (config, _) = crate::config::Config::load()?;
    let (core, _incoming) = Core::connect().await?;
    let (state, unreadable) = load(&core).await?;
    let Some(id) = flags.get("space").cloned().or_else(here) else {
        bail!("name the space with --space: this pane is in none")
    };
    let source = find(&state, &id, &unreadable)?;
    writable(&core, &source.machine, &unreadable).await?;
    // From a pane of that space, the repository is the one the caller is in.
    let inside = here().as_deref() == Some(source.local_id()) && source.machine == LOCAL;
    let folder = std::env::current_dir()
        .ok()
        .filter(|_| inside)
        .map_or_else(|| source.path.clone(), |dir| dir.to_string_lossy().into_owned());
    let base = flags.get("base").map_or("", String::as_str);
    let made = crate::ops::add_worktree(
        &core,
        &source.machine,
        &folder,
        &branch,
        base,
        &config.worktrees,
        &config.worktree_copy,
    )
    .await?;
    if made.envrc_held {
        eprintln!("koalaty: {}. Read it, then run `direnv allow` in {}", crate::ops::ENVRC_HELD, made.path);
    }
    let open = state.spaces.iter().find(|s| s.machine == source.machine && s.path.trim_end_matches('/') == made.path);
    let fresh = Space {
        id: crate::state::qualify(&fresh_id("sp"), &source.machine),
        machine: source.machine.clone(),
        path: made.path.clone(),
        command: source.command.clone(),
        nvim: source.nvim,
        ..Space::default()
    };
    let space = open.unwrap_or(&fresh);
    let mut started = None;
    // A space that is open already gets a tab only for a command.
    if open.is_none() || !command.is_empty() {
        started = Some(start_tab(&core, space, None, &command, flags.get("name")).await?);
    }
    let listed = load(&core).await?.0;
    let terminals = core.call("terminal.list", json!({})).await.map(|r| r["terminals"].clone()).unwrap_or_default();
    let mut out = describe(&core, listed.space(&space.id).unwrap_or(space), &terminals).await;
    out["branch"] = json!(made.branch);
    out["created"] = json!(made.created);
    out["copied"] = json!(made.copied);
    if let Some(record) = started {
        out["terminal"] = record["address"].clone();
        out["terminal_name"] = record["name"].clone();
    }
    show(&out);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split(' ').map(String::from).collect()
    }

    #[test]
    fn flags_end_where_a_tab_command_starts() {
        let (flags, command) = parse(words("--name review claude --model opus"), &["name"], true).unwrap();
        assert_eq!((flags["name"].as_str(), command), ("review", words("claude --model opus")));
        let (flags, rest) = parse(words("feat/x --base main"), &["base"], false).unwrap();
        assert_eq!((flags["base"].as_str(), rest), ("main", words("feat/x")));
        assert!(parse(words("--nope 1"), &["base"], false).is_err());
    }

    #[test]
    fn a_space_opens_only_on_a_connected_machine() {
        let listed = json!({"machines": [{"name": "box", "state": "connected"}, {"name": "far", "state": "offline"}]});
        assert_eq!((unreachable(&listed, LOCAL), unreachable(&listed, "box")), (None, None));
        assert_eq!(unreachable(&listed, "far").unwrap(), "far is offline (see `hc machine ls`)");
        assert_eq!(unreachable(&listed, "nope").unwrap(), "no machine nope (see `hc machine ls`)");
    }

    #[test]
    fn the_folder_of_a_space_is_a_whole_path_from_where_the_command_runs() {
        let at = |folder: &str| {
            let out = std::process::Command::new("sh")
                .args(["-c", FOLDER, "sh", folder])
                .env("HOME", "/usr")
                .current_dir("/")
                .output()
                .unwrap();
            (out.status.success(), String::from_utf8_lossy(&out.stdout).trim().to_string())
        };
        for (typed, path) in [("", "/usr"), ("~", "/usr"), ("~/bin", "/usr/bin"), ("usr", "/usr"), ("/usr/", "/usr")] {
            assert_eq!(at(typed), (true, path.to_string()), "{typed}");
        }
        assert!(!at("no such folder").0);
    }

    #[test]
    fn a_tab_goes_to_the_end_of_its_space_and_brings_a_missing_space_along() {
        let space = Space { id: "box/sp1".into(), machine: "box".into(), path: "/w".into(), ..Space::default() };
        let entry = SharedSpace::of(&space);
        let tab = |id: &str| SharedTab {
            id: id.into(),
            name: String::new(),
            root: Node::container(id, Axis::Row, vec![Node::block(&format!("p-{id}"), "t1")]),
            rest: Map::new(),
        };
        let once = with_tab(&Document::default(), &entry, &tab("a"));
        assert_eq!(once.value()["spaces"][0].get("koalaty"), None);
        assert_eq!((once.spaces[0].id.as_str(), once.spaces[0].tabs.len()), ("sp1", 1));
        let twice = with_tab(&once, &entry, &tab("b"));
        assert_eq!(twice.spaces[0].tabs.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        // A write that is tried again after a conflict adds nothing twice.
        assert_eq!(with_tab(&twice, &entry, &tab("b")), twice);
    }
}
