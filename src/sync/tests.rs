//! Reads and writes of the shared document against a fake core, and the
//! two writers of `docs/src/integrations.md` end to end: koalaty on one
//! side, the Herdr app writing into the same core on the other.

use super::*;
use crate::core::fake::{self, Fake};
use crate::shared::{SharedSpace, SharedTab, adopt};
use crate::state::{Direction, Space};
use std::sync::Arc;

const SPLITS: &str = include_str!("../../tests/fixtures/app-0.1.21-splits.json");
const DEMO: &str = "sp11111111111111111111111111111111";
const AGENTS: &str = "tb11111111111111111111111111111111";
const SECOND: &str = "tb22222222222222222222222222222222";
const P1: &str = "p11111111111111111111111111111111";
const P2: &str = "p22222222222222222222222222222222";

fn splits() -> Value {
    serde_json::from_str(SPLITS).unwrap()
}

async fn connected() -> (Fake, Arc<Core>) {
    let fake = Fake::start();
    let (core, _inbox) = Core::connect_to(&fake.path).await.unwrap();
    (fake, core)
}

fn space(id: &str, address: &str) -> SharedSpace {
    let root = Node::container("tbx", crate::state::Axis::Row, vec![Node::block("px", address)]);
    SharedSpace {
        id: id.into(),
        tabs: vec![SharedTab { id: "tbx".into(), name: String::new(), root, rest: Map::new() }],
        ..SharedSpace::default()
    }
}

/// Koalaty's side of one machine's document without the rest of the app.
/// It takes every decision from `step`, as `App::flush` does, and treats
/// what comes back as `App::on_doc` and `App::absorb` do.
#[derive(Default)]
struct Client {
    state: State,
    slot: Slot,
    /// The machine's core is one koalaty writes no layout on.
    read_only: bool,
}

impl Client {
    /// A client that read `base` at `version` before.
    fn at(base: Document, version: u64) -> Client {
        Client { slot: Slot { base: Some(base), version, ..Slot::default() }, ..Client::default() }
    }

    /// Reads and writes until there is nothing left to do.
    async fn sync(&mut self, core: &Core) {
        for _ in 0..10 {
            let write = match step(&self.slot, self.read_only, &self.state, LOCAL) {
                Step::Read => None,
                Step::Write(wanted) => Some(wanted),
                Step::Nothing => return,
            };
            self.slot.stale = false;
            match round(core, LOCAL, self.slot.version, write).await {
                DocOutcome::Written(document, version) => {
                    (self.slot.base, self.slot.version, self.slot.error) = (Some(document), version, None)
                }
                DocOutcome::Read(value, version) | DocOutcome::Conflict(value, version) => {
                    match Document::parse(&value) {
                        Ok(theirs) => {
                            let base = self.slot.base.clone().unwrap_or_default();
                            merged(&self.state, LOCAL, &base, &theirs).apply(&mut self.state, LOCAL);
                            (self.slot.base, self.slot.version, self.slot.error) = (Some(theirs), version, None);
                        }
                        Err(why) => {
                            (self.slot.version, self.slot.error) = (version, Some(unreadable(LOCAL, &why)));
                            return;
                        }
                    }
                }
                DocOutcome::Failed(why) => panic!("{why}"),
            }
        }
        panic!("the client and the core never agreed");
    }

    fn shown(&self) -> Value {
        Document::capture(&self.state, LOCAL, self.slot.base.as_ref()).value()
    }
}

fn here(id: &str, address: &str) -> Space {
    Space {
        id: id.into(),
        tabs: vec![Tab::new(&format!("tb{id}"), "", Node::block(&format!("p{id}"), address))],
        ..Space::default()
    }
}

