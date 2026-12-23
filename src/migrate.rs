//! Converts the state of a koalaty that kept spaces, tabs and splits in
//! its own document: one list of spaces for all machines, split trees of
//! two, and terminals tied to panes by the labels `space` and `pane`.
//! Spaces with a live terminal go into their machine's shared document
//! under the ids they had. A space without one is not carried over: it
//! has nothing to show. No terminal ends.

use crate::shared::{Extras, SharedSpace, SharedTab};
use crate::state::{Axis, LOCAL, Node, folder_name, fresh_id, local, qualify};
use crate::store::{Private, TabView, VERSION};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Where the unconverted document is copied before anything is written.
pub const BACKUP: &str = "koalaty-before-shared-layout";
/// The ids of the copies an older koalaty put into the shared documents.
const COPY: &str = "kty-";

/// A live terminal of the older koalaty: its address and the pane its label names.
pub struct Placed {
    pub address: String,
    pub pane: String,
}

#[derive(Default, Debug, PartialEq)]
pub struct Converted {
    /// The spaces to put into each machine's shared document.
    pub documents: BTreeMap<String, Vec<SharedSpace>>,
    /// Old spaces of machines that cannot be reached yet, as they were.
    pub unconverted: Vec<Value>,
    pub shown_tabs: BTreeMap<String, String>,
    pub tabs: BTreeMap<String, TabView>,
    /// The `herdr.space` and `herdr.tab` label of each placed terminal.
    pub labels: Vec<(String, String, String)>,
}

/// Whether a `koalaty` document is from before the shared layout.
pub fn needed(value: &Value) -> bool {
    !value.is_null() && value["version"].as_u64().unwrap_or(0) < VERSION as u64
}

fn text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or("").to_string()
}

/// A split tree of two as the app's nodes, without the panes that have no terminal.
fn tree(node: &Value, address_of: &BTreeMap<&str, &str>, machine: &str) -> Option<Node> {
    if let Some(pane) = node["Leaf"].as_str() {
        return address_of.get(pane).map(|address| Node::block(pane, local(address, machine)));
    }
    let split = &node["Split"];
    let ratio = (split["ratio"].as_f64().unwrap_or(0.5).clamp(0.1, 0.9) * 1e4).round() / 1e4;
    match (tree(&split["a"], address_of, machine), tree(&split["b"], address_of, machine)) {
        (Some(mut first), Some(mut second)) => {
            (first.weight, second.weight) = (Some(ratio as f32), Some(((1.0 - ratio) * 1e4).round() as f32 / 1e4));
            let axis = if split["axis"] == "Column" { Axis::Column } else { Axis::Row };
            Some(Node::container(&fresh_id("s"), axis, vec![first, second]))
        }
        (one, other) => one.or(other),
    }
}

/// The name to keep for an old space: only one a person gave it. The old
/// koalaty named a space after its branch, `main`, or the project.
fn given_name(space: &Value, home: &str) -> String {
    let name = text(space, "name");
    let automatic = match space["project"].as_str() {
        Some(project) => name == text(space, "branch") || name == "main" || name == project,
        None => matches!(name.as_str(), "home" | "scratch") && text(space, "path") == home,
    };
    if automatic || name == folder_name(&text(space, "path")) { String::new() } else { name }
}

