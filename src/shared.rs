//! The Herdr app's layout document. Each machine's core holds one,
//! `herdr-app`, with the spaces, tabs and splits on that machine:
//! `{"spaces":[{"id","name","folder","tabs":[{"id","name","root":Node}]}]}`.
//! Koalaty and the app both write it, so a space, tab or split made in one
//! shows in the other. This maps it to and from the state, and merges what
//! two writers changed. The format is the app's: `crate::compat` names the
//! app version it matches, and `docs/src/integrations.md` says what is shared.
//!
//! What keeps the app's document safe:
//! - Every level keeps the keys koalaty does not read and writes them back:
//!   the document, a space, koalaty's own key, a tab, a node and what a block shows.
//! - A document koalaty cannot read gives no `Document`, so there is nothing
//!   to capture against and nothing is written.

use crate::state::{Direction, LOCAL, Node, Space, State, Tab, local, qualify};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const DOC: &str = "herdr-app";
/// The labels that say which space and tab a terminal is in. A live
/// terminal that carries them and is in no pane gets one.
pub const SPACE_LABEL: &str = "herdr.space";
pub const TAB_LABEL: &str = "herdr.tab";
/// The last turn a person looked at. A terminal a client starts gets 0.
pub const SEEN_LABEL: &str = "herdr.seen";
/// Present and not empty: the agent is pinned on every client.
pub const PINNED_LABEL: &str = "herdr.pinned";
/// The app sets it on a terminal it is still starting, to the id of the
/// pane it will put it in (after v0.1.21). Such a terminal gets more time
/// before koalaty gives it a pane of its own.
pub const LAUNCH_LABEL: &str = "herdr.launch";

