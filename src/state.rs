//! What koalaty shows: spaces, tabs and pane layouts. Spaces, tabs
//! and splits are the Herdr app's: `shared.rs` reads and writes them in each
//! machine's `herdr-app` document. A tab's layout is the app's node tree, and
//! a pane block names its terminal. `store.rs` keeps what is koalaty's own.

use ratatui::layout::Rect;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// Machine name of the core koalaty talks to directly.
pub const LOCAL: &str = "";

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub spaces: Vec<Space>,
    pub active_space: Option<String>,
    pub sidebar: bool,
    /// The sidebar's width in columns, once the keys have set one.
    pub sidebar_width: Option<u16>,
    /// Space ids, most recently used first.
    pub recent: Vec<String>,
    /// The icon shown for each machine, by machine name. This machine is the empty name.
    pub machine_icons: BTreeMap<String, String>,
    /// The projects the sidebar is narrowed to, by name. Empty shows every space.
    pub scope: Vec<String>,
    /// The project of each space as last worked out, by space id.
    pub projects: BTreeMap<String, String>,
}

/// A place to jump to: a pane in a tab of a space.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct Location {
    pub space: String,
    /// Tab id.
    pub tab: String,
    pub pane: String,
}

impl Default for State {
    fn default() -> State {
        State {
            spaces: Vec::new(),
            active_space: None,
            sidebar: true,
            sidebar_width: None,
            recent: Vec::new(),
            machine_icons: BTreeMap::new(),
            scope: Vec::new(),
            projects: BTreeMap::new(),
        }
    }
}

/// An id the way the Herdr app makes one: a prefix and 32 random hex digits.
/// `sp` is a space, `tb` a tab, `p` a pane and `s` a row or column.
pub fn fresh_id(prefix: &str) -> String {
    use std::hash::{BuildHasher, Hasher};
    let random = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    format!("{prefix}{:016x}{:016x}", random(), random())
}

/// An id or address of `machine` as this client names it: `box/t7`. This machine's stay bare.
pub fn qualify(id: &str, machine: &str) -> String {
    if machine == LOCAL { id.to_string() } else { format!("{machine}/{id}") }
}

/// An id or address as its own machine names it: `t7` for `box/t7` on `box`.
pub fn local<'a>(id: &'a str, machine: &str) -> &'a str {
    if machine == LOCAL {
        return id;
    }
    id.strip_prefix(machine).and_then(|rest| rest.strip_prefix('/')).unwrap_or(id)
}

/// The machine a terminal address names. Empty for this machine.
pub fn machine_of(address: &str) -> &str {
    address.split_once('/').map_or(LOCAL, |(machine, _)| machine)
}

/// A folder as a name: its last part.
pub fn folder_name(path: &str) -> &str {
    let trimmed = path.trim_end_matches('/');
    trimmed.rsplit('/').next().filter(|name| !name.is_empty()).unwrap_or("/")
}

/// A space: a folder on a machine with its tabs. It is an entry of its
/// machine's shared document, and is gone when its last tab closes.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Space {
    /// The shared id, with the machine in front when it is another one: `box/sp1f…`.
    pub id: String,
    /// The name someone gave it. Empty for the name of its folder.
    pub name: String,
    pub machine: String,
    /// Folder new terminals start in.
    pub path: String,
    /// The program the first pane of each tab runs. Empty for a shell.
    pub command: String,
    /// Keeps a Neovim running in the background for this space.
    pub nvim: bool,
    pub tabs: Vec<Tab>,
    /// Which tab this client shows.
    pub active_tab: usize,
    /// Fields of its shared entry that koalaty does not read, written back as they were.
    pub rest: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub id: String,
    pub name: String,
    /// The tab's root: a row whose id is the tab's.
    pub layout: Node,
    /// The pane this client has the keyboard in.
    pub focus: String,
    /// The focused pane fills the tab, on this client.
    pub zoom: bool,
    /// Fields of its shared entry that koalaty does not read, written back as they were.
    pub rest: Map<String, Value>,
}

impl Tab {
    /// A tab with one pane.
    pub fn new(id: &str, name: &str, pane: Node) -> Tab {
        let focus = pane.id.clone();
        Tab {
            id: id.to_string(),
            name: name.to_string(),
            layout: Node::container(id, Axis::Row, vec![pane]),
            focus,
            zoom: false,
            rest: Map::new(),
        }
    }