#[test]
fn a_write_is_decided_in_one_place_and_only_for_a_document_that_may_be_written() {
    let base = Document::parse(&splits()).unwrap();
    let mut state = State::default();
    base.apply(&mut state, LOCAL);
    let slot = |change: fn(&mut Slot)| {
        let mut slot = Slot { base: Some(Document::parse(&splits()).unwrap()), version: 4, ..Slot::default() };
        change(&mut slot);
        slot
    };
    // Nothing changed here: nothing to do. No copy yet, or a newer one in the core: read first.
    assert_eq!(step(&slot(|_| {}), false, &state, LOCAL), Step::Nothing);
    assert_eq!(step(&Slot::default(), false, &state, LOCAL), Step::Read);
    assert_eq!(step(&slot(|slot| slot.stale = true), false, &state, LOCAL), Step::Read);
    // Something changed here: it is written.
    state.spaces.push(here("sphere", "t60"));
    let Step::Write(wanted) = step(&slot(|_| {}), false, &state, LOCAL) else { panic!("no write") };
    assert_eq!((wanted.spaces.len(), wanted.spaces[2].id.as_str()), (3, "sphere"));
    // Not before the newer copy is read, not over a document koalaty cannot read,
    // and not on a core koalaty writes no layout on. Reading goes on in each case.
    assert_eq!(step(&slot(|slot| slot.stale = true), false, &state, LOCAL), Step::Read);
    assert_eq!(step(&Slot::default(), false, &state, LOCAL), Step::Read);
    assert_eq!(step(&slot(|slot| slot.error = Some("unreadable".into())), false, &state, LOCAL), Step::Nothing);
    assert_eq!(step(&slot(|_| {}), true, &state, LOCAL), Step::Nothing);
    assert_eq!(step(&slot(|slot| slot.stale = true), true, &state, LOCAL), Step::Read);
    assert_eq!(
        step(&slot(|slot| (slot.stale, slot.error) = (true, Some("unreadable".into()))), true, &state, LOCAL),
        Step::Read
    );
    // Another machine's spaces are not this document's business.
    assert_eq!(step(&Slot { base: Some(Document::default()), ..Slot::default() }, false, &state, "box"), Step::Nothing);
}

#[tokio::test]
async fn a_read_only_client_shows_the_layout_and_writes_none() {
    let (fake, core) = connected().await;
    fake.put("", DOC, splits());
    let mut client = Client { read_only: true, ..Client::default() };
    client.sync(&core).await;
    assert_eq!(client.shown(), splits());
    client.state.spaces.push(here("sphere", "t60"));
    client.state.space_mut(DEMO).unwrap().name = "renamed here".into();
    client.sync(&core).await;
    // What the app writes meanwhile still arrives.
    let mut theirs = splits();
    theirs["spaces"][1]["name"] = json!("renamed in the app");
    fake.put("", DOC, theirs.clone());
    client.slot.stale = true;
    client.sync(&core).await;
    assert_eq!(client.state.spaces[1].name, "renamed in the app");
    assert_eq!((fake.count("doc.set"), fake.doc("", DOC)), (0, (theirs, 2)));
}

#[tokio::test]
async fn read_only_is_decided_for_each_machine_by_the_core_there() {
    // This machine's core is known. One other machine runs a newer series, one an older release, one says nothing.
    let (fake, core) = connected().await;
    let machines = json!({"machines": [
        {"name": "next", "state": "connected", "version": "0.2.1"},
        {"name": "box", "state": "connected", "version": "0.1.20"},
        {"name": "quiet", "state": "connected", "version": ""}]});
    fake.state().answers.insert("machine.list".into(), Ok(machines.clone()));
    assert_eq!(read_only(&core, LOCAL).await, None);
    let why = read_only(&core, "next").await.unwrap();
    assert!(why.contains("herdr-core 0.2.1 on next is newer") && why.contains("read-only"), "{why}");
    assert_eq!(
        (read_only(&core, "box").await, read_only(&core, "quiet").await, read_only(&core, "unknown").await),
        (None, None, None)
    );
    // The commands write the machine they may and leave the other alone.
    let add = |_: &Document| Document { spaces: vec![space("spnew", "t50")], ..Document::default() };
    assert!(write_spaces(&core, "next", add).await.unwrap_err().to_string().contains("on next is newer"));
    write_spaces(&core, "box", add).await.unwrap();
    assert_eq!((fake.doc("next", DOC).1, fake.doc("box", DOC).1), (0, 1));
    // A newer series here does not stop a write to a machine whose core is known.
    let newer = Fake::start();
    newer.state().hello = fake::hello("0.2.0");
    newer.state().answers.insert("machine.list".into(), Ok(machines));
    let (core, _inbox) = Core::connect_to(&newer.path).await.unwrap();
    assert!(read_only(&core, LOCAL).await.is_some() && read_only(&core, "next").await.is_some());
    write_spaces(&core, "box", add).await.unwrap();
    assert_eq!((newer.doc("", DOC).1, newer.doc("box", DOC).1), (0, 1));
}

