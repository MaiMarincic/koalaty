//! The safety of the Herdr app's document, proved on documents shaped as
//! the app writes them (`tests/fixtures`): what koalaty reads it writes
//! back, keys it does not know survive its writes at every level, a
//! document it cannot read is refused with the reason, and two writers
//! merge as `docs/src/integrations.md` says under "Two writers".

use super::*;
use crate::state::Axis;
use serde_json::json;

const SINGLE: &str = include_str!("../../tests/fixtures/app-0.1.21-single.json");
const SPLITS: &str = include_str!("../../tests/fixtures/app-0.1.21-splits.json");
const PANES: &str = include_str!("../../tests/fixtures/app-0.1.21-panes.json");
const OMITTED: &str = include_str!("../../tests/fixtures/app-omitted.json");
const NEXT: &str = include_str!("../../tests/fixtures/app-next-floating.json");
const KOALATY: &str = include_str!("../../tests/fixtures/koalaty.json");

/// Every fixture that names all its fields, by name.
const WHOLE: [(&str, &str); 5] =
    [("single", SINGLE), ("splits", SPLITS), ("panes", PANES), ("next", NEXT), ("koalaty", KOALATY)];

fn value(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn doc(text: &str) -> Document {
    Document::parse(&value(text)).unwrap()
}

fn state_of(document: &Document, machine: &str) -> State {
    let mut state = State::default();
    document.apply(&mut state, machine);
    state
}

/// What koalaty would write for a machine after `change`, given the document as it read it.
fn written(read: &Value, machine: &str, change: impl FnOnce(&mut State)) -> Value {
    let base = Document::parse(read).unwrap();
    let mut state = state_of(&base, machine);
    change(&mut state);
    Document::capture(&state, machine, Some(&base)).value()
}

/// Puts a key koalaty does not know into every object of a document: the
/// document, each space, koalaty's own key, each tab, each node, what a
/// block shows, and the objects inside those. Returns how many it placed.
fn mark(value: &mut Value, path: &str, placed: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            for (key, child) in fields.iter_mut() {
                mark(child, &format!("{path}/{key}"), placed);
            }
            // A size that is only a weight is the one object koalaty rewrites. A size with more is kept whole.
            if fields.len() == 1 && fields.contains_key("weight") {
                return;
            }
            fields.insert("x-unknown".into(), json!({"at": path, "list": [1, {"deep": true}]}));
            placed.push(path.to_string());
        }
        Value::Array(items) => {
            for (index, child) in items.iter_mut().enumerate() {
                mark(child, &format!("{path}/{index}"), placed);
            }
        }
        _ => {}
    }
}

/// The places of the marks that are in a document.
fn marks(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            if let Some(at) = fields.get("x-unknown").and_then(|mark| mark["at"].as_str()) {
                assert_eq!(fields["x-unknown"]["list"], json!([1, {"deep": true}]), "a mark changed at {at}");
                found.push(at.to_string());
            }
            fields.iter().filter(|(key, _)| *key != "x-unknown").for_each(|(_, child)| marks(child, found));
        }
        Value::Array(items) => items.iter().for_each(|child| marks(child, found)),
        _ => {}
    }
}

fn sorted(mut list: Vec<String>) -> Vec<String> {
    list.sort();
    list
}

#[test]
fn what_the_app_wrote_is_read_and_written_back_the_same() {
    for (name, text) in WHOLE {
        let read = value(text);
        assert_eq!(doc(text).value(), read, "{name}");
        for machine in [LOCAL, "box"] {
            // Reading alone is no reason to write: the state says what the document says.
            assert_eq!(written(&read, machine, |_| {}), read, "{name} on {machine:?}");
            assert_eq!(
                Document::capture(&state_of(&doc(text), machine), machine, Some(&doc(text))),
                doc(text),
                "{name} on {machine:?}"
            );
        }
    }
}