    /// Keeps the focus and zoom true to the layout after it changed.
    pub fn settle(&mut self) {
        let panes = self.layout.panes();
        if !panes.contains(&self.focus.as_str()) {
            self.focus = panes.first().map(|p| p.to_string()).unwrap_or_default();
            self.zoom = false;
        }
        if panes.len() < 2 {
            self.zoom = false;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Panes side by side.
    Row,
    /// Panes stacked.
    Column,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Down,
    Up,
    Right,
}

impl Direction {
    pub fn axis(self) -> Axis {
        match self {
            Direction::Left | Direction::Right => Axis::Row,
            Direction::Up | Direction::Down => Axis::Column,
        }
    }

    fn forward(self) -> bool {
        matches!(self, Direction::Right | Direction::Down)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Row,
    Column,
    /// Children on top of each other, one shown.
    Stack,
    /// A leaf: a terminal pane, or something only the Herdr app draws.
    Block,
}

/// A node of a tab's layout, in the Herdr app's shape:
/// `{"id","type":"row"|"column"|"stack","children":[…]}` or
/// `{"id","type":"block","content":{"terminal":"t7"},"size":{"weight":0.5}}`.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    pub kind: Kind,
    pub children: Vec<Node>,
    /// What a block shows. `{"terminal": address}` for a pane.
    pub content: Value,
    /// Its share of its row or column. None counts as 1.
    pub weight: Option<f32>,
    /// Fields koalaty does not read, written back as they were.
    pub rest: Map<String, Value>,
}

/// A weight as the shortest JSON number that reads back as the same f32.
fn weight_json(weight: f32) -> Value {
    format!("{weight}").parse::<f64>().ok().and_then(serde_json::Number::from_f64).map_or(json!(1), Value::Number)
}

/// A share rounded so that it is written and read back the same.
fn share(weight: f32) -> f32 {
    ((weight as f64 * 1e4).round() / 1e4) as f32
}

impl Node {
    pub fn block(id: &str, address: &str) -> Node {
        Node {
            id: id.to_string(),
            kind: Kind::Block,
            children: Vec::new(),
            content: json!({"terminal": address}),
            weight: None,
            rest: Map::new(),
        }
    }

    pub fn container(id: &str, axis: Axis, children: Vec<Node>) -> Node {
        let kind = if axis == Axis::Row { Kind::Row } else { Kind::Column };
        Node { id: id.to_string(), kind, children, content: Value::Null, weight: None, rest: Map::new() }
    }

    /// Reads a node of the app's document. None when it has a shape koalaty does not know.
    pub fn from_value(value: &Value) -> Option<Node> {
        let mut rest = value.as_object()?.clone();
        let kind = match rest.remove("type")?.as_str()? {
            "row" => Kind::Row,
            "column" => Kind::Column,
            "stack" => Kind::Stack,
            "block" => Kind::Block,
            _ => return None,
        };
        let id = match rest.remove("id") {
            Some(Value::String(id)) => id,
            None => String::new(),
            Some(_) => return None,
        };
        let (mut children, mut content) = (Vec::new(), Value::Null);
        if kind == Kind::Block {
            content = rest.remove("content")?;
        } else {
            for child in rest.remove("children")?.as_array()? {
                children.push(Node::from_value(child)?);
            }
        }
        // A size in pixels stays as it was written, and so does a weight that
        // comes with keys koalaty does not know: the weight is read, the rest kept.
        let share =
            |size: &Value| size.as_object().filter(|fields| !fields.contains_key("px"))?.get("weight")?.as_f64();
        let weight = rest.get("size").and_then(share).map(|w| w as f32);
        if weight.is_some() && rest.get("size").and_then(Value::as_object).is_some_and(|fields| fields.len() == 1) {
            rest.remove("size");
        }
        Some(Node { id, kind, children, content, weight, rest })
    }

    pub fn to_value(&self) -> Value {
        let mut out = self.rest.clone();
        out.insert("id".into(), json!(self.id));
        let kind = match self.kind {
            Kind::Row => "row",
            Kind::Column => "column",
            Kind::Stack => "stack",
            Kind::Block => "block",
        };
        out.insert("type".into(), json!(kind));
        if self.kind == Kind::Block {
            out.insert("content".into(), self.content.clone());
        } else {
            out.insert("children".into(), Value::Array(self.children.iter().map(Node::to_value).collect()));
        }
        if let Some(weight) = self.weight {
            // The keys beside a weight that koalaty does not know stay beside it.
            match out.get_mut("size").and_then(Value::as_object_mut) {
                Some(size) => {
                    size.insert("weight".into(), weight_json(weight));
                }
                None => {
                    out.insert("size".into(), json!({"weight": weight_json(weight)}));
                }
            }
        }
        Value::Object(out)
    }

    pub fn axis(&self) -> Option<Axis> {
        match self.kind {
            Kind::Row => Some(Axis::Row),
            Kind::Column => Some(Axis::Column),
            _ => None,
        }
    }

    /// The address of the terminal a pane block shows.
    pub fn terminal(&self) -> Option<&str> {
        self.content.get("terminal").and_then(Value::as_str)
    }

    /// A pane of a tab: a terminal, or a mod the Herdr app draws beside them.
    pub fn is_pane(&self) -> bool {
        self.kind == Kind::Block && (self.terminal().is_some() || self.content.get("mod").is_some())
    }

    fn hidden(&self) -> bool {
        self.rest.get("hidden") == Some(&Value::Bool(true))
    }

    /// The share to split a row by. None for a size in pixels.
    fn share(&self) -> Option<f32> {
        match (self.weight, self.rest.contains_key("size")) {
            (Some(weight), _) => Some(weight),
            (None, false) => Some(1.0),
            (None, true) => None,
        }
    }

    fn set_share(&mut self, weight: f32) {
        // A size in pixels gives way. What came beside a weight stays.
        if self.weight.is_none() {
            self.rest.remove("size");
        }
        self.weight = Some(share(weight));
    }

    /// The children a tab draws: a stack shows one, and hidden ones are left out.
    fn shown(&self) -> Vec<&Node> {
        let visible = self.children.iter().filter(|child| !child.hidden());
        if self.kind == Kind::Stack {
            let active = self.rest.get("active").and_then(Value::as_str);
            let picked =
                visible.clone().find(|child| Some(child.id.as_str()) == active).or_else(|| visible.clone().next());
            return picked.into_iter().collect();
        }
        visible.collect()
    }

    /// Every block, in tree order.
    pub fn blocks(&self) -> Vec<&Node> {
        if self.kind == Kind::Block {
            return vec![self];
        }
        self.children.iter().flat_map(Node::blocks).collect()
    }

    /// The ids of the panes a tab draws, in tree order.
    pub fn panes(&self) -> Vec<&str> {
        if self.hidden() {
            return Vec::new();
        }
        if self.kind == Kind::Block {
            return if self.is_pane() { vec![self.id.as_str()] } else { Vec::new() };
        }
        self.shown().into_iter().flat_map(Node::panes).collect()
    }

    /// Each terminal pane with its address, in tree order.
    pub fn terminals(&self) -> Vec<(&str, &str)> {
        self.blocks().into_iter().filter_map(|block| Some((block.id.as_str(), block.terminal()?))).collect()
    }

    pub fn find(&self, id: &str) -> Option<&Node> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.find(id))
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut Node> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter_mut().find_map(|child| child.find_mut(id))
    }