#[test]
fn a_terminal_placed_where_the_app_closed_meanwhile_is_found() {
    let base = Document::parse(&splits()).unwrap();
    // Here: a new tab in the notes, a new pane in the first tab, and a new space.
    let mut state = State::default();
    base.apply(&mut state, LOCAL);
    state.space_mut("sp22222222222222222222222222222222").unwrap().tabs.push(Tab::new(
        "tbours",
        "",
        Node::block("pours", "t90"),
    ));
    assert!(state.space_mut(DEMO).unwrap().tabs[0].layout.split(
        P1,
        Direction::Right,
        Node::block("pours2", "t91"),
        "s"
    ));
    state.spaces.push(here("sphere", "t92"));
    let ours = Document::capture(&state, LOCAL, Some(&base));
    // The app closed the notes: the terminal of the new tab there has no pane left. The others have.
    let mut theirs = base.clone();
    theirs.spaces.remove(1);
    assert_eq!(orphaned(&base, &ours, &shared::merge(&base, &ours, &theirs)), ["t90"]);
    // The app closed the first tab instead.
    let mut theirs = base.clone();
    theirs.spaces[0].tabs.remove(0);
    assert_eq!(orphaned(&base, &ours, &shared::merge(&base, &ours, &theirs)), ["t91"]);
    // Nothing was closed, or nothing was placed here: no terminal is touched.
    assert!(orphaned(&base, &ours, &shared::merge(&base, &ours, &base)).is_empty());
    let mut theirs = base.clone();
    theirs.spaces.clear();
    assert!(orphaned(&base, &base, &theirs).is_empty());
}

