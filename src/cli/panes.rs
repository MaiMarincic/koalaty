//! Commands on what is open: say where things are, name them, split, close and pin.

use super::{describe, find, launch, load, name, parse, show, unreachable, writable};
use crate::app::{TermInfo, now_ms, urgency};
use crate::core::Core;
use crate::shared::{self, Document, PINNED_LABEL, SPACE_LABEL, TAB_LABEL, on};
use crate::state::{Direction, LOCAL, Node, Space, State, Tab, fresh_id, local};
use anyhow::{Result, anyhow, bail};
use serde_json::{Value, json};

/// The spaces and terminals as they are now.
struct Open {
    core: std::sync::Arc<Core>,
    state: State,
    unreadable: Vec<(String, String)>,
    /// The core's list, for what `name` reads.
    listed: Value,
    terms: Vec<TermInfo>,
}

/// A tab, and the pane in it that was meant. No pane when the tab itself was.
#[derive(Debug, PartialEq)]
struct Place<'a> {
    space: &'a Space,
    tab: &'a Tab,
    pane: Option<&'a str>,
}

/// The terminal this command runs in.
fn own() -> Option<String> {
    std::env::var("HC_TERMINAL_ID").ok().filter(|id| !id.is_empty())
}

async fn open() -> Result<Open> {
    let (core, _incoming) = Core::connect().await?;
    let (state, unreadable) = load(&core).await?;
    let listed = core.call("terminal.list", json!({})).await?["terminals"].clone();
    let terms = listed.as_array().into_iter().flatten().filter_map(TermInfo::from_record).collect();
    Ok(Open { core, state, unreadable, listed, terms })
}

/// Finds a tab by its id, or a pane by its id or by the address or name of its terminal.
fn locate<'a>(state: &'a State, terms: &[TermInfo], target: &str) -> Option<Place<'a>> {
    let mut tabs = state.spaces.iter().flat_map(|space| space.tabs.iter().map(move |tab| (space, tab)));
    if let Some((space, tab)) = tabs.clone().find(|(_, tab)| tab.id == target) {
        return Some(Place { space, tab, pane: None });
    }
    // An address wins over a name, as names are free text.
    let named = |term: &&TermInfo| match term.address.split_once('/') {
        Some((machine, _)) => target.strip_prefix(machine).and_then(|rest| rest.strip_prefix('/')) == Some(&term.name),
        None => term.name == target,
    };
    let address = match terms.iter().any(|term| term.address == target) {
        true => target,
        false => terms.iter().filter(|term| !term.name.is_empty()).find(named).map_or(target, |term| &term.address),
    };
    tabs.find_map(|(space, tab)| {
        let blocks = tab.layout.blocks().into_iter().filter(|block| block.is_pane());
        let found = blocks.into_iter().find(|block| block.id == target || block.terminal() == Some(address))?;
        Some(Place { space, tab, pane: Some(&found.id) })
    })
}