    pub fn contains(&self, pane: &str) -> bool {
        self.find(pane).is_some()
    }

    /// Puts `new` beside `target`, on the side `direction` names. A parent
    /// that runs along that axis takes it as one more child, with half of
    /// the target's share. Else a row or column named `container` takes the
    /// target's place and holds both.
    pub fn split(&mut self, target: &str, direction: Direction, mut new: Node, container: &str) -> bool {
        let Some(at) = self.children.iter().position(|child| child.id == target) else {
            return self.children.iter_mut().any(|child| child.split(target, direction, new.clone(), container));
        };
        let beside = if direction.forward() { 1 } else { 0 };
        if self.axis() == Some(direction.axis()) {
            let whole = self.children[at].weight.unwrap_or(1.0);
            if self.children[at].share().is_some() {
                self.children[at].weight = Some(whole / 2.0);
            }
            new.weight = Some(whole / 2.0);
            self.children.insert(at + beside, new);
            return true;
        }
        let mut old = self.children.remove(at);
        let mut wrapper = Node::container(container, direction.axis(), Vec::new());
        wrapper.weight = old.weight.take();
        if let Some(size) = old.rest.remove("size") {
            wrapper.rest.insert("size".into(), size);
        }
        wrapper.children = if direction.forward() { vec![old, new] } else { vec![new, old] };
        self.children.insert(at, wrapper);
        true
    }