/// Converts old spaces. `live` are the terminals that carry a pane label,
/// `reachable` says whether a machine's document can be written now, and
/// `home` is this machine's home folder.
pub fn convert(spaces: &[Value], live: &[Placed], reachable: &dyn Fn(&str) -> bool, home: &str) -> Converted {
    let mut out = Converted::default();
    for space in spaces {
        let machine = text(space, "machine");
        if !reachable(&machine) {
            out.unconverted.push(space.clone());
            continue;
        }
        let id = text(space, "id");
        let address_of: BTreeMap<&str, &str> = live
            .iter()
            .filter(|term| crate::state::machine_of(&term.address) == machine)
            .map(|term| (term.pane.as_str(), term.address.as_str()))
            .collect();
        let mut tabs = Vec::new();
        for tab in space["tabs"].as_array().into_iter().flatten() {
            let Some(top) = tree(&tab["layout"], &address_of, &machine) else { continue };
            let tab_id = text(tab, "id");
            // The tab's row takes a row's children, as the app's own splits make them.
            let children = if top.kind == crate::state::Kind::Row { top.children } else { vec![top] };
            let root = Node::container(&tab_id, Axis::Row, children);
            for (_, address) in root.terminals() {
                out.labels.push((qualify(address, &machine), id.clone(), tab_id.clone()));
            }
            let shown = qualify(&tab_id, &machine);
            let view = TabView { focus: qualify(&text(tab, "focus"), &machine), zoom: tab["zoom"] == true };
            out.tabs.insert(shown.clone(), view);
            if space["active_tab"].as_u64() == tab["\u{0}index"].as_u64() {
                out.shown_tabs.insert(qualify(&id, &machine), shown);
            }
            tabs.push(SharedTab { id: tab_id, name: text(tab, "name"), root, rest: Map::new() });
        }
        let home = if machine == LOCAL { home } else { "" };
        if tabs.is_empty() {
            continue;
        }
        let koalaty = Extras { command: text(space, "command"), nvim: space["nvim"] == true, rest: Map::new() };
        let koalaty = Some(koalaty).filter(|extras| *extras != Extras::default());
        let shared = SharedSpace {
            id,
            name: given_name(space, home),
            folder: text(space, "path"),
            tabs,
            koalaty,
            rest: Map::new(),
        };
        out.documents.entry(machine).or_default().push(shared);
    }
    out
}

/// The old spaces with each tab's place in its space noted, so the shown tab is found by id.
pub fn old_spaces(value: &Value) -> Vec<Value> {
    let mut spaces = value["spaces"].as_array().cloned().unwrap_or_default();
    for space in &mut spaces {
        for (index, tab) in space["tabs"].as_array_mut().into_iter().flatten().enumerate() {
            tab["\u{0}index"] = Value::from(index);
        }
    }
    spaces
}

/// A machine's shared document with the converted spaces in it. The copies
/// an older koalaty wrote go, since the spaces themselves are there now. A
/// space that is in the document already stays as it is, so converting twice changes nothing.
pub fn into_document(existing: &crate::shared::Document, spaces: &[SharedSpace]) -> crate::shared::Document {
    let mut document = existing.clone();
    document.spaces.retain(|space| !space.id.starts_with(COPY));
    for space in spaces {
        if !document.spaces.iter().any(|known| known.id == space.id) {
            document.spaces.push(space.clone());
        }
    }
    document
}

/// What stays in koalaty's own document from an old one. The spaces are added by the caller.
pub fn private_of(value: &Value) -> Private {
    let ids = |key: &str| -> Vec<String> {
        let list = value[key].as_array().into_iter().flatten();
        list.filter_map(|id| id.as_str()).map(|id| new_id(value, id)).collect()
    };
    Private {
        version: VERSION,
        order: value["spaces"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|s| qualify(&text(s, "id"), &text(s, "machine")))
            .collect(),
        active_space: value["active_space"].as_str().map(|id| new_id(value, id)),
        sidebar: value["sidebar"].as_bool().unwrap_or(true),
        recent: ids("recent"),
        machine_icons: serde_json::from_value(value["machine_icons"].clone()).unwrap_or_default(),
        ..Private::default()
    }
}

