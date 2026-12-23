//! The commands a plugin can run: the Herdr app's names and arguments where
//! koalaty has the action, and `koalaty.<id>` for every built-in command. As
//! in the Herdr app, a command run by name never opens a dialog: it takes
//! its arguments or says what is missing.

use super::api::{BAD_PARAMS, NO_METHOD, Refusal, refuse};
use crate::app::App;
use crate::config::quote;
use crate::keys::{Action, COMMANDS, parse_chord};
use crate::state::{Direction, LOCAL};
use serde_json::{Value, json};

/// Every Herdr command koalaty runs, with the arguments it reads.
pub const HERDR: [(&str, &[&str]); 25] = [
    ("space.new", &["name", "folder", "machine", "argv"]),
    ("space.select", &["id", "index"]),
    ("space.next", &[]),
    ("space.prev", &[]),
    ("space.rename", &["id", "name"]),
    ("space.close", &["id", "confirmed"]),
    ("tab.new", &["name", "space", "argv", "focus"]),
    ("tab.select", &["id", "index"]),
    ("tab.next", &[]),
    ("tab.prev", &[]),
    ("tab.rename", &["id", "name"]),
    ("tab.close", &["id"]),
    ("pane.split", &["direction"]),
    ("pane.close", &["pane"]),
    ("pane.zoom", &[]),
    ("pane.focus", &["pane", "terminal"]),
    ("pane.go", &["direction"]),
    ("pane.swap", &["direction"]),
    ("pane.resize", &["direction"]),
    ("agent.next", &[]),
    ("agent.prev", &[]),
    ("agent.focus", &["terminal"]),
    ("terminal.send_key", &["keys", "terminal"]),
    ("app.palette", &[]),
    ("app.help", &[]),
];

fn bad<T>(why: impl Into<String>) -> Result<T, Refusal> {
    Err((BAD_PARAMS, why.into()))
}

fn direction(args: &Value) -> Result<Direction, Refusal> {
    match args["direction"].as_str() {
        Some("left") => Ok(Direction::Left),
        Some("right") => Ok(Direction::Right),
        Some("up") => Ok(Direction::Up),
        Some("down") => Ok(Direction::Down),
        _ => bad("direction is \"left\", \"right\", \"up\" or \"down\""),
    }
}

/// A shell line of an argv, each word quoted. None for none.
fn program(args: &Value) -> Result<Option<String>, Refusal> {
    match &args["argv"] {
        Value::Null => Ok(None),
        Value::Array(words) if !words.is_empty() && words.iter().all(Value::is_string) => {
            Ok(Some(words.iter().filter_map(Value::as_str).map(quote).collect::<Vec<_>>().join(" ")))
        }
        _ => bad("argv is a list of words"),
    }
}

impl App {
    /// A number from 1 as a place in a list of `len`.
    fn place(args: &Value, len: usize) -> Result<usize, Refusal> {
        match args["index"].as_u64() {
            Some(index) if index >= 1 && index as usize <= len => Ok(index as usize - 1),
            _ => bad(format!("index goes from 1 to {len}")),
        }
    }

    /// The space an argument names, else the visible one.
    fn space_arg(&self, args: &Value, key: &str) -> Result<String, Refusal> {
        let found = match args[key].as_str() {
            Some(id) => self.state.space(id),
            None => self.state.active(),
        };
        found.map(|space| space.id.clone()).ok_or((BAD_PARAMS, "no such space".to_string()))
    }

    /// The space and place of the tab an `id` names, else of the visible tab.
    fn tab_arg(&self, args: &Value) -> Result<(String, usize), Refusal> {
        let found = match args["id"].as_str() {
            Some(id) => {
                self.state.spaces.iter().find_map(|s| Some((s.id.clone(), s.tabs.iter().position(|t| t.id == id)?)))
            }
            None => self.state.active().filter(|s| !s.tabs.is_empty()).map(|s| (s.id.clone(), s.active_tab)),
        };
        found.ok_or((BAD_PARAMS, "no such tab".to_string()))
    }

    async fn act(&mut self, action: Action) -> Result<Value, Refusal> {
        match self.perform(action).await {
            Ok(()) => Ok(Value::Null),
            Err(e) => refuse(format!("{e:#}")),
        }
    }