/// One machine's document. Ids and terminal addresses are that machine's own, without its name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Document {
    #[serde(default)]
    pub spaces: Vec<SharedSpace>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SharedSpace {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub tabs: Vec<SharedTab>,
    /// What koalaty knows about the space. The app keeps fields it does not read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub koalaty: Option<Extras>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Extras {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub command: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub nvim: bool,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// Keys an earlier koalaty wrote under `koalaty`. They are dropped on the next write.
const RETIRED: [&str; 4] = ["project", "branch", "base", "worktree"];

#[derive(Clone, Debug, PartialEq)]
pub struct SharedTab {
    pub id: String,
    pub name: String,
    pub root: Node,
    pub rest: Map<String, Value>,
}

impl Serialize for SharedTab {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut out = self.rest.clone();
        out.insert("id".into(), Value::String(self.id.clone()));
        out.insert("name".into(), Value::String(self.name.clone()));
        out.insert("root".into(), self.root.to_value());
        out.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SharedTab {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let mut rest = Map::<String, Value>::deserialize(deserializer)?;
        let mut text = |key: &str| match rest.remove(key) {
            Some(Value::String(text)) => Ok(text),
            None => Ok(String::new()),
            Some(_) => Err(D::Error::custom(format!("a tab's {key} is not text"))),
        };
        let (id, name) = (text("id")?, text("name")?);
        let root = match rest.remove("root") {
            Some(root) => Node::from_value(&root)
                .ok_or_else(|| D::Error::custom(format!("tab {id} has a layout koalaty cannot read")))?,
            None => Node::container("", crate::state::Axis::Row, Vec::new()),
        };
        Ok(SharedTab { id, name, root, rest })
    }
}

/// Renames a node's id and its terminal, all the way down.
fn map_node(node: &mut Node, map: &impl Fn(&str) -> String) {
    node.id = map(&node.id);
    if let Some(address) = node.terminal().map(map) {
        node.content["terminal"] = Value::String(address);
    }
    if let Some(Value::String(active)) = node.rest.get_mut("active") {
        *active = map(active);
    }
    for child in &mut node.children {
        map_node(child, map);
    }
}

impl SharedSpace {
    /// A space as its machine's document holds it.
    pub fn of(space: &Space) -> SharedSpace {
        let machine = space.machine.as_str();
        let map = |id: &str| local(id, machine).to_string();
        let tabs = space.tabs.iter().map(|tab| {
            let mut root = tab.layout.clone();
            map_node(&mut root, &map);
            SharedTab { id: map(&tab.id), name: tab.name.clone(), root, rest: tab.rest.clone() }
        });
        let mut rest = space.rest.clone();
        let unknown = match rest.remove("\u{0}koalaty") {
            Some(Value::Object(unknown)) => unknown,
            _ => Map::new(),
        };
        let extras = Extras { command: space.command.clone(), nvim: space.nvim, rest: unknown };
        // Only a space koalaty knows something about carries its key.
        let koalaty = Some(extras).filter(|extras| *extras != Extras::default());
        SharedSpace {
            id: map(&space.id),
            name: space.name.clone(),
            folder: space.path.clone(),
            tabs: tabs.collect(),
            koalaty,
            rest,
        }
    }

    /// The space as the state holds it, on `machine`. `old` is the space it
    /// replaces: what this client focused and zoomed there stays.
    fn into_space(self, machine: &str, old: Option<&Space>) -> Space {
        let map = |id: &str| qualify(id, machine);
        let shown = old.and_then(Space::tab).map(|tab| tab.id.clone());
        let tabs: Vec<Tab> = self
            .tabs
            .into_iter()
            .map(|shared| {
                let mut layout = shared.root;
                map_node(&mut layout, &map);
                let id = map(&shared.id);
                let before = old.and_then(|space| space.tabs.iter().find(|tab| tab.id == id));
                let (focus, zoom) = before.map_or((String::new(), false), |tab| (tab.focus.clone(), tab.zoom));
                let mut tab = Tab { id, name: shared.name, layout, focus, zoom, rest: shared.rest };
                tab.settle();
                tab
            })
            .collect();
        let at = shown.and_then(|id| tabs.iter().position(|tab| tab.id == id));
        let active_tab =
            at.unwrap_or_else(|| old.map_or(0, |space| space.active_tab).min(tabs.len().saturating_sub(1)));
        let mut rest = self.rest;
        let mut extras = self.koalaty.unwrap_or_default();
        extras.rest.retain(|key, _| !RETIRED.contains(&key.as_str()));
        if !extras.rest.is_empty() {
            rest.insert("\u{0}koalaty".into(), Value::Object(extras.rest));
        }
        Space {
            id: map(&self.id),
            name: self.name,
            machine: machine.to_string(),
            path: self.folder,
            command: extras.command,
            nvim: extras.nvim,
            tabs,
            active_tab,
            rest,
        }
    }
}

impl Document {
    /// Reads a document's value. None for one koalaty cannot read: it is then left alone.
    pub fn read(value: &Value) -> Option<Document> {
        Document::parse(value).ok()
    }

    /// Reads a document's value, or says why koalaty cannot. A document
    /// nobody wrote yet is null and reads as an empty one.
    pub fn parse(value: &Value) -> Result<Document, String> {
        if value.is_null() {
            return Ok(Document::default());
        }
        let Some(fields) = value.as_object() else { return Err("it is not an object".into()) };
        // The app's document carries no version. One that does is of a format made after this koalaty.
        if let Some(version) = fields.get("version") {
            return Err(format!(
                "it names a format version, {version}, and this koalaty knows the document without one"
            ));
        }
        let document: Document = serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
        // The state finds a space by its id. One without would be dropped, and then written away.
        if document.spaces.iter().any(|space| space.id.is_empty()) {
            return Err("a space has no id".into());
        }
        Ok(document)
    }

    pub fn value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }

    /// What the state says a machine's document should be: its spaces that
    /// have a tab. `base` is the document as last read, for what koalaty does not read.
    pub fn capture(state: &State, machine: &str, base: Option<&Document>) -> Document {
        let open = state.spaces.iter().filter(|space| space.machine == machine && !space.parked());
        Document {
            spaces: open.map(SharedSpace::of).collect(),
            rest: base.map(|doc| doc.rest.clone()).unwrap_or_default(),
        }
    }

    /// Makes the state's spaces of `machine` those of this document, in the
    /// document's order: they take the places the machine's open spaces had,
    /// and more of them go last. A space keeps this client's focus, zoom and
    /// shown tab. A space that is no longer in the document is gone. Returns the ids of the spaces that went.
    pub fn apply(&self, state: &mut State, machine: &str) -> Vec<String> {
        let ids: Vec<String> = self.spaces.iter().map(|space| qualify(&space.id, machine)).collect();
        let mut gone = Vec::new();
        state.spaces.retain_mut(|space| {
            if space.machine != machine || ids.contains(&space.id) {
                return true;
            }
            gone.push(space.id.clone());
            false
        });
        // The document's order among this machine's open spaces, in the places they hold now.
        let mut places: Vec<usize> = (0..state.spaces.len()).filter(|i| ids.contains(&state.spaces[*i].id)).collect();
        places.reverse();
        let mut old: Vec<Space> = Vec::new();
        for at in &places {
            old.push(std::mem::take(&mut state.spaces[*at]));
        }
        places.reverse();
        let mut places = places.into_iter();
        for shared in self.spaces.clone() {
            let id = qualify(&shared.id, machine);
            let space = shared.into_space(machine, old.iter().find(|space| space.id == id));
            match places.next() {
                Some(at) => state.spaces[at] = space,
                None => state.spaces.push(space),
            }
        }
        // Places that stayed empty go, and so does a space without tabs: nothing shows it.
        let before: Vec<String> = state.spaces.iter().map(|space| space.id.clone()).collect();
        state.spaces.retain(|space| !space.id.is_empty() && (space.machine != machine || !space.parked()));
        gone.extend(before.into_iter().filter(|id| !id.is_empty() && state.space(id).is_none()));
        gone
    }

    /// Every terminal the document places, with the space and tab it is in.
    pub fn placed(&self) -> Vec<(&str, &str, &str)> {
        let tabs = self.spaces.iter().flat_map(|space| space.tabs.iter().map(move |tab| (space, tab)));
        tabs.flat_map(|(space, tab)| {
            tab.root.terminals().into_iter().map(move |(_, address)| (address, space.id.as_str(), tab.id.as_str()))
        })
        .collect()
    }
}