/// An old space id as the new state names it: with its machine in front when it is another one.
fn new_id(value: &Value, id: &str) -> String {
    let spaces = value["spaces"].as_array().into_iter().flatten();
    let machine =
        spaces.filter(|space| space["id"] == id).map(|space| text(space, "machine")).next().unwrap_or_default();
    qualify(id, &machine)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::Document;
    use serde_json::json;

    fn old() -> Value {
        json!({"next_id": 9, "sidebar": false, "active_space": "s2", "recent": ["s2", "s1"],
            "projects": [{"name": "demo", "checkouts": {"": "/w/demo"}}],
            "spaces": [
                {"id": "s1", "name": "main", "project": "demo", "path": "/w/demo", "branch": "main", "active_tab": 1, "tabs": [
                    {"id": "t1", "name": "agents", "focus": "p2", "zoom": true, "layout": {"Split": {"axis": "Row", "ratio": 0.6,
                        "a": {"Leaf": "p1"}, "b": {"Split": {"axis": "Column", "ratio": 0.5, "a": {"Leaf": "p2"}, "b": {"Leaf": "p3"}}}}}},
                    {"id": "t2", "name": "", "focus": "p4", "layout": {"Leaf": "p4"}},
                    {"id": "t3", "name": "never opened", "focus": "p5", "layout": {"Leaf": "p5"}}]},
                {"id": "s2", "name": "feat/x", "project": "demo", "machine": "box", "path": "/wt/x", "branch": "feat/x", "base": "main",
                 "worktree": true, "nvim": true, "tabs": [{"id": "t4", "name": "", "focus": "p6", "layout": {"Leaf": "p6"}}]},
                {"id": "s3", "name": "notes", "path": "/n", "command": "nvim", "tabs": [{"id": "t5", "focus": "p7", "layout": {"Leaf": "p7"}}]},
                {"id": "s4", "name": "home", "path": "/home/me", "tabs": []}]})
    }

    fn live() -> Vec<Placed> {
        let term = |address: &str, pane: &str| Placed { address: address.into(), pane: pane.into() };
        vec![term("t7", "p1"), term("t8", "p3"), term("t9", "p4"), term("box/t1", "p6")]
    }

    #[test]
    fn spaces_with_terminals_move_into_their_machines_document() {
        let value = old();
        assert!(needed(&value) && !needed(&Value::Null) && !needed(&json!({"version": 2})));
        let converted = convert(&old_spaces(&value), &live(), &|_| true, "/home/me");
        let here = &converted.documents[LOCAL];
        assert_eq!(here.len(), 1);
        // The automatic name goes: the app then names the space after its folder.
        assert_eq!(
            serde_json::to_value(&here[0]).unwrap(),
            json!({"id": "s1", "name": "", "folder": "/w/demo",
            "tabs": [
                {"id": "t1", "name": "agents", "root": {"id": "t1", "type": "row", "children": [
                    {"id": "p1", "type": "block", "content": {"terminal": "t7"}, "size": {"weight": 0.6}},
                    {"id": "p3", "type": "block", "content": {"terminal": "t8"}, "size": {"weight": 0.4}}]}},
                {"id": "t2", "name": "", "root": {"id": "t2", "type": "row", "children": [
                    {"id": "p4", "type": "block", "content": {"terminal": "t9"}}]}}]})
        );
        // The other machine's document names its terminal without the machine.
        let there = &converted.documents["box"][0];
        assert_eq!(there.tabs[0].root.terminals(), [("p6", "t1")]);
        assert_eq!(there.koalaty.as_ref().map(|k| k.nvim), Some(true));
        // Spaces without a terminal are not carried over. A name someone typed stays on one that is.
        let named =
            convert(&old_spaces(&value), &[Placed { address: "t1".into(), pane: "p7".into() }], &|_| true, "/home/me");
        assert_eq!(
            named.documents[LOCAL].iter().map(|s| (s.id.as_str(), s.name.as_str())).collect::<Vec<_>>(),
            [("s3", "notes")]
        );
        assert_eq!(converted.shown_tabs, [("s1".to_string(), "t2".to_string())].into_iter().collect());
        assert_eq!(converted.tabs["t1"], TabView { focus: "p2".into(), zoom: true });
        assert!(converted.labels.contains(&("box/t1".to_string(), "s2".to_string(), "t4".to_string())));
        let private = private_of(&value);
        assert_eq!((private.active_space.as_deref(), private.sidebar), (Some("box/s2"), false));
        assert_eq!(private.recent, ["box/s2", "s1"]);
        assert_eq!(private.order, ["s1", "box/s2", "s3", "s4"]);
    }

    #[test]
    fn an_offline_machine_waits_and_a_second_run_changes_nothing() {
        let value = old();
        let converted = convert(&old_spaces(&value), &live(), &|machine| machine == LOCAL, "/home/me");
        assert!(!converted.documents.contains_key("box"));
        assert_eq!(converted.unconverted.len(), 1);
        let later = convert(&converted.unconverted, &live(), &|_| true, "/home/me");
        assert_eq!(later.documents["box"][0].id, "s2");
        // The copy the older koalaty wrote goes, what the app made stays, and a second run adds nothing.
        let existing =
            Document::read(&json!({"spaces": [{"id": "kty-s1", "tabs": []}, {"id": "made-in-app", "tabs": []}]}))
                .unwrap();
        let once = into_document(&existing, &converted.documents[LOCAL]);
        assert_eq!(once.spaces.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["made-in-app", "s1"]);
        assert_eq!(into_document(&once, &converted.documents[LOCAL]), once);
    }
}