    /// Takes the node `id` out. Its share goes to the neighbour before it.
    /// A row or column left with one child gives way to that child.
    pub fn remove(&mut self, id: &str) -> Option<Node> {
        let removed = self.remove_inner(id)?;
        self.collapse();
        Some(removed)
    }

    fn remove_inner(&mut self, id: &str) -> Option<Node> {
        let Some(at) = self.children.iter().position(|child| child.id == id) else {
            return self.children.iter_mut().find_map(|child| child.remove_inner(id));
        };
        let removed = self.children.remove(at);
        if self.axis().is_some()
            && let Some(gone) = removed.share()
            && let Some(neighbour) = self.children.get_mut(at.saturating_sub(1))
            && let Some(own) = neighbour.share()
        {
            neighbour.weight = Some(own + gone);
        }
        if self.kind == Kind::Stack && self.rest.get("active").and_then(Value::as_str) == Some(id) {
            match self.children.get(at).or(self.children.last()).map(|next| next.id.clone()) {
                Some(next) => self.rest.insert("active".into(), json!(next)),
                None => self.rest.remove("active"),
            };
        }
        Some(removed)
    }

    fn collapse(&mut self) {
        for child in &mut self.children {
            child.collapse();
        }
        // A stack's children keep their place even alone.
        if self.kind == Kind::Stack {
            return;
        }
        self.children.retain(|child| child.axis().is_none() || !child.children.is_empty());
        for child in &mut self.children {
            if child.axis().is_some() && child.children.len() == 1 {
                let mut only = child.children.remove(0);
                only.weight = child.weight;
                only.rest.remove("size");
                if let Some(size) = child.rest.get("size") {
                    only.rest.insert("size".into(), size.clone());
                }
                *child = only;
            }
        }
    }

    /// Makes two nodes trade places. Each place keeps its size.
    pub fn swap(&mut self, one: &str, other: &str) -> bool {
        let (Some(a), Some(b)) = (self.find(one).cloned(), self.find(other).cloned()) else { return false };
        if one == other || a.contains(other) || b.contains(one) {
            return false;
        }
        let sized = |mut node: Node, place: &Node| {
            node.weight = place.weight;
            node.rest.remove("size");
            if let Some(size) = place.rest.get("size") {
                node.rest.insert("size".into(), size.clone());
            }
            node
        };
        let held = format!("\u{0}swap-{other}");
        if let Some(place) = self.find_mut(one) {
            *place = Node { id: held.clone(), ..sized(b.clone(), &a) };
        }
        if let Some(place) = self.find_mut(other) {
            *place = sized(a, &b);
        }
        if let Some(place) = self.find_mut(&held) {
            place.id = other.to_string();
        }
        true
    }

    /// Moves the border next to `pane` by `step` of its row or column,
    /// toward `direction`. Looks for the nearest one on that axis around the pane.
    pub fn resize(&mut self, pane: &str, direction: Direction, step: f32) -> bool {
        if self.children.iter_mut().any(|child| child.resize(pane, direction, step)) {
            return true;
        }
        if self.axis() != Some(direction.axis()) {
            return false;
        }
        let shown: Vec<usize> = (0..self.children.len()).filter(|i| !self.children[*i].hidden()).collect();
        let Some(place) = shown.iter().position(|i| self.children[*i].contains(pane)) else { return false };
        // The border after the pane's child, or before it when it is the last.
        let (first, second) = match (shown.get(place + 1), place.checked_sub(1)) {
            (Some(next), _) => (shown[place], *next),
            (None, Some(before)) => (shown[before], shown[place]),
            (None, None) => return false,
        };
        let (Some(a), Some(b)) = (self.children[first].share(), self.children[second].share()) else { return false };
        let total: f32 = shown.iter().filter_map(|i| self.children[*i].share()).sum();
        let delta = if direction.forward() { step } else { -step } * total;
        let pair = a + b;
        let moved = (a + delta).clamp(pair * 0.1, pair * 0.9);
        self.children[first].set_share(moved);
        self.children[second].set_share(pair - moved);
        true
    }