    /// Runs a command by name. Gives what it made, or null.
    pub(crate) async fn run_named(&mut self, name: &str, args: &Value) -> Result<Value, Refusal> {
        if let Some(id) = name.strip_prefix("koalaty.") {
            let Some(command) = COMMANDS.iter().find(|c| c.id == id) else {
                return Err((NO_METHOD, format!("no command {name:?}")));
            };
            return self.act(command.action).await;
        }
        let Some((_, known)) = HERDR.iter().find(|(known, _)| *known == name) else {
            return Err((NO_METHOD, format!("koalaty has no command {name:?}")));
        };
        // A name that is not an argument is a mistake, not something to pass over.
        if let Some(unknown) =
            args.as_object().into_iter().flatten().map(|(key, _)| key).find(|key| !known.contains(&key.as_str()))
        {
            return bad(format!(
                "{name} has no argument {unknown:?}: it takes {}",
                if known.is_empty() { "none".to_string() } else { known.join(", ") }
            ));
        }
        let text = |key: &str| args[key].as_str();
        match name {
            "space.next" => self.act(Action::NextSpace).await,
            "space.prev" => self.act(Action::PreviousSpace).await,
            "tab.next" => self.act(Action::NextTab).await,
            "tab.prev" => self.act(Action::PreviousTab).await,
            "agent.next" => self.act(Action::StepAgent { forward: true }).await,
            "agent.prev" => self.act(Action::StepAgent { forward: false }).await,
            "pane.zoom" => self.act(Action::Zoom).await,
            "pane.split" => self.act(Action::Split(direction(args)?)).await,
            "pane.go" => self.act(Action::Focus(direction(args)?)).await,
            "pane.swap" => self.act(Action::SwapPane(direction(args)?)).await,
            "pane.resize" => self.act(Action::Resize(direction(args)?)).await,
            "app.palette" => self.act(Action::Palette).await,
            "app.help" => self.act(Action::ToggleHelp).await,
            "space.select" => {
                let id = match text("id") {
                    Some(_) => self.space_arg(args, "id")?,
                    None => {
                        let spaces: Vec<String> =
                            self.state.ordered_spaces().into_iter().map(|s| s.id.clone()).collect();
                        spaces[Self::place(args, spaces.len())?].clone()
                    }
                };
                self.activate(&id).await;
                self.refocus().await;
                Ok(Value::Null)
            }
            "space.new" => {
                let machine = text("machine").unwrap_or(LOCAL).to_string();
                if machine != LOCAL && !self.machines.iter().any(|m| m.name == machine) {
                    return bad(format!("no machine {machine:?}"));
                }
                let command = program(args)?.unwrap_or_default();
                let made = self
                    .add_space(machine, text("name").unwrap_or("").to_string(), command, text("folder").unwrap_or(""))
                    .await;
                match made {
                    Ok(()) => Ok(json!({"space": self.state.active_space})),
                    Err(e) => refuse(format!("{e:#}")),
                }
            }
            "space.rename" => {
                let id = self.space_arg(args, "id")?;
                let Some(name) = text("name") else {
                    return bad("space.rename needs a name");
                };
                if let Some(space) = self.state.space_mut(&id) {
                    space.name = name.to_string();
                }
                self.save().await;
                Ok(Value::Null)
            }
            "space.close" => {
                let id = self.space_arg(args, "id")?;
                if args["confirmed"].as_bool() != Some(true) {
                    return refuse("space.close ends the space's terminals: pass confirmed: true");
                }
                match self.remove_space(&id).await {
                    Ok(()) => Ok(Value::Null),
                    Err(e) => refuse(format!("{e:#}")),
                }
            }
            "tab.new" => {
                let space = self.space_arg(args, "space")?;
                let show = args["focus"].as_bool().unwrap_or(true);
                let pane = match self.new_tab(&space, program(args)?, text("name").unwrap_or(""), show).await {
                    Ok(pane) => pane,
                    Err(e) => return refuse(format!("{e:#}")),
                };
                self.changed().await;
                let tab =
                    self.state.find_pane(&pane).and_then(|(space, tab)| space.tabs.get(tab)).map(|tab| tab.id.clone());
                Ok(json!({"space": space, "tab": tab, "pane": pane, "terminal": self.state.address_of(&pane)}))
            }
            "tab.select" => {
                let (space, tab) = match text("id") {
                    Some(_) => self.tab_arg(args)?,
                    None => {
                        let Some(space) = self.state.active() else {
                            return bad("no space is open");
                        };
                        (space.id.clone(), Self::place(args, space.tabs.len())?)
                    }
                };
                if let Some(found) = self.state.space_mut(&space) {
                    found.active_tab = tab;
                }
                self.activate(&space).await;
                self.refocus().await;
                Ok(Value::Null)
            }
            "tab.rename" => {
                let (space, tab) = self.tab_arg(args)?;
                let Some(name) = text("name") else {
                    return bad("tab.rename needs a name");
                };
                if let Some(tab) = self.state.space_mut(&space).and_then(|s| s.tabs.get_mut(tab)) {
                    tab.name = name.to_string();
                }
                self.save().await;
                Ok(Value::Null)
            }
            "tab.close" => {
                let (space, tab) = self.tab_arg(args)?;
                let panes = self.state.space(&space).and_then(|s| s.tabs.get(tab)).map(|t| t.layout.panes());
                let panes: Vec<String> = panes.unwrap_or_default().into_iter().map(String::from).collect();
                self.close_panes(panes).await;
                Ok(Value::Null)
            }
            "pane.close" => {
                let pane = text("pane").or(self.focus()).map(String::from);
                let Some(pane) = pane.filter(|pane| self.state.find_pane(pane).is_some()) else {
                    return bad("no such pane");
                };
                self.close_panes(vec![pane]).await;
                Ok(Value::Null)
            }
            "pane.focus" | "agent.focus" => {
                let pane = match (text("pane"), text("terminal")) {
                    (Some(pane), _) => Some(pane.to_string()),
                    (None, Some(terminal)) => self.state.pane_of(terminal).map(String::from),
                    (None, None) => return bad(format!("{name} needs a pane or a terminal")),
                };
                let Some(pane) = pane.filter(|pane| self.state.find_pane(pane).is_some()) else {
                    return bad("no such pane");
                };
                self.go_to_pane(&pane).await;
                Ok(Value::Null)
            }
            "terminal.send_key" => {
                let Some(chord) = text("keys").and_then(parse_chord) else {
                    return bad("keys is one key, such as \"ctrl+c\" or \"enter\"");
                };
                let pane = match text("terminal") {
                    Some(terminal) => self.state.pane_of(terminal).map(String::from),
                    None => self.focus().map(String::from),
                };
                let Some(view) = pane.and_then(|pane| self.views.get(&pane)) else {
                    return refuse("that terminal is not on screen");
                };
                let bytes = crate::keys::encode_chord(&view.vt, chord);
                match self.core.input(view.channel, &bytes).await {
                    Ok(()) => Ok(Value::Null),
                    Err(e) => refuse(format!("{e:#}")),
                }
            }
            _ => Err((NO_METHOD, format!("koalaty has no command {name:?}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_has_each_command_once_and_reads_arguments() {
        let mut names: Vec<&str> = HERDR.iter().map(|(name, _)| *name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), HERDR.len());
        assert_eq!(direction(&json!({"direction": "down"})).unwrap(), Direction::Down);
        assert!(direction(&json!({"direction": "north"})).is_err());
        assert_eq!(program(&json!({"argv": ["git", "show", "a b"]})).unwrap().as_deref(), Some("git show 'a b'"));
        assert_eq!(program(&json!({})).unwrap(), None);
        assert!(program(&json!({"argv": "git show"})).is_err() && program(&json!({"argv": []})).is_err());
        assert_eq!(App::place(&json!({"index": 2}), 3).unwrap(), 1);
        assert!(App::place(&json!({"index": 0}), 3).is_err() && App::place(&json!({"index": 4}), 3).is_err());
    }

    #[test]
    fn every_built_in_command_has_an_id_a_plugin_can_run() {
        let mut ids: Vec<&str> = COMMANDS.iter().map(|c| c.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), COMMANDS.len());
    }
}