/// `ours` when we changed it since `base`, else `theirs`.
fn pick<T: PartialEq + Clone>(base: Option<&T>, ours: &T, theirs: &T) -> T {
    if base.is_some_and(|base| base == ours) { theirs.clone() } else { ours.clone() }
}

/// Merges two lists of things with ids, both changed from `base`. The
/// order is theirs. What we added goes after the thing it followed with us.
/// What one side removed and the other left alone is gone.
fn merge_list<T: Clone + PartialEq>(
    base: &[T],
    ours: &[T],
    theirs: &[T],
    id: impl Fn(&T) -> &str,
    merge: impl Fn(Option<&T>, &T, &T) -> T,
) -> Vec<T> {
    let find = |list: &[T], wanted: &str| list.iter().find(|item| id(item) == wanted).cloned();
    let mut out: Vec<T> = Vec::new();
    for their in theirs {
        let old = find(base, id(their));
        match (find(ours, id(their)), &old) {
            (Some(our), _) => out.push(merge(old.as_ref(), &our, their)),
            // We removed it. A change of theirs since then brings it back.
            (None, Some(old)) if old == their => {}
            (None, _) => out.push(their.clone()),
        }
    }
    for (at, our) in ours.iter().enumerate() {
        if find(theirs, id(our)).is_some() || find(base, id(our)).is_some() {
            continue;
        }
        let before = ours[..at].iter().rev().find_map(|earlier| out.iter().position(|item| id(item) == id(earlier)));
        out.insert(before.map_or(out.len(), |place| place + 1), our.clone());
    }
    out
}

/// A tab's layout when both sides changed it: theirs, without the panes we
/// closed, and with the panes we added at the end of its row.
fn merge_root(base: &Node, ours: &Node, theirs: &Node) -> Node {
    let ids = |node: &Node| node.blocks().into_iter().map(|block| block.id.clone()).collect::<Vec<_>>();
    let (was, mine, mut out) = (ids(base), ids(ours), theirs.clone());
    for closed in was.iter().filter(|id| !mine.contains(id)) {
        out.remove(closed);
    }
    for block in ours.blocks().into_iter().filter(|block| !was.contains(&block.id)) {
        let placed = out
            .blocks()
            .into_iter()
            .any(|known| known.id == block.id || (block.terminal().is_some() && known.terminal() == block.terminal()));
        if placed {
            continue;
        }
        let mut added = block.clone();
        added.weight = None;
        match out.blocks().last().map(|last| last.id.clone()) {
            Some(last) => {
                out.split(&last, Direction::Right, added, &format!("{}:merged", block.id));
            }
            None => out.children.push(added),
        }
    }
    out
}