#[tokio::test]
async fn a_round_reads_writes_or_reports_who_wrote_first() {
    let (fake, core) = connected().await;
    // Nobody wrote yet: null at version 0.
    let DocOutcome::Read(value, version) = round(&core, LOCAL, 0, None).await else { panic!("no read") };
    assert_eq!((value, version), (Value::Null, 0));
    let first = Document { spaces: vec![space("sp1", "t1")], ..Document::default() };
    let DocOutcome::Written(written, version) = round(&core, LOCAL, 0, Some(first.clone())).await else {
        panic!("no write")
    };
    assert_eq!((written, version, fake.doc("", DOC)), (first.clone(), 1, (first.value(), 1)));
    // A write with the version from before someone else wrote: the core's copy comes back and stays.
    let theirs = fake.put("", DOC, splits());
    let DocOutcome::Conflict(value, version) = round(&core, LOCAL, 1, Some(first.clone())).await else {
        panic!("no conflict")
    };
    assert_eq!((value, version), (splits(), theirs));
    assert_eq!(fake.doc("", DOC), (splits(), theirs));
    // Another machine's document is its own, asked for by the machine's name. This machine's has none.
    let DocOutcome::Written(_, 1) = round(&core, "box", 0, Some(first.clone())).await else { panic!("no write") };
    assert_eq!(fake.doc("box", DOC).0, first.value());
    let on: Vec<Value> = fake
        .state()
        .calls
        .iter()
        .filter(|(_, method, _)| method.starts_with("doc."))
        .map(|(_, _, params)| params["on"].clone())
        .collect();
    assert_eq!(on.last(), Some(&json!("box")));
    assert!(on[..on.len() - 1].iter().all(Value::is_null));
    // A failure is told, and a reply without a version is one.
    fake.state().answers.insert("doc.get".into(), Err(fake::error("unavailable", "box is connecting")));
    let DocOutcome::Failed(why) = round(&core, "box", 0, None).await else { panic!("no failure") };
    assert_eq!(why, "box is connecting");
    fake.state().answers.insert("doc.get".into(), Ok(json!({"value": {}})));
    let DocOutcome::Failed(why) = round(&core, LOCAL, 0, None).await else { panic!("no failure") };
    assert_eq!(why, "the layout document has no version");
    fake.state().answers.insert("doc.set".into(), Ok(json!({})));
    assert!(
        matches!(round(&core, LOCAL, 0, Some(first.clone())).await, DocOutcome::Failed(why) if why == "the layout write gave no version")
    );
    fake.state().answers.insert("doc.set".into(), Err(fake::error("needs_update", "box needs a newer core")));
    assert!(
        matches!(round(&core, LOCAL, 0, Some(first)).await, DocOutcome::Failed(why) if why == "box needs a newer core")
    );
}

#[tokio::test]
async fn spaces_are_added_around_another_writer() {
    let (fake, core) = connected().await;
    fake.put("", DOC, splits());
    let add = |existing: &Document| {
        let mut wanted = existing.clone();
        if !wanted.spaces.iter().any(|known| known.id == "spnew") {
            wanted.spaces.push(space("spnew", "t50"));
        }
        wanted
    };
    // The app writes between the read and the write: the change is made again on what it wrote.
    let mut renamed = splits();
    renamed["spaces"][1]["name"] = json!("renamed in the app");
    let theirs = renamed.clone();
    fake.state().before_set = Some(Box::new(move |docs| {
        docs.insert((String::new(), DOC.to_string()), (theirs.clone(), 7));
    }));
    let written = write_spaces(&core, LOCAL, add).await.unwrap();
    let (held, version) = fake.doc("", DOC);
    assert_eq!((written.value(), version), (held.clone(), 8));
    assert_eq!(
        (held["spaces"][1]["name"].as_str(), held["spaces"][2]["id"].as_str()),
        (Some("renamed in the app"), Some("spnew"))
    );
    assert_eq!(fake.count("doc.set"), 2);
    // Nothing to add: nothing is written.
    write_spaces(&core, LOCAL, add).await.unwrap();
    assert_eq!((fake.count("doc.set"), fake.doc("", DOC).1), (2, 8));
    // A document that changes under every write is given up on, as it was.
    fake.state().answers.insert("doc.set".into(), Err(fake::error("conflict", "someone wrote first")));
    let why = write_spaces(&core, LOCAL, |existing| Document { spaces: Vec::new(), ..existing.clone() })
        .await
        .unwrap_err()
        .to_string();
    assert_eq!(
        (why.as_str(), fake.count("doc.set"), fake.doc("", DOC).0),
        ("the layout document of this machine keeps changing", 7, held)
    );
}

