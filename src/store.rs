//! What is koalaty's own, saved as the document `koalaty` in the local
//! core: which space and tab this client shows, machine icons, and the last
//! copy of each machine's shared document.

use crate::shared::Document;
use crate::state::{Space, State};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub const DOC: &str = "koalaty";
/// The document format this build writes.
pub const VERSION: u32 = 2;

fn yes() -> bool {
    true
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Private {
    #[serde(default)]
    pub version: u32,
    /// Every space id in the order the lists show them.
    #[serde(default)]
    pub order: Vec<String>,
    #[serde(default)]
    pub active_space: Option<String>,
    #[serde(default = "yes")]
    pub sidebar: bool,
    /// The sidebar's width in columns, once the keys have set one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar_width: Option<u16>,
    #[serde(default)]
    pub recent: Vec<String>,
    #[serde(default)]
    pub machine_icons: BTreeMap<String, String>,
    /// The projects the sidebar is narrowed to. Empty shows every space.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scope: Vec<String>,
    /// The project of each space, so a narrowed sidebar is right before git has answered.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub projects: BTreeMap<String, String>,
    /// The tab each space shows here, and the focused pane and zoom of each tab, by id.
    #[serde(default)]
    pub shown_tabs: BTreeMap<String, String>,
    #[serde(default)]
    pub tabs: BTreeMap<String, TabView>,
    /// Each machine's shared document as last read, to list its spaces while it is offline.
    #[serde(default)]
    pub cache: BTreeMap<String, Value>,
    /// Spaces of an older state on machines that were offline when it was converted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unconverted: Vec<Value>,
}

impl Default for Private {
    fn default() -> Private {
        Private {
            version: VERSION,
            order: Vec::new(),
            active_space: None,
            sidebar: true,
            sidebar_width: None,
            recent: Vec::new(),
            machine_icons: BTreeMap::new(),
            scope: Vec::new(),
            projects: BTreeMap::new(),
            shown_tabs: BTreeMap::new(),
            tabs: BTreeMap::new(),
            cache: BTreeMap::new(),
            unconverted: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct TabView {
    pub focus: String,
    pub zoom: bool,
}

impl Private {
    /// What to save for a state. `cache` holds each machine's document as last read.
    pub fn capture(state: &State, cache: BTreeMap<String, Value>, unconverted: Vec<Value>) -> Private {
        let mut private = Private {
            version: VERSION,
            order: state.spaces.iter().map(|s| s.id.clone()).collect(),
            active_space: state.active_space.clone(),
            sidebar: state.sidebar,
            sidebar_width: state.sidebar_width,
            recent: state.recent.clone(),
            machine_icons: state.machine_icons.clone(),
            scope: state.scope.clone(),
            projects: state
                .projects
                .iter()
                .filter(|(id, _)| state.spaces.iter().any(|s| s.id == **id))
                .map(|(id, p)| (id.clone(), p.clone()))
                .collect(),
            cache,
            unconverted,
            ..Private::default()
        };
        for space in &state.spaces {
            if let Some(tab) = space.tab().filter(|_| space.active_tab > 0) {
                private.shown_tabs.insert(space.id.clone(), tab.id.clone());
            }
            for tab in &space.tabs {
                let first = tab.layout.panes().first().is_some_and(|pane| *pane == tab.focus);
                if !first || tab.zoom {
                    private.tabs.insert(tab.id.clone(), TabView { focus: tab.focus.clone(), zoom: tab.zoom });
                }
            }
        }
        private
    }

    /// The state this was saved from: every machine's spaces as its document
    /// last had them. The documents read after this
    /// replace those.
    pub fn restore(&self) -> State {
        let mut state = State {
            spaces: Vec::new(),
            active_space: self.active_space.clone(),
            sidebar: self.sidebar,
            sidebar_width: self.sidebar_width,
            recent: self.recent.clone(),
            machine_icons: self.machine_icons.clone(),
            scope: self.scope.clone(),
            projects: self.projects.clone(),
        };
        for (machine, value) in &self.cache {
            if let Some(document) = Document::read(value) {
                document.apply(&mut state, machine);
            }
        }
        self.arrange(&mut state);
        state
    }

    /// Puts the spaces in the saved order and shows the saved tabs and panes.
    /// A space the order does not know goes last. The open spaces of one
    /// machine stay in the order they have among themselves: it is their document's.
    pub fn arrange(&self, state: &mut State) {
        let before: Vec<String> = state.spaces.iter().map(|space| space.id.clone()).collect();
        let place = |id: &str| self.order.iter().position(|known| known == id).unwrap_or(usize::MAX);
        state.spaces.sort_by_key(|space| place(&space.id));
        let machines: std::collections::BTreeSet<String> =
            state.spaces.iter().map(|space| space.machine.clone()).collect();
        for machine in machines {
            let slots: Vec<usize> = (0..state.spaces.len())
                .filter(|i| state.spaces[*i].machine == machine && !state.spaces[*i].parked())
                .collect();
            let mut open: Vec<Space> = slots.iter().map(|i| std::mem::take(&mut state.spaces[*i])).collect();
            open.sort_by_key(|space| before.iter().position(|id| *id == space.id));
            for (slot, space) in slots.into_iter().zip(open) {
                state.spaces[slot] = space;
            }
        }
        for space in &mut state.spaces {
            let shown = self.shown_tabs.get(&space.id);
            if let Some(at) = shown.and_then(|id| space.tabs.iter().position(|tab| tab.id == *id)) {
                space.active_tab = at;
            }
            for tab in &mut space.tabs {
                if let Some(view) = self.tabs.get(&tab.id) {
                    (tab.focus, tab.zoom) = (view.focus.clone(), view.zoom);
                    tab.settle();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Direction, LOCAL, Node, Tab};
    use serde_json::json;

    #[test]
    fn the_saved_document_brings_back_the_lists_and_this_clients_view() {
        let mut state = State::default();
        let tab = |id: &str, pane: &str, address: &str| Tab::new(id, "", Node::block(pane, address));
        let mut split = tab("tb2", "p2", "t2");
        split.layout.split("p2", Direction::Right, Node::block("p3", "t3"), "s");
        (split.focus, split.zoom) = ("p3".into(), true);
        state.spaces.push(Space {
            id: "box/sp2".into(),
            machine: "box".into(),
            path: "/b".into(),
            tabs: vec![tab("box/tb9", "box/p9", "box/t9")],
            ..Space::default()
        });
        state.spaces.push(Space {
            id: "sp1".into(),
            path: "/a".into(),
            tabs: vec![tab("tb1", "p1", "t1"), split],
            active_tab: 1,
            ..Space::default()
        });
        state.active_space = Some("sp1".into());
        let cache: BTreeMap<String, Value> =
            [LOCAL, "box"].iter().map(|m| (m.to_string(), Document::capture(&state, m, None).value())).collect();
        let saved = Private::capture(&state, cache, Vec::new());
        // It reads back through JSON, and a document with nothing in it gives the defaults.
        let read: Private = serde_json::from_value(serde_json::to_value(&saved).unwrap()).unwrap();
        assert_eq!(read, saved);
        assert_eq!(read.restore(), state);
        let empty: Private = serde_json::from_value(json!({})).unwrap();
        assert!(empty.sidebar && empty.restore().spaces.is_empty());
        // A saved order that disagrees with a document does not reorder that machine's open spaces.
        let mut other = saved.clone();
        other.order = vec!["sp1".into(), "box/sp2".into()];
        let mut second =
            Space { id: "sp0".into(), path: "/z".into(), tabs: vec![tab("tb0", "p0", "t0")], ..Space::default() };
        second.tabs[0].settle();
        let mut restored = other.restore();
        restored.spaces.insert(0, second);
        other.arrange(&mut restored);
        assert_eq!(restored.spaces.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["sp0", "box/sp2", "sp1"]);
        assert_eq!(saved.cache[LOCAL]["spaces"].as_array().unwrap().len(), 1);
    }
}