impl Open {
    /// The place `target` names, or the one this command runs in.
    fn place(&self, target: Option<&str>) -> Result<Place<'_>> {
        let own = own();
        let Some(word) = target.or(own.as_deref()) else { bail!("name a tab, a pane or a terminal: this is none") };
        locate(&self.state, &self.terms, word).ok_or_else(|| match (target, self.unreadable.first()) {
            (_, Some((_, why))) => anyhow!("{why}"),
            (Some(_), None) => anyhow!("no tab, pane or terminal {word} (see `koalaty tabs` and `koalaty agents`)"),
            (None, None) => anyhow!("this terminal is in no pane"),
        })
    }

    fn term(&self, address: &str) -> Option<&TermInfo> {
        self.terms.iter().find(|term| term.address == address)
    }

    fn pane_value(&self, block: &Node) -> Value {
        let address = block.terminal();
        let term = address.and_then(|address| self.term(address));
        let text = |text: &str| Some(text.to_string()).filter(|text| !text.is_empty());
        json!({
            "pane": block.id,
            "terminal": address,
            "terminal_name": term.and_then(|term| text(&term.name)),
            "program": term.and_then(|term| match term.status {
                Some(_) => Some(term.agent()),
                None => term.foreground.as_deref(),
            }),
            "title": term.and_then(|term| text(&term.title)),
            "status": term.and_then(TermInfo::shown),
            "folder": term.and_then(|term| term.running.clone().or_else(|| text(&term.cwd))),
            "here": address.is_some() && address == own().as_deref(),
        })
    }

    fn tab_value(&self, space: &Space, tab: &Tab) -> Value {
        let panes: Vec<Value> =
            tab.layout.blocks().into_iter().filter(|b| b.is_pane()).map(|b| self.pane_value(b)).collect();
        json!({
            "tab": tab.id,
            "name": tab.name,
            "space": space.id,
            "here": panes.iter().any(|pane| pane["here"] == true),
            "panes": panes,
        })
    }

    /// Prints a tab as it is after a change.
    async fn show_tab(self, tab: &str) -> Result<()> {
        let now = open().await?;
        let place = now.place(Some(tab))?;
        show(&now.tab_value(place.space, place.tab));
        Ok(())
    }
}

/// Words a command does not take are a mistake, not something to skip.
fn no_more(words: &[String], most: usize, command: &str) -> Result<()> {
    match words.len() > most {
        true => bail!("too many words (see `koalaty {command} --help`)"),
        false => Ok(()),
    }
}

/// Prints a machine's layout document as the core holds it, also one koalaty cannot read.
pub async fn layout(args: Vec<String>) -> Result<()> {
    let (flags, words) = parse(args, &["on"], false)?;
    no_more(&words, 0, "layout")?;
    let machine = flags.get("on").map_or(LOCAL, String::as_str);
    let (core, _incoming) = Core::connect().await?;
    if let Some(why) = unreachable(&core.call("machine.list", json!({})).await?, machine) {
        bail!("{why}");
    }
    let doc = core.call("doc.get", json!({"name": shared::DOC, "on": on(machine)})).await?;
    // Null is a document nobody wrote yet.
    show(&if doc["value"].is_null() { json!({"spaces": []}) } else { doc["value"].clone() });
    Ok(())
}

pub async fn here(args: Vec<String>) -> Result<()> {
    no_more(&args, 0, "here")?;
    let open = open().await?;
    let place = open.place(None)?;
    let mut out = describe(&open.core, place.space, &open.listed).await;
    // The layout knows better than the variable, which a terminal of the Herdr app does not have.
    out["here"] = json!(true);
    out["tab"] = json!(place.tab.id);
    out["tab_name"] = json!(place.tab.name);
    out["pane"] = json!(place.pane);
    let address = own().unwrap_or_default();
    out["terminal_name"] = json!(open.term(&address).map(|term| &term.name).filter(|name| !name.is_empty()));
    out["terminal"] = json!(address);
    show(&out);
    Ok(())
}

pub async fn tabs(args: Vec<String>) -> Result<()> {
    let (flags, words) = parse(args, &["space"], false)?;
    no_more(&words, 0, "tabs")?;
    let open = open().await?;
    let space = match flags.get("space") {
        Some(id) => find(&open.state, id, &open.unreadable)?,
        None => open.place(None)?.space,
    };
    show(&space.tabs.iter().map(|tab| open.tab_value(space, tab)).collect());
    Ok(())
}