#[test]
fn the_ids_of_another_machine_are_this_clients_and_the_document_keeps_its_own() {
    let state = state_of(&doc(PANES), "box");
    let space = &state.spaces[0];
    assert_eq!(
        (space.id.as_str(), space.tabs[0].id.as_str()),
        ("box/spaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "box/tbaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    let layout = &space.tabs[0].layout;
    assert_eq!(
        layout.terminals(),
        [("box/pa", "box/t1"), ("box/pc", "box/t2"), ("box/pd", "box/t3"), ("box/pe", "box/t5")]
    );
    // The stack shows the child the document names, and a hidden pane is not drawn.
    assert_eq!(layout.panes(), ["box/pa", "box/pb", "box/pd", "box/pf"]);
    // A mod's props are the mod's own: the terminal they name is not an address of the layout.
    assert_eq!(
        layout.find("box/pb").unwrap().content,
        json!({"mod": "files", "props": {"terminal": "t1", "path": "/w/src"}})
    );
}

#[test]
fn fields_the_app_accepts_as_left_out_read_as_empty() {
    let read = doc(OMITTED);
    let (space, tab) = (&read.spaces[0], &read.spaces[0].tabs[0]);
    assert_eq!(
        (space.name.as_str(), space.folder.as_str(), tab.name.as_str(), tab.root.children.len()),
        ("", "", "", 0)
    );
    assert_eq!(Document::parse(&json!({})).unwrap(), Document::default());
    assert_eq!(Document::parse(&Value::Null).unwrap(), Document::default());
    // Written, they are there and empty, as the app writes them.
    assert_eq!(
        read.value(),
        json!({"spaces": [{"id": "s", "name": "", "folder": "", "tabs": [{"id": "t", "name": "", "root": {"id": "", "type": "row", "children": []}}]}]})
    );
}

#[test]
fn keys_koalaty_does_not_know_survive_every_kind_of_write() {
    for (name, text) in WHOLE {
        let mut read = value(text);
        let mut placed = Vec::new();
        mark(&mut read, "", &mut placed);
        assert!(placed.len() >= 5, "{name}");
        for machine in [LOCAL, "box"] {
            let id = |local: &str| qualify(local, machine);
            let space = id(read["spaces"][0]["id"].as_str().unwrap());
            let tab = id(read["spaces"][0]["tabs"][0]["id"].as_str().unwrap());
            let pane = id(read["spaces"][0]["tabs"][0]["root"]["children"][0]["id"].as_str().unwrap());
            let check = |what: &str, out: Value| {
                let mut found = Vec::new();
                marks(&out, &mut found);
                assert_eq!(sorted(found), sorted(placed.clone()), "{name} on {machine:?} after {what}");
                out
            };
            // Nothing changed: the same document, marks and all.
            assert_eq!(check("reading", written(&read, machine, |_| {})), read);
            // A split to the right and one down, a rename, a new tab, a new space, a resize, a swap,
            // another order of tabs and spaces, and what koalaty keeps on a space.
            check(
                "a split",
                written(&read, machine, |state| {
                    let layout = &mut state.space_mut(&space).unwrap().tabs[0].layout;
                    assert!(layout.split(&pane, Direction::Right, Node::block(&id("new1"), &id("t91")), &id("col1")));
                    assert!(layout.split(&pane, Direction::Down, Node::block(&id("new2"), &id("t92")), &id("col2")));
                }),
            );
            check(
                "a rename",
                written(&read, machine, |state| {
                    let found = state.space_mut(&space).unwrap();
                    found.name = "renamed".into();
                    found.tabs[0].name = "renamed".into();
                    (found.command, found.nvim, found.path) = ("codex".into(), !found.nvim, "/elsewhere".into());
                }),
            );
            check(
                "a new tab and space",
                written(&read, machine, |state| {
                    state
                        .space_mut(&space)
                        .unwrap()
                        .tabs
                        .insert(0, Tab::new(&id("tbnew"), "", Node::block(&id("pnew"), &id("t93"))));
                    let tab = Tab::new(&id("tbnew2"), "", Node::block(&id("pnew2"), &id("t94")));
                    state.spaces.insert(
                        0,
                        Space { id: id("spnew"), machine: machine.into(), tabs: vec![tab], ..Space::default() },
                    );
                }),
            );
            check(
                "a resize and a swap",
                written(&read, machine, |state| {
                    let layout = &mut state.space_mut(&space).unwrap().tabs[0].layout;
                    layout.split(&pane, Direction::Right, Node::block(&id("new1"), &id("t91")), &id("col1"));
                    layout.resize(&pane, Direction::Right, 0.1);
                    assert!(layout.swap(&pane, &id("new1")));
                }),
            );
            check(
                "another order",
                written(&read, machine, |state| {
                    state.spaces.reverse();
                    state.spaces.iter_mut().for_each(|space| space.tabs.reverse());
                }),
            );
            check(
                "an adopted terminal",
                written(&read, machine, |state| {
                    assert!(adopt(state, &id("t95"), &space, Some(&tab), "/x"));
                    assert!(adopt(state, &id("t96"), &space, None, "/x"));
                    assert!(adopt(state, &id("t97"), &id("spadopted"), None, "/x"));
                }),
            );
            // Closing a pane takes its own keys with it and nothing else.
            let out = written(&read, machine, |state| {
                state.space_mut(&space).unwrap().tabs[0].layout.remove(&pane);
            });
            let mut found = Vec::new();
            marks(&out, &mut found);
            let gone: Vec<String> = placed.iter().filter(|at| !found.contains(at)).cloned().collect();
            assert!(
                !gone.is_empty() && gone.iter().all(|at| at.starts_with("/spaces/0/tabs/0/root")),
                "{name} on {machine:?}: {gone:?}"
            );
        }
    }
}

#[test]
fn keys_koalaty_does_not_know_survive_a_merge_from_either_side() {
    let mut read = value(SPLITS);
    let mut placed = Vec::new();
    mark(&mut read, "", &mut placed);
    let base = Document::parse(&read).unwrap();
    // We split a pane and renamed a space. They renamed a tab and added a key of their own to it.
    let mut ours = base.clone();
    ours.spaces[0].tabs[0].root.split(
        "p11111111111111111111111111111111",
        Direction::Down,
        Node::block("pours", "t90"),
        "sours",
    );
    ours.spaces[1].name = "mine".into();
    let mut theirs = base.clone();
    theirs.spaces[0].tabs[1].name = "theirs".into();
    theirs.spaces[0].tabs[1].rest.insert("pinned".into(), json!(true));
    theirs.rest.insert("theme".into(), json!("dark"));
    let merged = merge(&base, &ours, &theirs).value();
    let mut found = Vec::new();
    marks(&merged, &mut found);
    assert_eq!(sorted(found), sorted(placed));
    assert_eq!(
        (merged["spaces"][0]["tabs"][1]["pinned"].clone(), merged["theme"].clone()),
        (json!(true), json!("dark"))
    );
    assert_eq!(
        (merged["spaces"][1]["name"].as_str(), merged["spaces"][0]["tabs"][1]["name"].as_str()),
        (Some("mine"), Some("theirs"))
    );
}

#[test]
fn a_weight_with_keys_koalaty_does_not_know_is_used_and_keeps_them() {
    let mut read = value(SINGLE);
    let root = &mut read["spaces"][0]["tabs"][0]["root"];
    let id = root["children"][0]["id"].as_str().unwrap().to_string();
    root["children"][0]["size"] = json!({"weight": 0.5, "snap": "left"});
    assert_eq!(written(&read, LOCAL, |_| {}), read);
    // It is a weight: a split halves it, a resize moves it, and the key beside it stays.
    let out = written(&read, LOCAL, |state| {
        let layout = &mut state.spaces[0].tabs[0].layout;
        assert_eq!(layout.find(&id).unwrap().weight, Some(0.5));
        assert!(layout.split(&id, Direction::Right, Node::block("pnew", "t9"), "col"));
        assert!(layout.resize(&id, Direction::Right, 0.2));
    });
    let children = &out["spaces"][0]["tabs"][0]["root"]["children"];
    assert_eq!(
        (children[0]["size"].clone(), children[1]["size"].clone()),
        (json!({"weight": 0.35, "snap": "left"}), json!({"weight": 0.15}))
    );
    // A size the app reads as pixels is no weight, whatever else it carries. It is kept whole.
    root_of(&mut read)["children"][0]["size"] = json!({"px": 300, "weight": 0.5});
    assert_eq!(written(&read, LOCAL, |_| {}), read);
    let out = written(&read, LOCAL, |state| {
        let layout = &mut state.spaces[0].tabs[0].layout;
        assert_eq!(layout.find(&id).unwrap().weight, None);
        layout.split(&id, Direction::Right, Node::block("pnew", "t9"), "col");
    });
    assert_eq!(out["spaces"][0]["tabs"][0]["root"]["children"][0]["size"], json!({"px": 300, "weight": 0.5}));
}

fn root_of(document: &mut Value) -> &mut Value {
    &mut document["spaces"][0]["tabs"][0]["root"]
}

#[test]
fn a_document_koalaty_cannot_read_is_refused_with_the_reason() {
    let space = |root: Value| json!({"spaces": [{"id": "s", "tabs": [{"id": "t", "root": root}]}]});
    let unreadable = [
        (json!([]), "not an object"),
        (json!("spaces"), "not an object"),
        (json!(7), "not an object"),
        (json!({"spaces": {}}), "expected a sequence"),
        (json!({"spaces": null}), "expected a sequence"),
        (json!({"spaces": [7]}), "invalid type"),
        (json!({"spaces": [{"id": 7}]}), "invalid type"),
        (json!({"spaces": [{"id": "s", "tabs": {}}]}), "expected a sequence"),
        (json!({"spaces": [{"id": "s", "tabs": [{"id": 3}]}]}), "a tab's id is not text"),
        (json!({"spaces": [{"id": "s", "koalaty": "claude"}]}), "invalid type"),
        (json!({"spaces": [{"id": "s", "koalaty": {"nvim": "yes"}}]}), "invalid type"),
        // A space the state could not tell from another.
        (json!({"spaces": [{"name": "nameless", "tabs": []}]}), "a space has no id"),
        // A kind of node, or a tree, made after this koalaty.
        (space(json!({"id": "t", "type": "grid", "children": []})), "tab t has a layout koalaty cannot read"),
        (space(json!({"id": "t", "type": "row"})), "tab t has a layout koalaty cannot read"),
        (
            space(json!({"id": "t", "type": "row", "children": [{"id": "p", "type": "block"}]})),
            "tab t has a layout koalaty cannot read",
        ),
        (
            space(json!({"id": "t", "type": "row", "children": [{"id": 4, "type": "block", "content": {}}]})),
            "tab t has a layout koalaty cannot read",
        ),
        (space(json!("row")), "tab t has a layout koalaty cannot read"),
        // A document that says it is of another format.
        (json!({"version": 2, "spaces": []}), "it names a format version, 2"),
        (json!({"version": "2027-01", "layout": {"spaces": []}}), "it names a format version"),
    ];
    for (value, why) in unreadable {
        let refused = Document::parse(&value).unwrap_err();
        assert!(refused.contains(why), "{value}: {refused}");
        assert_eq!(Document::read(&value), None, "{value}");
    }
    // What a block shows is the app's business: a kind koalaty does not know is kept and not drawn.
    let future = space(
        json!({"id": "t", "type": "row", "children": [{"id": "p", "type": "block", "content": {"agent": "focused"}}, {"id": "q", "type": "block", "content": {"browser": {"url": "x"}}}]}),
    );
    let read = Document::parse(&future).unwrap();
    assert!(read.spaces[0].tabs[0].root.panes().is_empty());
    assert_eq!(read.value()["spaces"][0]["tabs"][0]["root"], future["spaces"][0]["tabs"][0]["root"]);
}

// ---- two writers ----

fn tab(id: &str, pane: &str, address: &str) -> SharedTab {
    SharedTab {
        id: id.into(),
        name: String::new(),
        root: Node::container(id, Axis::Row, vec![Node::block(pane, address)]),
        rest: Map::new(),
    }
}

fn ids(document: &Document) -> Vec<(&str, Vec<&str>)> {
    document
        .spaces
        .iter()
        .map(|space| (space.id.as_str(), space.tabs.iter().map(|tab| tab.id.as_str()).collect()))
        .collect()
}

const DEMO: &str = "sp11111111111111111111111111111111";
const NOTES: &str = "sp22222222222222222222222222222222";
const AGENTS: &str = "tb11111111111111111111111111111111";
const SECOND: &str = "tb22222222222222222222222222222222";
const THIRD: &str = "tb33333333333333333333333333333333";
const P1: &str = "p11111111111111111111111111111111";
const P2: &str = "p22222222222222222222222222222222";
const P3: &str = "p33333333333333333333333333333333";
const P4: &str = "p44444444444444444444444444444444";

#[test]
fn both_changed_different_things_and_both_stay() {
    let base = doc(SPLITS);
    // We added a tab after the first and closed the notes' adopted tab.
    // They added a tab at the end, a space in front, and moved the notes first.
    let mut ours = base.clone();
    ours.spaces[0].tabs.insert(1, tab("tbours", "pours", "t90"));
    ours.spaces[1].tabs.remove(1);
    let mut theirs = base.clone();
    theirs.spaces[0].tabs.push(tab("tbtheirs", "ptheirs", "t91"));
    theirs.spaces.swap(0, 1);
    theirs.spaces.insert(
        0,
        SharedSpace { id: "sptheirs".into(), tabs: vec![tab("tbx", "px", "t92")], ..SharedSpace::default() },
    );
    let merged = merge(&base, &ours, &theirs);
    // The order is theirs. Our tab comes after the tab it followed with us.
    assert_eq!(
        ids(&merged),
        [("sptheirs", vec!["tbx"]), (NOTES, vec![THIRD]), (DEMO, vec![AGENTS, "tbours", SECOND, "tbtheirs"])]
    );
    // Both made a space: both are there, ours after the space it followed.
    let mut ours = base.clone();
    ours.spaces
        .insert(1, SharedSpace { id: "spours".into(), tabs: vec![tab("tby", "py", "t93")], ..SharedSpace::default() });
    assert_eq!(
        ids(&merge(&base, &ours, &theirs)).iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        ["sptheirs", NOTES, DEMO, "spours"]
    );
}

#[test]
fn both_named_one_thing_and_the_later_name_is_written() {
    let base = doc(SPLITS);
    let mut ours = base.clone();
    (ours.spaces[0].tabs[0].name, ours.spaces[1].name, ours.spaces[1].folder) =
        ("ours".into(), "ours".into(), "/ours".into());
    ours.spaces[0].koalaty = Some(Extras { command: "claude".into(), ..Extras::default() });
    let mut theirs = base.clone();
    (theirs.spaces[0].tabs[0].name, theirs.spaces[1].name) = ("theirs".into(), "theirs".into());
    let merged = merge(&base, &ours, &theirs);
    // Koalaty writes after the app did, so its name is the later one.
    assert_eq!((merged.spaces[0].tabs[0].name.as_str(), merged.spaces[1].name.as_str()), ("ours", "ours"));
    // A name only they changed is theirs.
    theirs.spaces[0].tabs[1].name = "only theirs".into();
    assert_eq!(merge(&base, &ours, &theirs).spaces[0].tabs[1].name, "only theirs");
    // What only we changed is ours: the folder, and what koalaty keeps on the space.
    assert_eq!(
        (merged.spaces[1].folder.as_str(), merged.spaces[0].koalaty.as_ref().map(|k| k.command.as_str())),
        ("/ours", Some("claude"))
    );
}

#[test]
fn both_changed_the_splits_of_one_tab_and_the_apps_layout_stays() {
    let base = doc(SPLITS);
    // We closed p2 and split p4 to the right. They swapped p1 and p4, dragged a border and closed p3.
    let mut ours = base.clone();
    let root = &mut ours.spaces[0].tabs[0].root;
    root.remove(P2);
    assert!(root.split(P4, Direction::Right, Node::block("pours", "t90"), "sours"));
    let mut theirs = base.clone();
    let root = &mut theirs.spaces[0].tabs[0].root;
    assert!(root.swap(P1, P4));
    root.resize(P1, Direction::Left, 0.1);
    root.remove(P3);
    let merged = merge(&base, &ours, &theirs);
    let root = &merged.spaces[0].tabs[0].root;
    // Their order, without the pane we closed, and with our new pane at the end of its row.
    assert_eq!(root.terminals(), [(P4, "t4"), (P1, "t1"), ("pours", "t90")]);
    // The panes we closed stay closed, the panes they closed stay closed.
    assert!(root.find(P2).is_none() && root.find(P3).is_none());
    // A terminal is in one pane only, also when both gave it one.
    let mut both = theirs.clone();
    both.spaces[0].tabs[0].root.split(P4, Direction::Down, Node::block("ptheirs", "t90"), "stheirs");
    let merged = merge(&base, &ours, &both);
    let placed: Vec<&str> = merged.spaces[0].tabs[0]
        .root
        .terminals()
        .into_iter()
        .map(|(_, address)| address)
        .filter(|address| *address == "t90")
        .collect();
    assert_eq!(placed, ["t90"]);
    assert!(merged.spaces[0].tabs[0].root.find("ptheirs").is_some());
}

#[test]
fn what_one_side_closed_stays_closed_unless_the_other_changed_it() {
    let base = doc(SPLITS);
    // We closed the second tab. They did not touch it: it is gone.
    let mut ours = base.clone();
    ours.spaces[0].tabs.remove(1);
    assert_eq!(ids(&merge(&base, &ours, &base))[0].1, [AGENTS]);
    // They renamed it since: their change brings it back.
    let mut theirs = base.clone();
    theirs.spaces[0].tabs[1].name = "kept".into();
    assert_eq!(ids(&merge(&base, &ours, &theirs))[0].1, [AGENTS, SECOND]);
    // They closed a tab we did not touch: gone.
    let mut closed = base.clone();
    closed.spaces[0].tabs.remove(1);
    assert_eq!(ids(&merge(&base, &base, &closed))[0].1, [AGENTS]);
    // They closed a space while we added a tab to it: the space is closed, with our tab.
    let mut ours = base.clone();
    ours.spaces[1].tabs.push(tab("tbours", "pours", "t90"));
    let mut closed = base.clone();
    closed.spaces.remove(1);
    let merged = merge(&base, &ours, &closed);
    assert_eq!(ids(&merged).iter().map(|(id, _)| *id).collect::<Vec<_>>(), [DEMO]);
    assert!(merged.placed().iter().all(|(address, _, _)| *address != "t90"));
    // Both closed the same space: it is gone, and nothing is left to write.
    let mut ours = base.clone();
    ours.spaces.remove(1);
    assert_eq!(merge(&base, &ours, &closed), closed);
}

#[test]
fn the_same_change_on_both_sides_leaves_nothing_to_write() {
    let base = doc(SPLITS);
    // Both clients gave the same labelled terminals a pane: the ids come from the address, so the documents agree.
    let adopted = |document: &Document| {
        let mut state = state_of(document, LOCAL);
        assert!(adopt(&mut state, "t20", DEMO, Some(SECOND), "/x"));
        assert!(adopt(&mut state, "t21", DEMO, None, "/x"));
        assert!(adopt(&mut state, "t22", "spfresh", Some("tbfresh"), "/x"));
        Document::capture(&state, LOCAL, Some(document))
    };
    let (ours, theirs) = (adopted(&base), adopted(&base));
    assert_eq!(ours, theirs);
    assert_eq!(merge(&base, &ours, &theirs), theirs);
    // Any merge, merged again with what came out, changes nothing.
    let mut other = base.clone();
    other.spaces[0].tabs[0].root.remove(P2);
    for (ours, theirs) in [(&ours, &other), (&other, &theirs), (&base, &other), (&other, &base)] {
        let merged = merge(&base, ours, theirs);
        assert_eq!(merge(theirs, &merged, theirs), merged);
        assert_eq!(merge(&merged, &merged, &merged), merged);
    }
}

#[test]
fn a_terminal_is_adopted_beside_the_last_pane_of_its_tab_shown_or_not() {
    // The app counts every pane of the tab, also a hidden one and one a stack does not show.
    let mut state = state_of(&doc(PANES), LOCAL);
    state.spaces[0].tabs[0].layout.find_mut("pf").unwrap().rest.insert("hidden".into(), json!(true));
    assert!(adopt(
        &mut state,
        "t50",
        "spaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        Some("tbaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
        "/x"
    ));
    let layout = &state.spaces[0].tabs[0].layout;
    let order: Vec<&str> = layout.blocks().into_iter().map(|block| block.id.as_str()).collect();
    assert_eq!(order, ["pa", "pb", "pc", "pd", "pe", "pf", "adopt:p:t50"]);
    assert_eq!(layout.find("adopt:p:t50").unwrap().weight, Some(0.5));
}