    /// The cell rectangle of every pane inside `area`. The panes tile the
    /// area with nothing between them; each draws its own frame inside its rectangle.
    pub fn rects(&self, area: Rect, panes: &mut Vec<(String, Rect)>) {
        if self.hidden() {
            return;
        }
        if self.kind == Kind::Block {
            if self.is_pane() {
                panes.push((self.id.clone(), area));
            }
            return;
        }
        let shown: Vec<&Node> = self.shown().into_iter().filter(|child| !child.panes().is_empty()).collect();
        let Some(axis) = self.axis() else {
            return shown.into_iter().for_each(|child| child.rects(area, panes));
        };
        let mut room = if axis == Axis::Row { area.width } else { area.height };
        let mut weights: f32 = shown.iter().map(|child| child.share().unwrap_or(1.0)).sum();
        let mut at = if axis == Axis::Row { area.x } else { area.y };
        for (index, child) in shown.iter().enumerate() {
            let left = (shown.len() - index) as u16;
            let weight = child.share().unwrap_or(1.0);
            // Every child keeps at least a frame's worth when there is room.
            let least = FRAME_MIN.min(room / left);
            let part = if left == 1 {
                room
            } else {
                ((room as f32 * weight / weights.max(f32::EPSILON)).round() as u16)
                    .clamp(least, room - least * (left - 1))
            };
            let rect = match axis {
                Axis::Row => Rect { x: at, width: part, ..area },
                Axis::Column => Rect { y: at, height: part, ..area },
            };
            child.rects(rect, panes);
            (at, room, weights) = (at + part, room - part, weights - weight);
        }
    }
}

/// The smallest side of a pane that still fits a frame around one cell.
pub const FRAME_MIN: u16 = 3;

/// The pane next to `from` in `direction`: the closest one whose rectangle
/// lies on that side and overlaps it on the other axis.
pub fn neighbor(panes: &[(String, Rect)], from: &str, direction: Direction) -> Option<String> {
    let (_, here) = panes.iter().find(|(id, _)| id == from)?;
    let overlap = |a0: u16, a1: u16, b0: u16, b1: u16| a0.max(b0) < a1.min(b1);
    panes
        .iter()
        .filter(|(id, _)| id != from)
        .filter_map(|(id, r)| {
            let (beside, distance) = match direction {
                Direction::Left => (overlap(here.y, here.bottom(), r.y, r.bottom()), here.x.checked_sub(r.right())?),
                Direction::Right => (overlap(here.y, here.bottom(), r.y, r.bottom()), r.x.checked_sub(here.right())?),
                Direction::Up => (overlap(here.x, here.right(), r.x, r.right()), here.y.checked_sub(r.bottom())?),
                Direction::Down => (overlap(here.x, here.right(), r.x, r.right()), r.y.checked_sub(here.bottom())?),
            };
            beside.then_some((distance, id))
        })
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, id)| id.clone())
}

impl Space {
    pub fn tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active_tab)
    }

    pub fn tab_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active_tab)
    }

    /// Its id as its own machine's document has it.
    pub fn local_id(&self) -> &str {
        local(&self.id, &self.machine)
    }

    /// Without tabs it is in no shared document, and is about to go.
    pub fn parked(&self) -> bool {
        self.tabs.is_empty()
    }

    /// Removes `pane`, and its tab when that was the tab's last pane.
    /// Returns whether the pane was here.
    pub fn remove_pane(&mut self, pane: &str) -> bool {
        let Some(index) = self.tabs.iter().position(|t| t.layout.contains(pane) && t.layout.id != pane) else {
            return false;
        };
        let tab = &mut self.tabs[index];
        tab.layout.remove(pane);
        if tab.layout.blocks().iter().any(|block| block.is_pane()) {
            tab.settle();
        } else {
            self.remove_tab(index);
        }
        true
    }

    pub fn remove_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if self.active_tab > index || self.active_tab >= self.tabs.len() {
            self.active_tab = self.active_tab.saturating_sub(1);
        }
    }

    /// Each terminal pane with its address.
    pub fn terminals(&self) -> Vec<(&str, &str)> {
        self.tabs.iter().flat_map(|t| t.layout.terminals()).collect()
    }
}

impl State {
    pub fn space(&self, id: &str) -> Option<&Space> {
        self.spaces.iter().find(|s| s.id == id)
    }

    pub fn space_mut(&mut self, id: &str) -> Option<&mut Space> {
        self.spaces.iter_mut().find(|s| s.id == id)
    }

    pub fn active(&self) -> Option<&Space> {
        self.space(self.active_space.as_deref()?)
    }

    pub fn active_mut(&mut self) -> Option<&mut Space> {
        let id = self.active_space.clone()?;
        self.space_mut(&id)
    }