fn merge_tab(base: Option<&SharedTab>, ours: &SharedTab, theirs: &SharedTab) -> SharedTab {
    let root = match base {
        Some(base) if base.root == ours.root => theirs.root.clone(),
        Some(base) if base.root == theirs.root => ours.root.clone(),
        Some(base) => merge_root(&base.root, &ours.root, &theirs.root),
        None => theirs.root.clone(),
    };
    SharedTab {
        id: theirs.id.clone(),
        name: pick(base.map(|b| &b.name), &ours.name, &theirs.name),
        root,
        rest: pick(base.map(|b| &b.rest), &ours.rest, &theirs.rest),
    }
}

fn merge_space(base: Option<&SharedSpace>, ours: &SharedSpace, theirs: &SharedSpace) -> SharedSpace {
    let none = Vec::new();
    let tabs = merge_list(base.map_or(&none, |b| &b.tabs), &ours.tabs, &theirs.tabs, |tab| tab.id.as_str(), merge_tab);
    SharedSpace {
        id: theirs.id.clone(),
        name: pick(base.map(|b| &b.name), &ours.name, &theirs.name),
        folder: pick(base.map(|b| &b.folder), &ours.folder, &theirs.folder),
        tabs,
        koalaty: pick(base.map(|b| &b.koalaty), &ours.koalaty, &theirs.koalaty),
        rest: pick(base.map(|b| &b.rest), &ours.rest, &theirs.rest),
    }
}

/// The document after both writers' changes. `base` is the document both
/// started from, `ours` what the state says now, `theirs` what the core
/// holds now. What one side changed stays. Where both changed the splits
/// of one tab, theirs stay: they are written already, and our new panes
/// go into them. Where both gave one thing a name, ours is the later one.
/// A space or tab they closed is closed, also when we changed it meanwhile.
pub fn merge(base: &Document, ours: &Document, theirs: &Document) -> Document {
    let mut spaces = merge_list(&base.spaces, &ours.spaces, &theirs.spaces, |space| space.id.as_str(), merge_space);
    // A space or tab one side emptied while the other left it alone holds nothing to show.
    for space in &mut spaces {
        let theirs = theirs.spaces.iter().find(|their| their.id == space.id);
        space.tabs.retain(|tab| !tab.root.blocks().is_empty() || theirs.is_some_and(|their| their.tabs.contains(tab)));
    }
    spaces.retain(|space| !space.tabs.is_empty() || theirs.spaces.contains(space));
    Document { spaces, rest: theirs.rest.clone() }
}

/// An id for a pane, tab or column that adoption makes. It comes from the
/// terminal's address, so every client that adopts the terminal writes the same document.
fn adoption_id(state: &State, prefix: &str, address: &str) -> String {
    let machine = crate::state::machine_of(address);
    let base = qualify(&format!("adopt:{prefix}:{}", local(address, machine)), machine);
    let taken = |id: &str| {
        state.space(id).is_some()
            || state.spaces.iter().flat_map(|s| &s.tabs).any(|tab| tab.id == id || tab.layout.contains(id))
    };
    let (mut id, mut suffix) = (base.clone(), 1);
    while taken(&id) {
        id = format!("{base}:{suffix}");
        suffix += 1;
    }
    id
}

/// Gives a live terminal that is in no pane one, in the space and tab its
/// labels name, as the Herdr app does: beside the last pane of that tab, as
/// a new tab at the end of that space, or as a new space in `folder`.
/// `space` and `tab` carry the machine. Returns whether a pane was made.
pub fn adopt(state: &mut State, address: &str, space: &str, tab: Option<&str>, folder: &str) -> bool {
    if state.pane_of(address).is_some() {
        return false;
    }
    let pane = Node::block(&adoption_id(state, "p", address), address);
    let tab_id = tab.map(String::from).unwrap_or_else(|| adoption_id(state, "tb", address));
    let machine = crate::state::machine_of(address).to_string();
    let Some(at) = state.spaces.iter().position(|known| known.id == space) else {
        state.spaces.push(Space {
            id: space.to_string(),
            machine,
            path: folder.to_string(),
            tabs: vec![Tab::new(&tab_id, "", pane)],
            ..Space::default()
        });
        return true;
    };
    let column = adoption_id(state, "s", address);
    let found = &mut state.spaces[at];
    match found.tabs.iter_mut().find(|known| known.id == tab_id) {
        // Beside the last pane of the tab, shown or not, as the app does.
        Some(known) => {
            match known.layout.blocks().into_iter().rfind(|block| block.is_pane()).map(|last| last.id.clone()) {
                Some(last) => known.layout.split(&last, Direction::Right, pane, &column),
                None => {
                    known.layout.children.push(pane);
                    known.settle();
                    true
                }
            }
        }
        None => {
            found.tabs.push(Tab::new(&tab_id, "", pane));
            true
        }
    }
}