pub async fn agents(args: Vec<String>) -> Result<()> {
    no_more(&args, 0, "agents")?;
    let open = open().await?;
    let mut agents: Vec<(&TermInfo, &'static str)> =
        open.terms.iter().filter_map(|term| Some((term, term.shown()?))).collect();
    // As the sidebar has them: by urgency, then the one that changed last.
    agents.sort_by_key(|(term, status)| std::cmp::Reverse((urgency(Some(status)), term.since_ms.unwrap_or(0))));
    let mut out = Vec::new();
    for (term, status) in agents {
        let Some(place) = locate(&open.state, &open.terms, &term.address) else { continue };
        out.push(json!({
            "agent": term.agent(),
            "status": status,
            "seconds": term.since_ms.map(|since| now_ms().saturating_sub(since) / 1000),
            "pinned": term.pinned(),
            "title": term.title,
            "terminal": term.address,
            "terminal_name": Some(&term.name).filter(|name| !name.is_empty()),
            "space": place.space.id,
            "space_name": name(&open.core, place.space, &open.listed).await,
            "tab": place.tab.id,
            "tab_name": place.tab.name,
            "pane": place.pane,
            "here": own().as_deref() == Some(term.address.as_str()),
        }));
    }
    show(&Value::Array(out));
    Ok(())
}

pub async fn rename(args: Vec<String>) -> Result<()> {
    let (flags, words) = parse(args, &["space", "tab"], false)?;
    let usage = "usage: koalaty rename space <name> [--space <id>], or koalaty rename tab <name> [--tab <target>]";
    let [kind, name] = words.as_slice() else { bail!("{usage}") };
    let name = name.trim();
    let open = open().await?;
    match (kind.as_str(), flags.get("space"), flags.get("tab")) {
        ("space", id, None) => {
            let space = match id {
                Some(id) => find(&open.state, id, &open.unreadable)?,
                None => open.place(None)?.space,
            };
            writable(&open.core, &space.machine, &open.unreadable).await?;
            let id = space.local_id();
            let written = crate::sync::write_spaces(&open.core, &space.machine, |existing| {
                let mut document = existing.clone();
                document.spaces.iter_mut().filter(|known| known.id == id).for_each(|known| known.name = name.into());
                document
            });
            if !written.await?.spaces.iter().any(|known| known.id == id) {
                bail!("the space closed meanwhile");
            }
            let now = Space { name: name.to_string(), ..space.clone() };
            let mut out = describe(&open.core, &now, &open.listed).await;
            out["here"] = json!(open.place(None).is_ok_and(|own| own.space.id == now.id));
            show(&out);
            Ok(())
        }
        ("tab", None, target) => {
            let place = open.place(target.map(String::as_str))?;
            let (machine, id) = (place.space.machine.as_str(), place.tab.id.clone());
            writable(&open.core, machine, &open.unreadable).await?;
            crate::sync::write_spaces(&open.core, machine, |existing| {
                let mut document = existing.clone();
                let tabs = document.spaces.iter_mut().flat_map(|space| &mut space.tabs);
                tabs.filter(|tab| tab.id == local(&id, machine)).for_each(|tab| tab.name = name.into());
                document
            })
            .await?;
            open.show_tab(&id).await
        }
        _ => bail!("{usage}"),
    }
}

/// The document with `pane` beside `target` in a tab. Unchanged when either is gone.
fn with_pane(existing: &Document, tab: &str, target: &str, side: Direction, pane: &Node, column: &str) -> Document {
    let mut document = existing.clone();
    let mut tabs = document.spaces.iter_mut().flat_map(|space| &mut space.tabs);
    if let Some(tab) = tabs.find(|known| known.id == tab) {
        tab.root.split(target, side, pane.clone(), column);
    }
    document
}

pub async fn split(args: Vec<String>) -> Result<()> {
    let split = args.iter().position(|arg| arg == "--").unwrap_or(args.len());
    let command = args.get(split + 1..).unwrap_or_default().to_vec();
    let (flags, words) = parse(args[..split].to_vec(), &["beside", "side", "name"], false)?;
    if !words.is_empty() {
        bail!("the command goes after `--` (see `koalaty split --help`)");
    }
    let side = match flags.get("side").map_or("right", String::as_str) {
        "right" => Direction::Right,
        "down" => Direction::Down,
        "left" => Direction::Left,
        "up" => Direction::Up,
        other => bail!("unknown side {other:?}. It is right, down, left or up"),
    };
    let open = open().await?;
    let place = open.place(flags.get("beside").map(String::as_str))?;
    // Beside a tab is beside its last pane.
    let panes = place.tab.layout.panes();
    let Some(target) = place.pane.or(panes.last().copied()) else { bail!("the tab has no pane") };
    let machine = place.space.machine.as_str();
    writable(&open.core, machine, &open.unreadable).await?;
    // Beside something in the caller's own space, it starts where the caller is.
    let inside = machine == LOCAL && open.place(None).is_ok_and(|own| own.space.id == place.space.id);
    let folder = std::env::current_dir().ok().filter(|_| inside).map(|dir| dir.to_string_lossy().into_owned());
    let (_, address) = launch(&open.core, place.space, folder, &command, flags.get("name")).await?;
    let pane = Node::block(&fresh_id("p"), local(&address, machine));
    let (tab, target, column) = (local(&place.tab.id, machine), local(target, machine), fresh_id("s"));
    let written = crate::sync::write_spaces(&open.core, machine, |existing| {
        with_pane(existing, tab, target, side, &pane, &column)
    })
    .await;
    let failed = match written {
        Ok(document) if document.placed().iter().any(|(shown, ..)| *shown == local(&address, machine)) => None,
        Ok(_) => Some(anyhow!("the pane closed meanwhile")),
        Err(error) => Some(error),
    };
    if let Some(error) = failed {
        // Nothing shows the terminal: it ends.
        let _ = open.core.call("terminal.kill", json!({"terminal": address})).await;
        return Err(error);
    }
    let labels = json!({SPACE_LABEL: place.space.local_id(), TAB_LABEL: tab});
    open.core.call("terminal.label", json!({"terminal": address, "labels": labels})).await?;
    let id = place.tab.id.clone();
    open.show_tab(&id).await
}

/// The document without these panes. A tab without a pane goes, and so does a space without a tab.
fn without(existing: &Document, tab: &str, panes: &[&str]) -> Document {
    let mut document = existing.clone();
    for space in &mut document.spaces {
        let Some(at) = space.tabs.iter().position(|known| known.id == tab) else { continue };
        for pane in panes {
            space.tabs[at].root.remove(pane);
        }
        if !space.tabs[at].root.blocks().iter().any(|block| block.is_pane()) {
            space.tabs.remove(at);
        }
    }
    let had = |id: &str| existing.spaces.iter().any(|space| space.id == id && !space.tabs.is_empty());
    document.spaces.retain(|space| !space.tabs.is_empty() || !had(&space.id));
    document
}

pub async fn close(args: Vec<String>) -> Result<()> {
    let (_, words) = parse(args, &[], false)?;
    // What to close is always named: this command ends programs.
    let [target] = words.as_slice() else { bail!("usage: koalaty close <target>") };
    let open = open().await?;
    let place = open.place(Some(target))?;
    let machine = place.space.machine.as_str();
    writable(&open.core, machine, &open.unreadable).await?;
    let blocks = place.tab.layout.blocks().into_iter().filter(|block| block.is_pane());
    let blocks: Vec<&Node> = blocks.filter(|block| place.pane.is_none_or(|pane| pane == block.id)).collect();
    let terminals: Vec<&str> = blocks.iter().filter_map(|block| block.terminal()).collect();
    if own().is_some_and(|own| terminals.contains(&own.as_str())) {
        bail!("this command runs in there");
    }
    for address in terminals.iter().filter(|address| open.term(address).is_some()) {
        open.core.call("terminal.kill", json!({"terminal": address})).await?;
    }
    let (tab, panes) =
        (local(&place.tab.id, machine), blocks.iter().map(|b| local(&b.id, machine)).collect::<Vec<_>>());
    crate::sync::write_spaces(&open.core, machine, |existing| without(existing, tab, &panes)).await?;
    show(&json!({
        "space": place.space.id,
        "tab": place.tab.id,
        "panes": blocks.iter().map(|block| &block.id).collect::<Vec<_>>(),
        "ended": terminals,
    }));
    Ok(())
}

pub async fn pin(args: Vec<String>, pinned: bool) -> Result<()> {
    let (_, words) = parse(args, &[], false)?;
    no_more(&words, 1, "pin")?;
    let open = open().await?;
    let place = open.place(words.first().map(String::as_str))?;
    let Some(pane) = place.pane else { bail!("a pin is on one agent: name its pane or terminal, not a tab") };
    let Some(address) = open.state.address_of(pane) else { bail!("the pane has no terminal") };
    let labels = json!({PINNED_LABEL: if pinned { "1" } else { "" }});
    open.core.call("terminal.label", json!({"terminal": address, "labels": labels})).await?;
    show(&json!({"terminal": address, "pinned": pinned}));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document() -> Document {
        let block = |id: &str, terminal: &str| json!({"id": id, "type": "block", "content": {"terminal": terminal}});
        Document::read(&json!({"theme": "x", "spaces": [
            {"id": "s1", "name": "one", "folder": "/w", "tabs": [
                {"id": "a", "name": "", "root": {"id": "a", "type": "row", "children": [block("p1", "t1"), block("p2", "t2")]}},
                {"id": "b", "name": "", "root": {"id": "b", "type": "row", "children": [block("p3", "t3")]}}]},
            {"id": "s2", "name": "", "folder": "/v", "tabs": [
                {"id": "c", "name": "", "root": {"id": "c", "type": "row", "children": [block("p4", "t4")]}}]}]}))
        .unwrap()
    }

    #[test]
    fn a_target_is_a_tab_a_pane_or_a_terminal() {
        let mut state = State::default();
        document().apply(&mut state, "box");
        let record = json!({"address": "box/t2", "name": "review", "state": "live"});
        let terms = vec![TermInfo::from_record(&record).unwrap()];
        let at = |target: &str| {
            locate(&state, &terms, target).map(|place| (place.tab.id.clone(), place.pane.map(String::from)))
        };
        let second = Some(("box/a".to_string(), Some("box/p2".to_string())));
        assert_eq!(at("box/a"), Some(("box/a".to_string(), None)));
        assert_eq!((at("box/p2"), at("box/t2"), at("box/review")), (second.clone(), second.clone(), second));
        // A name on another machine needs the machine, as it does for `hc`.
        assert_eq!((at("review"), at("t2"), at("box/none")), (None, None, None));
    }

    #[test]
    fn closing_takes_the_empty_tab_and_the_empty_space_along() {
        let was = document();
        let tabs = |doc: &Document| {
            doc.spaces
                .iter()
                .map(|s| (s.id.clone(), s.tabs.iter().map(|t| t.id.clone()).collect()))
                .collect::<Vec<(_, Vec<_>)>>()
        };
        let one = without(&was, "a", &["p1"]);
        assert_eq!((tabs(&one), one.placed().len()), (tabs(&was), 3));
        assert_eq!(tabs(&without(&was, "a", &["p1", "p2"]))[0], ("s1".into(), vec!["b".into()]));
        let last = without(&was, "c", &["p4"]);
        assert_eq!((last.spaces.len(), &last.rest), (1, &was.rest));
        // Tried again after a conflict, or gone already: nothing changes.
        assert_eq!(without(&last, "c", &["p4"]), last);
    }

    #[test]
    fn a_split_goes_beside_its_pane_or_changes_nothing() {
        let was = document();
        let pane = Node::block("new", "t9");
        let side = with_pane(&was, "a", "p1", Direction::Right, &pane, "col");
        assert_eq!(side.spaces[0].tabs[0].root.panes(), ["p1", "new", "p2"]);
        let below = with_pane(&was, "a", "p2", Direction::Down, &pane, "col");
        assert_eq!(below.spaces[0].tabs[0].root.children[1].id, "col");
        assert_eq!(with_pane(&was, "a", "gone", Direction::Right, &pane, "col"), was);
        assert_eq!(with_pane(&was, "gone", "p1", Direction::Right, &pane, "col"), was);
    }
}