    /// The space and tab index that hold `pane`.
    pub fn find_pane(&self, pane: &str) -> Option<(&Space, usize)> {
        self.spaces.iter().find_map(|s| Some((s, s.tabs.iter().position(|t| t.layout.contains(pane))?)))
    }

    /// The pane that shows the terminal at `address`.
    pub fn pane_of(&self, address: &str) -> Option<&str> {
        self.spaces.iter().flat_map(Space::terminals).find(|(_, shown)| *shown == address).map(|(pane, _)| pane)
    }

    /// The address of the terminal a pane shows.
    pub fn address_of(&self, pane: &str) -> Option<&str> {
        self.spaces.iter().flat_map(|s| &s.tabs).find_map(|t| t.layout.find(pane)).and_then(Node::terminal)
    }

    /// Where the user is: the focused pane of the visible tab.
    pub fn location(&self) -> Option<Location> {
        let space = self.active()?;
        let tab = space.tab()?;
        Some(Location { space: space.id.clone(), tab: tab.id.clone(), pane: tab.focus.clone() })
    }

    /// Makes a place the visible one. The pane falls back to the tab's
    /// focus and the tab to the space's active tab when they are gone.
    /// Returns false when the space is gone.
    pub fn go_to(&mut self, place: &Location) -> bool {
        let Some(space) = self.space_mut(&place.space) else { return false };
        if let Some(index) = space.tabs.iter().position(|t| t.id == place.tab) {
            space.active_tab = index;
            let tab = &mut space.tabs[index];
            if tab.layout.panes().contains(&place.pane.as_str()) && tab.focus != place.pane {
                tab.focus = place.pane.clone();
                tab.zoom = false;
            }
        }
        self.active_space = Some(place.space.clone());
        true
    }

    /// Puts the visible space first in the recently used list.
    pub fn touch_recent(&mut self) -> bool {
        let Some(active) = self.active_space.clone() else { return false };
        if self.recent.first() == Some(&active) {
            return false;
        }
        self.recent.retain(|id| *id != active && self.spaces.iter().any(|s| s.id == *id));
        self.recent.insert(0, active);
        true
    }

    /// Spaces in sidebar order: this machine's, then each other machine's, in the order of their documents.
    pub fn ordered_spaces(&self) -> Vec<&Space> {
        let mut spaces: Vec<&Space> = self.spaces.iter().collect();
        spaces.sort_by(|a, b| a.machine.cmp(&b.machine));
        spaces
    }