/// The machine name the core takes for `on`. None for this machine.
pub fn on(machine: &str) -> Option<&str> {
    Some(machine).filter(|m| *m != LOCAL)
}

#[cfg(test)]
mod fixture_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A document the Herdr app wrote, with fields koalaty does not read.
    fn app_document() -> Value {
        json!({"spaces": [
            {"id": "sp1", "name": "", "folder": "/w/app", "color": "teal", "tabs": [
                {"id": "tb1", "name": "agents", "floating": [{"pane": 1}], "root": {"id": "tb1", "type": "row", "children": [
                    {"id": "p1", "type": "block", "content": {"terminal": "t1"}, "size": {"weight": 0.5}},
                    {"id": "s1", "type": "column", "size": {"weight": 0.5}, "children": [
                        {"id": "p2", "type": "block", "content": {"terminal": "t2"}},
                        {"id": "p3", "type": "block", "content": {"terminal": "t3"}, "title": "logs"}]}]}},
                {"id": "tb2", "name": "", "root": {"id": "tb2", "type": "row", "children": [
                    {"id": "p4", "type": "block", "content": {"terminal": "t4"}}]}}]},
            {"id": "sp2", "name": "notes", "folder": "/n", "koalaty": {"command": "claude", "later": 1},
             "tabs": [{"id": "tb3", "name": "", "root": {"id": "tb3", "type": "row", "children": [
                    {"id": "p5", "type": "block", "content": {"terminal": "t5"}}]}}]}]})
    }

    fn state_of(value: &Value, machine: &str) -> State {
        let mut state = State::default();
        Document::read(value).unwrap().apply(&mut state, machine);
        state
    }

    #[test]
    fn a_document_reads_into_the_state_and_writes_back_the_same() {
        let value = app_document();
        let doc = Document::read(&value).unwrap();
        assert_eq!(doc.value(), value);
        for machine in [LOCAL, "box"] {
            let state = state_of(&value, machine);
            assert_eq!(Document::capture(&state, machine, Some(&doc)).value(), value, "{machine:?}");
        }
        let state = state_of(&value, "box");
        let space = &state.spaces[0];
        assert_eq!((space.id.as_str(), space.machine.as_str(), space.path.as_str()), ("box/sp1", "box", "/w/app"));
        assert_eq!(
            space.tabs[0].layout.terminals(),
            [("box/p1", "box/t1"), ("box/p2", "box/t2"), ("box/p3", "box/t3")]
        );
        assert_eq!((space.tabs[0].focus.as_str(), space.local_id()), ("box/p1", "sp1"));
        let made = &state.spaces[1];
        assert_eq!((made.command.as_str(), made.nvim, made.name.as_str()), ("claude", false, "notes"));
        // What an earlier koalaty wrote about projects and branches is dropped on the next write.
        let mut older = value.clone();
        older["spaces"][1]["koalaty"]["project"] = json!("demo");
        older["spaces"][1]["koalaty"]["worktree"] = json!(true);
        older["spaces"][1]["koalaty"]["branch"] = json!("feat");
        assert_eq!(Document::capture(&state_of(&older, LOCAL), LOCAL, Some(&doc)).value(), value);
        // The other machine's spaces are not this document's.
        assert!(Document::capture(&state, LOCAL, None).spaces.is_empty());
        assert_eq!(Document::read(&Value::Null), Some(Document::default()));
        assert_eq!(Document::read(&json!({"spaces": 3})), None);
        assert_eq!(
            Document::read(&json!({"spaces": [{"id": "s", "tabs": [{"id": "t", "root": {"type": "grid"}}]}]})),
            None
        );
    }

    #[test]
    fn a_space_made_here_is_written_the_way_the_app_writes_one() {
        let mut state = State::default();
        let tab = Tab::new("tbx", "", Node::block("px", "t9"));
        state.spaces.push(Space {
            id: "spx".into(),
            path: "/w".into(),
            command: "claude".into(),
            tabs: vec![tab],
            ..Space::default()
        });
        // A space without tabs is not written, and one koalaty knows nothing about has no key of koalaty's.
        state.spaces.push(Space { id: "bare".into(), path: "/p".into(), ..Space::default() });
        let plain = Tab::new("tby", "", Node::block("py", "t8"));
        state.spaces.push(Space {
            id: "box/spy".into(),
            machine: "box".into(),
            path: "/y".into(),
            tabs: vec![plain],
            ..Space::default()
        });
        assert_eq!(Document::capture(&state, "box", None).value()["spaces"][0].get("koalaty"), None);
        let written = Document::capture(&state, LOCAL, None).value();
        assert_eq!(
            written,
            json!({"spaces": [{"id": "spx", "name": "", "folder": "/w", "koalaty": {"command": "claude"},
            "tabs": [{"id": "tbx", "name": "", "root": {"id": "tbx", "type": "row", "children": [
                {"id": "px", "type": "block", "content": {"terminal": "t9"}}]}}]}]})
        );
    }

    #[test]
    fn applying_a_document_keeps_this_clients_view_and_parks_what_closed() {
        let value = app_document();
        let mut state = state_of(&value, LOCAL);
        state.spaces.insert(1, Space { id: "box/other".into(), machine: "box".into(), ..Space::default() });
        let space = state.space_mut("sp1").unwrap();
        space.active_tab = 1;
        space.tabs[0].focus = "p3".into();
        space.tabs[0].zoom = true;
        // The app moved the second space first, closed pane p3 and the tab tb2, and closed nothing else.
        let mut theirs = Document::read(&value).unwrap();
        theirs.spaces.swap(0, 1);
        theirs.spaces[1].tabs.truncate(1);
        theirs.spaces[1].tabs[0].root.remove("p3");
        theirs
            .spaces
            .insert(0, SharedSpace { id: "new".into(), tabs: theirs.spaces[0].tabs.clone(), ..SharedSpace::default() });
        assert!(theirs.apply(&mut state, LOCAL).is_empty());
        // The order among this machine's spaces is the document's, around the other machine's.
        assert_eq!(state.spaces.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["new", "box/other", "sp2", "sp1"]);
        assert_eq!(Document::capture(&state, LOCAL, None).value(), theirs.value());
        theirs.spaces.remove(0);
        assert_eq!(theirs.apply(&mut state, LOCAL), ["new"]);
        // A space without tabs is not listed.
        let mut bare = theirs.clone();
        bare.spaces.push(SharedSpace { id: "bare".into(), ..SharedSpace::default() });
        bare.apply(&mut state, LOCAL);
        assert!(state.space("bare").is_none());
        let space = state.space("sp1").unwrap();
        // The shown tab went, so the one before it shows. The focused pane went, so the first has the focus.
        assert_eq!((space.active_tab, space.tabs[0].focus.as_str(), space.tabs[0].zoom), (0, "p1", false));
        // Both spaces closed in the app: both are gone here, whoever made them.
        assert_eq!(Document::default().apply(&mut state, LOCAL), ["sp2", "sp1"]);
        assert_eq!(state.spaces.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["box/other"]);
        assert!(Document::capture(&state, LOCAL, None).spaces.is_empty());
    }

    fn doc() -> Document {
        Document::read(&app_document()).unwrap()
    }

    #[test]
    fn a_merge_keeps_what_each_writer_changed() {
        let base = doc();
        // Nothing of ours changed: theirs is the answer, whatever it is.
        let mut theirs = base.clone();
        theirs.spaces[0].name = "renamed".into();
        theirs.spaces[0].tabs.remove(1);
        theirs.spaces.remove(1);
        assert_eq!(merge(&base, &base, &theirs), theirs);
        // Nothing of theirs changed: ours is.
        assert_eq!(merge(&base, &theirs, &base), theirs);
        // We split a pane in the first tab, added a tab and renamed the second space.
        // They renamed the first tab, closed the second and added a space.
        let mut ours = base.clone();
        ours.spaces[0].tabs[0].root.split("p1", Direction::Down, Node::block("p9", "t9"), "s9");
        ours.spaces[0].tabs.push(SharedTab {
            id: "tb9".into(),
            name: "new".into(),
            root: Node::container("tb9", crate::state::Axis::Row, vec![Node::block("p8", "t8")]),
            rest: Map::new(),
        });
        ours.spaces[1].name = "mine".into();
        let mut theirs = base.clone();
        theirs.spaces[0].tabs[0].name = "theirs".into();
        theirs.spaces[0].tabs.remove(1);
        theirs.spaces.insert(0, SharedSpace { id: "sp0".into(), ..SharedSpace::default() });
        let merged = merge(&base, &ours, &theirs);
        assert_eq!(merged.spaces.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["sp0", "sp1", "sp2"]);
        let first = &merged.spaces[1];
        assert_eq!(
            first.tabs.iter().map(|t| (t.id.as_str(), t.name.as_str())).collect::<Vec<_>>(),
            [("tb1", "theirs"), ("tb9", "new")]
        );
        assert_eq!(first.tabs[0].root, ours.spaces[0].tabs[0].root);
        assert_eq!(first.rest["color"], "teal");
        assert_eq!(merged.spaces[2].name, "mine");
        // Merging again with what came out changes nothing: no writer has a reason to write twice.
        assert_eq!(merge(&merged, &merged, &merged), merged);
    }

    #[test]
    fn a_merge_of_one_tab_changed_twice_loses_no_terminal() {
        let base = doc();
        // We closed p2 and added p9. They swapped p1 with the column and closed p3.
        let mut ours = base.clone();
        let root = &mut ours.spaces[0].tabs[0].root;
        root.remove("p2");
        root.split("p1", Direction::Right, Node::block("p9", "t9"), "unused");
        let mut theirs = base.clone();
        let root = &mut theirs.spaces[0].tabs[0].root;
        root.swap("p1", "s1");
        root.remove("p3");
        let merged = merge(&base, &ours, &theirs);
        let root = &merged.spaces[0].tabs[0].root;
        // p2 is closed for both, p3 for them, and our new pane is there once.
        assert_eq!(root.terminals(), [("p1", "t1"), ("p9", "t9")]);
        // They closed the space while we added a pane to it: the space is closed.
        let mut closed = base.clone();
        closed.spaces.remove(0);
        let merged = merge(&base, &ours, &closed);
        assert_eq!(merged.spaces.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["sp2"]);
        // We closed the last pane of a tab and of a space they did not touch: both go.
        let mut ours = base.clone();
        ours.spaces[0].tabs.remove(1);
        ours.spaces.remove(1);
        let merged = merge(&base, &ours, &base);
        assert_eq!(merged.spaces.len(), 1);
        assert_eq!(merged.spaces[0].tabs.len(), 1);
    }

    #[test]
    fn a_labelled_terminal_gets_the_pane_the_app_would_give_it() {
        let mut state = state_of(&app_document(), LOCAL);
        // Into the tab its label names, beside the last pane.
        assert!(adopt(&mut state, "t7", "sp1", Some("tb2"), "/x"));
        assert!(!adopt(&mut state, "t7", "sp1", Some("tb2"), "/x"));
        let tab = &state.space("sp1").unwrap().tabs[1];
        assert_eq!(tab.layout.terminals(), [("p4", "t4"), ("adopt:p:t7", "t7")]);
        // Without a tab label, or with one the space does not have: a new tab at the end.
        assert!(adopt(&mut state, "t8", "sp1", None, "/x"));
        assert!(adopt(&mut state, "t9", "sp1", Some("made-up"), "/x"));
        let ids: Vec<&str> = state.space("sp1").unwrap().tabs.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["tb1", "tb2", "adopt:tb:t8", "made-up"]);
        // A space nobody has yet is made, in the terminal's folder, on the terminal's machine.
        assert!(adopt(&mut state, "box/t1", "box/fresh", None, "/there"));
        let made = state.space("box/fresh").unwrap();
        assert_eq!((made.machine.as_str(), made.path.as_str(), made.name.as_str()), ("box", "/there", ""));
        assert_eq!(made.tabs[0].layout.terminals(), [("box/adopt:p:t1", "box/t1")]);
        let written = Document::capture(&state, "box", None).value();
        assert_eq!(
            written["spaces"][0]["tabs"][0]["root"]["children"][0],
            json!({"id": "adopt:p:t1", "type": "block", "content": {"terminal": "t1"}})
        );
    }
}