#[tokio::test]
async fn a_document_koalaty_cannot_read_is_never_written() {
    let (fake, core) = connected().await;
    let unreadable = [
        json!({"version": 2, "spaces": []}),
        json!({"spaces": [{"id": "s", "tabs": [{"id": "t", "root": {"id": "t", "type": "grid", "children": []}}]}]}),
        json!({"spaces": {"s": {}}}),
        json!([{"id": "s"}]),
        json!("spaces"),
    ];
    for value in unreadable {
        let version = fake.put("", DOC, value.clone());
        // The commands that add a space or a tab refuse, and say what is wrong.
        let why =
            write_spaces(&core, LOCAL, |_| Document { spaces: vec![space("spnew", "t50")], ..Document::default() })
                .await
                .unwrap_err()
                .to_string();
        assert!(
            why.starts_with("the layout of this machine has a shape koalaty cannot read (")
                && why.ends_with("It is left as it is"),
            "{why}"
        );
        // A client that starts on it shows nothing of it and writes nothing, whatever is done there.
        let mut client = Client::default();
        client.sync(&core).await;
        assert!(client.slot.error.is_some() && client.slot.base.is_none() && client.state.spaces.is_empty());
        client.state.spaces.push(Space {
            id: "sphere".into(),
            tabs: vec![Tab::new("tbhere", "", Node::block("phere", "t60"))],
            ..Space::default()
        });
        client.sync(&core).await;
        // A client that read an older document it knew, and changed it, stops when the new one arrives.
        let mut client = Client::at(Document::default(), version - 1);
        client.state.spaces.push(Space {
            id: "sphere".into(),
            tabs: vec![Tab::new("tbhere", "", Node::block("phere", "t60"))],
            ..Space::default()
        });
        client.sync(&core).await;
        assert!(client.slot.error.as_deref().unwrap().contains("cannot read"));
        client.sync(&core).await;
        assert_eq!(fake.doc("", DOC), (value, version));
    }
    // The only writes that reached the core are the ones that were refused for their version.
    let sets: Vec<u64> = fake
        .state()
        .calls
        .iter()
        .filter(|(_, method, _)| method == "doc.set")
        .map(|(_, _, params)| params["version"].as_u64().unwrap())
        .collect();
    assert_eq!(sets, [0, 1, 2, 3, 4]);
    // Once the app wrote a document koalaty reads again, the change made meanwhile goes in.
    fake.put("", DOC, splits());
    let mut client = Client::at(Document::default(), 1);
    client.state.spaces.push(Space {
        id: "sphere".into(),
        tabs: vec![Tab::new("tbhere", "", Node::block("phere", "t60"))],
        ..Space::default()
    });
    client.sync(&core).await;
    let held = fake.doc("", DOC).0;
    assert_eq!(
        (held["spaces"].as_array().unwrap().len(), held["spaces"][2]["id"].as_str(), client.slot.error),
        (3, Some("sphere"), None)
    );
}

#[tokio::test]
async fn a_core_of_an_unknown_series_gets_no_layout_written() {
    let fake = Fake::start();
    fake.state().hello = fake::hello("0.2.0");
    fake.put("", DOC, splits());
    let (core, _inbox) = Core::connect_to(&fake.path).await.unwrap();
    let why = write_spaces(&core, LOCAL, |_| Document::default()).await.unwrap_err().to_string();
    assert!(why.contains("herdr-core 0.2.0 is newer") && why.contains("read-only"), "{why}");
    assert_eq!((fake.count("doc.set"), fake.count("doc.get"), fake.doc("", DOC)), (0, 0, (splits(), 1)));
    // The TUI's side of it.
    let mut client = Client { read_only: core.hello.read_only.is_some(), ..Client::default() };
    client.sync(&core).await;
    client.state.spaces.push(here("sphere", "t60"));
    client.sync(&core).await;
    assert_eq!((fake.count("doc.set"), client.state.spaces.len()), (0, 3));
    // Reading still works: the layouts are shown.
    assert!(matches!(round(&core, LOCAL, 0, None).await, DocOutcome::Read(value, 1) if value == splits()));
}