    /// Moves a space one place among the spaces of its machine.
    pub fn move_space(&mut self, id: &str, down: bool) {
        let Some(at) = self.spaces.iter().position(|s| s.id == id) else { return };
        let same: Vec<usize> =
            (0..self.spaces.len()).filter(|i| self.spaces[*i].machine == self.spaces[at].machine).collect();
        let Some(place) = same.iter().position(|i| *i == at) else { return };
        let other = if down { same.get(place + 1) } else { place.checked_sub(1).and_then(|p| same.get(p)) };
        if let Some(other) = other {
            self.spaces.swap(at, *other);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf(id: &str) -> Node {
        Node::block(id, &format!("t-{id}"))
    }

    /// A tab root holding one pane, as a new tab has it.
    fn tab(pane: &str) -> Node {
        Node::container("tab", Axis::Row, vec![leaf(pane)])
    }

    fn rects(node: &Node, area: Rect) -> Vec<(String, Rect)> {
        let mut panes = Vec::new();
        node.rects(area, &mut panes);
        panes
    }

    #[test]
    fn splitting_puts_the_new_pane_on_the_asked_side() {
        let mut tree = tab("a");
        assert!(tree.split("a", Direction::Right, leaf("b"), "s1"));
        assert!(tree.split("a", Direction::Up, leaf("c"), "s2"));
        assert!(!tree.split("missing", Direction::Left, leaf("d"), "s3"));
        assert_eq!(tree.panes(), ["c", "a", "b"]);
        let panes = rects(&tree, Rect::new(0, 0, 80, 20));
        assert_eq!(panes[0], ("c".into(), Rect::new(0, 0, 40, 10)));
        assert_eq!(panes[1], ("a".into(), Rect::new(0, 10, 40, 10)));
        // The panes tile the area with nothing between them.
        assert_eq!(panes[2], ("b".into(), Rect::new(40, 0, 40, 20)));
        assert!(tree.swap("c", "b"));
        assert_eq!(tree.panes(), ["b", "a", "c"]);
        // A pane keeps room for its frame however small its share.
        let mut narrow = tab("a");
        narrow.split("a", Direction::Right, leaf("b"), "s1");
        narrow.children[0].weight = Some(0.001);
        assert_eq!(rects(&narrow, Rect::new(0, 0, 80, 20))[0].1.width, FRAME_MIN);
    }

    #[test]
    fn a_split_makes_the_nodes_the_herdr_app_makes() {
        let mut tree = tab("a");
        tree.split("a", Direction::Right, leaf("b"), "unused");
        // The tab's row runs that way already: the new pane is one more child with half the share.
        assert_eq!(
            tree.to_value(),
            json!({"id": "tab", "type": "row", "children": [
            {"id": "a", "type": "block", "content": {"terminal": "t-a"}, "size": {"weight": 0.5}},
            {"id": "b", "type": "block", "content": {"terminal": "t-b"}, "size": {"weight": 0.5}}]})
        );
        tree.split("b", Direction::Down, leaf("c"), "s9");
        // Across the row a column takes the pane's place and its size.
        assert_eq!(
            tree.to_value()["children"][1],
            json!({"id": "s9", "type": "column", "size": {"weight": 0.5}, "children": [
            {"id": "b", "type": "block", "content": {"terminal": "t-b"}},
            {"id": "c", "type": "block", "content": {"terminal": "t-c"}}]})
        );
        tree.split("b", Direction::Down, leaf("d"), "unused");
        let column = &tree.children[1];
        assert_eq!(
            column.children.iter().map(|n| (n.id.as_str(), n.weight)).collect::<Vec<_>>(),
            [("b", Some(0.5)), ("d", Some(0.5)), ("c", None)]
        );
    }

    #[test]
    fn removing_a_pane_gives_its_room_to_the_sibling() {
        let mut tree = tab("a");
        tree.split("a", Direction::Right, leaf("b"), "s1");
        tree.split("b", Direction::Down, leaf("c"), "s2");
        assert_eq!(tree.remove("b").map(|n| n.id), Some("b".to_string()));
        assert_eq!(tree.panes(), ["a", "c"]);
        // The column is gone: its one child took its place and its share.
        assert_eq!(tree.children[1].id, "c");
        assert_eq!(tree.children[1].weight, Some(0.5));
        tree.remove("a");
        assert_eq!(tree.children.len(), 1);
        assert_eq!(tree.children[0].weight, Some(1.0));
        assert!(tree.remove("gone").is_none());
    }

    #[test]
    fn focus_moves_to_the_pane_on_that_side() {
        let mut tree = tab("a");
        tree.split("a", Direction::Right, leaf("b"), "s1");
        tree.split("b", Direction::Down, leaf("c"), "s2");
        let panes = rects(&tree, Rect::new(0, 0, 81, 20));
        assert_eq!(neighbor(&panes, "a", Direction::Right).as_deref(), Some("b"));
        assert_eq!(neighbor(&panes, "b", Direction::Down).as_deref(), Some("c"));
        assert_eq!(neighbor(&panes, "c", Direction::Left).as_deref(), Some("a"));
        assert_eq!(neighbor(&panes, "c", Direction::Up).as_deref(), Some("b"));
        assert_eq!(neighbor(&panes, "a", Direction::Left), None);
        assert_eq!(neighbor(&panes, "a", Direction::Down), None);
    }

    #[test]
    fn resizing_moves_the_nearest_border_on_that_axis() {
        let mut tree = tab("a");
        tree.split("a", Direction::Right, leaf("b"), "s1");
        tree.split("b", Direction::Down, leaf("c"), "s2");
        assert!(tree.resize("c", Direction::Left, 0.1));
        assert!(tree.resize("c", Direction::Up, 0.2));
        assert_eq!((tree.children[0].weight, tree.children[1].weight), (Some(0.4), Some(0.6)));
        let column = &tree.children[1];
        assert_eq!((column.children[0].weight, column.children[1].weight), (Some(0.6), Some(1.4)));
        assert!(!tab("a").resize("a", Direction::Left, 0.1));
        // Three in a row: the middle pane moves the border after it.
        let mut three = tab("a");
        three.split("a", Direction::Right, leaf("b"), "s");
        three.split("b", Direction::Right, leaf("c"), "s");
        assert!(three.resize("b", Direction::Right, 0.1));
        let weights: Vec<f32> = three.children.iter().map(|n| n.weight.unwrap()).collect();
        assert_eq!(weights, [0.5, 0.35, 0.15]);
    }

    #[test]
    fn nodes_read_and_write_what_they_do_not_know() {
        let text = json!({"id": "t", "type": "row", "gap": 4, "children": [
            {"id": "st", "type": "stack", "active": "y", "children": [
                {"id": "x", "type": "block", "content": {"terminal": "t1"}},
                {"id": "y", "type": "block", "content": {"terminal": "t2"}, "title": "logs"}]},
            {"id": "m", "type": "block", "content": {"mod": "files", "props": {"path": "/x"}}, "size": {"px": 300.0}},
            {"id": "h", "type": "block", "content": {"terminal": "t3"}, "hidden": true, "size": {"weight": 0.25}}]});
        let node = Node::from_value(&text).unwrap();
        assert_eq!(node.to_value(), text);
        // A stack shows its active child. A hidden pane is not drawn. A mod is a pane only the app fills.
        assert_eq!(node.panes(), ["y", "m"]);
        assert_eq!(node.terminals(), [("x", "t1"), ("y", "t2"), ("h", "t3")]);
        assert_eq!(Node::from_value(&json!({"id": "t", "type": "grid", "children": []})), None);
        assert_eq!(Node::from_value(&json!({"id": "t", "type": "row"})), None);
        // The weight an f32 holds is written as short as it reads back.
        let mut third = leaf("a");
        third.weight = Some(1.0 / 3.0);
        assert_eq!(third.to_value()["size"].to_string(), r#"{"weight":0.33333334}"#);
        assert_eq!(Node::from_value(&third.to_value()).unwrap(), third);
    }

    fn space(id: &str, panes: &[&str]) -> Space {
        let tabs = panes.iter().map(|pane| Tab::new(&format!("tab-{pane}"), "", leaf(pane))).collect();
        Space { id: id.into(), tabs, ..Space::default() }
    }

    #[test]
    fn a_tab_goes_with_its_last_pane() {
        let mut state = State::default();
        state.spaces.push(space("s1", &["first", "second"]));
        let found = state.space_mut("s1").unwrap();
        found.active_tab = 1;
        found.tab_mut().unwrap().layout.split("second", Direction::Right, leaf("extra"), "c");
        found.tab_mut().unwrap().zoom = true;
        assert!(found.remove_pane("second"));
        let tab = &found.tabs[1];
        assert_eq!((found.tabs.len(), tab.focus.as_str(), tab.zoom), (2, "extra", false));
        assert!(found.remove_pane("extra"));
        assert_eq!((found.tabs.len(), found.active_tab), (1, 0));
        assert!(!found.remove_pane("extra"));
        assert_eq!(state.find_pane("first").map(|(s, t)| (s.id.as_str(), t)), Some(("s1", 0)));
        assert_eq!(state.pane_of("t-first"), Some("first"));
        assert_eq!(state.address_of("first"), Some("t-first"));
        let found = state.space_mut("s1").unwrap();
        assert!(found.remove_pane("first") && found.parked());
    }

    #[test]
    fn the_sidebar_lists_this_machines_spaces_first() {
        let mut state = State::default();
        for (id, machine) in [("box/b1", "box"), ("a1", LOCAL), ("box/b2", "box"), ("a2", LOCAL)] {
            state.spaces.push(Space { id: id.into(), machine: machine.into(), ..Space::default() });
        }
        let order = |s: &State| s.ordered_spaces().iter().map(|s| s.id.clone()).collect::<Vec<_>>();
        assert_eq!(order(&state), ["a1", "a2", "box/b1", "box/b2"]);
        state.move_space("a2", false);
        assert_eq!(order(&state), ["a2", "a1", "box/b1", "box/b2"]);
        state.move_space("box/b2", true);
        assert_eq!(order(&state), ["a2", "a1", "box/b1", "box/b2"]);
    }

    #[test]
    fn ids_and_addresses_carry_the_machine_only_here() {
        assert_eq!(qualify("t7", "box"), "box/t7");
        assert_eq!(qualify("t7", LOCAL), "t7");
        assert_eq!(local("box/t7", "box"), "t7");
        assert_eq!(local("boxer/t7", "box"), "boxer/t7");
        assert_eq!(machine_of("box/t7"), "box");
        assert_eq!(machine_of("t7"), LOCAL);
        let id = fresh_id("sp");
        assert!(id.len() == 34 && id != fresh_id("sp"));
        assert_eq!(folder_name("/w/app/"), "app");
    }
}