#[tokio::test]
async fn the_app_wrote_first_and_koalaty_merges_before_it_writes() {
    let (fake, core) = connected().await;
    fake.put("", DOC, splits());
    let mut client = Client::default();
    client.sync(&core).await;
    // Reading a document and showing it writes nothing.
    assert_eq!((client.shown(), fake.count("doc.set")), (splits(), 0));
    // Here: a split in the first tab. In the app, written first: the second tab renamed, a key of its own added.
    assert!(client.state.space_mut(DEMO).unwrap().tabs[0].layout.split(
        P1,
        Direction::Down,
        Node::block("pours", "t90"),
        "sours"
    ));
    let mut theirs = splits();
    theirs["spaces"][0]["tabs"][1]["name"] = json!("renamed in the app");
    theirs["spaces"][0]["tabs"][1]["floating"] = json!([{"pane": "q"}]);
    fake.put("", DOC, theirs.clone());
    client.sync(&core).await;
    // One write was refused, the document was read again, and one write with both changes went in.
    let (held, version) = fake.doc("", DOC);
    assert_eq!((fake.count("doc.set"), version, client.slot.version), (2, 3, 3));
    assert_eq!(held["spaces"][0]["tabs"][1], theirs["spaces"][0]["tabs"][1]);
    assert_eq!(
        held["spaces"][0]["tabs"][0]["root"]["children"][0]["children"][1]["content"],
        json!({"terminal": "t90"})
    );
    assert_eq!(client.shown(), held);
    // Nothing changed since: nothing more is written.
    client.sync(&core).await;
    assert_eq!(fake.count("doc.set"), 2);
}

#[tokio::test]
async fn both_changed_the_splits_of_one_tab_and_the_apps_layout_is_kept() {
    let (fake, core) = connected().await;
    fake.put("", DOC, splits());
    let mut client = Client::default();
    client.sync(&core).await;
    // Here: p2 closed and a new pane beside p1. In the app: p1 closed.
    let layout = &mut client.state.space_mut(DEMO).unwrap().tabs[0].layout;
    layout.remove(P2);
    assert!(layout.split(P1, Direction::Right, Node::block("pours", "t90"), "sours"));
    let mut theirs = Document::parse(&splits()).unwrap();
    theirs.spaces[0].tabs[0].root.remove(P1);
    fake.put("", DOC, theirs.value());
    client.sync(&core).await;
    let held = Document::parse(&fake.doc("", DOC).0).unwrap();
    // Their layout, the pane closed here stays closed, and the new pane is added to it.
    let terminals: Vec<&str> =
        held.spaces[0].tabs[0].root.terminals().into_iter().map(|(_, address)| address).collect();
    assert_eq!(terminals, ["t3", "t4", "t90"]);
    assert_eq!(client.shown(), held.value());
}

#[tokio::test]
async fn the_same_change_in_both_leaves_nothing_to_write() {
    let (fake, core) = connected().await;
    fake.put("", DOC, splits());
    let mut client = Client::default();
    client.sync(&core).await;
    // Both clients give the same labelled terminal a pane. The app's write is first.
    let mut app = State::default();
    Document::parse(&splits()).unwrap().apply(&mut app, LOCAL);
    for state in [&mut app, &mut client.state] {
        assert!(adopt(state, "t20", DEMO, Some(SECOND), "/x"));
        assert!(adopt(state, "t21", DEMO, None, "/x"));
    }
    let theirs = Document::capture(&app, LOCAL, None).value();
    fake.put("", DOC, theirs.clone());
    client.sync(&core).await;
    // Koalaty's write was refused, and after the merge there was nothing left to write.
    assert_eq!((fake.count("doc.set"), fake.doc("", DOC)), (1, (theirs.clone(), 2)));
    assert_eq!(client.shown(), theirs);
    // The app closed a tab and nothing changed here: it is closed here too, without a write.
    let mut closed = Document::parse(&theirs).unwrap();
    closed.spaces[0].tabs.retain(|tab| tab.id != AGENTS);
    fake.put("", DOC, closed.value());
    client.slot.stale = true;
    client.sync(&core).await;
    assert_eq!((fake.count("doc.set"), client.shown()), (1, closed.value()));
}
