//! Keys: what a key press sends to the program in input mode, and what it
//! means in normal and visual mode.

use crate::state::Direction;
use crate::vt::Terminal;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// A key with its modifiers, in the one form `canonical` gives.
pub type Chord = (KeyCode, KeyModifiers);

/// Leaves input mode on terminals without the kitty keyboard protocol,
/// where `ctrl+;` never arrives.
pub const LEAVE_INPUT_LEGACY: Chord = (KeyCode::Char('\\'), KeyModifiers::CONTROL);

/// Whether a key is `ctrl+\` as a terminal without the kitty keyboard protocol sends it. Such a terminal sends the
/// byte 0x1C, for `ctrl+4` as well, and crossterm reads that byte as `ctrl+4`.
pub fn is_legacy_leave(chord: Chord) -> bool {
    chord == LEAVE_INPUT_LEGACY || chord == (KeyCode::Char('4'), KeyModifiers::CONTROL)
}

/// Whether a terminal without the kitty keyboard protocol can send a key so that it is told apart from others:
/// a key alone or with alt, and ctrl with a letter. `ctrl+i` and `ctrl+m` arrive as tab and enter.
pub fn legacy_sends(chord: Chord) -> bool {
    let (code, mods) = chord;
    if mods.is_empty() || mods == KeyModifiers::ALT {
        return !matches!(code, KeyCode::Modifier(_) | KeyCode::Media(_));
    }
    mods == KeyModifiers::CONTROL && matches!(code, KeyCode::Char(c) if c.is_ascii_lowercase() && c != 'i' && c != 'm')
}

/// The key that leaves input mode, as the bottom row and the help name it: the configured one, or `ctrl+\` on a
/// terminal that cannot send that one.
pub fn shown_leave(configured: Chord, kitty: bool) -> Chord {
    if kitty || legacy_sends(configured) { configured } else { LEAVE_INPUT_LEGACY }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Visual,
    Input,
    /// A program such as the space's Neovim fills the screen and gets every key but its toggle.
    Overlay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    WordForward,
    WordBack,
    WordEnd,
    LineStart,
    FirstNonBlank,
    LineEnd,
    ScreenTop,
    ScreenMiddle,
    ScreenBottom,
    /// The first line of the scrollback.
    Top,
    /// The last line of the live screen.
    Bottom,
    HalfPageUp,
    HalfPageDown,
    PageUp,
    PageDown,
    LineUp,
    LineDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    Enter(Mode),
    Quit,
    ToggleHelp,
    Focus(Direction),
    Split(Direction),
    Resize(Direction),
    Zoom,
    ClosePane,
    CloseTab,
    RemoveSpace,
    CloseNvim,
    NewTab,
    NextTab,
    PreviousTab,
    GoToTab(usize),
    RenameTab,
    RenameSpace,
    NextSpace,
    PreviousSpace,
    /// The space last used on the next or previous machine of the sidebar.
    NextGroup,
    PreviousGroup,
    /// Search over every space, tab and pane.
    SearchAll,
    /// The settings: the keys.
    Settings,
    /// Every command with its key, to look one up and run it.
    SearchKeys,
    ToggleSidebar,
    /// Makes the sidebar wider or narrower.
    SidebarWidth {
        wider: bool,
    },
    Goto,
    /// A new space in a folder that is asked for, with a form.
    NewSpaceIn,
    NewSpaceOn,
    /// A new space at once: in the folder and on the machine of the visible one.
    NewSpace,
    ToggleNvimReady,
    AddMachine,
    ConnectMachine,
    RemoveMachine,
    /// Trades places with the pane on that side.
    SwapPane(Direction),
    PreviousAttention,
    /// Every command by name.
    Palette,
    /// The actions of the config, to pick one.
    Actions,
    /// Moves the visible space up or down among its neighbours.
    MoveSpace {
        down: bool,
    },
    /// The form that sets each machine's icon.
    MachineIcons,
    /// The spaces panel: switch space, most recently used first.
    Spaces,
    /// The list of agents, the ones that wait first.
    Agents,
    /// The place before this one.
    Alternate,
    Back,
    Forward,
    NextAttention,
    /// The agent after or before this one in the sidebar's list.
    StepAgent {
        forward: bool,
    },
    /// Back or forward through the visited places, to the ones with an agent only.
    AgentHistory {
        forward: bool,
    },
    PinAgent,
    /// The sidebar shows every space.
    ScopeAll,
    /// Picks the projects the sidebar shows.
    ScopeProjects,
    /// Copies what an agent needs to find this pane: space, tab, terminal, machine, folder.
    CopyInfo,
    /// Copies the folder the focused pane is in.
    CopyFolder,
    /// A new git worktree of the repository this space is in, opened as a space under it.
    NewWorktree,
    /// Closes the space and deletes its git worktree.
    RemoveWorktree,
    /// Scrolls the focused pane half a page and stays in normal mode.
    ScrollPane {
        up: bool,
    },
    Move(Motion),
    /// Starts a selection at the cursor, or drops the one there is.
    ToggleSelection {
        linewise: bool,
    },
    /// Swaps the cursor with the other end of the selection.
    SwapEnds,
    Yank,
    /// Asks for text to find in the pane under the cursor.
    Search {
        forward: bool,
    },
    /// Goes to the next match of the last search, or the previous one with `reverse`.
    SearchNext {
        reverse: bool,
    },
    /// The URLs and files on screen, to open one.
    Links,
    /// Opens the URL or file under the cursor.
    OpenHere,
    /// Esc in visual mode: drops the selection, or leaves when there is none.
    Cancel,
}

/// What shift makes of a character on a US layout.
fn shifted(c: char) -> char {
    const SHIFTED: [(char, char); 21] = [
        ('1', '!'),
        ('2', '@'),
        ('3', '#'),
        ('4', '$'),
        ('5', '%'),
        ('6', '^'),
        ('7', '&'),
        ('8', '*'),
        ('9', '('),
        ('0', ')'),
        ('-', '_'),
        ('=', '+'),
        ('[', '{'),
        (']', '}'),
        ('\\', '|'),
        (';', ':'),
        ('\'', '"'),
        (',', '<'),
        ('.', '>'),
        ('/', '?'),
        ('`', '~'),
    ];
    SHIFTED.iter().find(|(plain, _)| *plain == c).map_or(c.to_ascii_uppercase(), |(_, shifted)| *shifted)
}

/// One form for a key however the terminal reported it: shift is folded into
/// the character (`shift+4` and `$` are the same key), and shift+tab is BackTab.
pub fn canonical(key: &KeyEvent) -> Chord {
    let known = KeyModifiers::SHIFT | KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER;
    let mods = key.modifiers & known;
    match key.code {
        // Space has no shifted form: shift stays, so ctrl+shift+space is its own chord.
        KeyCode::Char(c) if mods.contains(KeyModifiers::SHIFT) && c != ' ' => {
            (KeyCode::Char(shifted(c)), mods - KeyModifiers::SHIFT)
        }
        KeyCode::BackTab => (KeyCode::BackTab, mods - KeyModifiers::SHIFT),
        KeyCode::Tab if mods.contains(KeyModifiers::SHIFT) => (KeyCode::BackTab, mods - KeyModifiers::SHIFT),
        code => (code, mods),
    }
}

/// Reads `ctrl+;`, `shift+tab`, `M`, `f5`, `ctrl+alt+p`.
pub fn parse_chord(spec: &str) -> Option<Chord> {
    let mut parts: Vec<&str> = spec.split('+').collect();
    // `ctrl++` ends in two empty parts: the key is the plus sign.
    let name = match parts.pop()? {
        "" if parts.last() == Some(&"") => {
            parts.pop();
            "+"
        }
        "" => return None,
        name => name,
    };
    let mut mods = KeyModifiers::NONE;
    for part in parts {
        mods |= match part.to_ascii_lowercase().as_str() {
            "shift" => KeyModifiers::SHIFT,
            "ctrl" | "control" => KeyModifiers::CONTROL,
            "alt" | "opt" | "meta" => KeyModifiers::ALT,
            "super" | "cmd" => KeyModifiers::SUPER,
            _ => return None,
        };
    }
    let mut chars = name.chars();
    let code = match (chars.next(), chars.next()) {
        (Some(c), None) => KeyCode::Char(c),
        _ => match name.to_ascii_lowercase().as_str() {
            "enter" | "return" => KeyCode::Enter,
            "esc" | "escape" => KeyCode::Esc,
            "tab" => KeyCode::Tab,
            "space" => KeyCode::Char(' '),
            "backspace" => KeyCode::Backspace,
            "delete" | "del" => KeyCode::Delete,
            "insert" => KeyCode::Insert,
            "up" => KeyCode::Up,
            "down" => KeyCode::Down,
            "left" => KeyCode::Left,
            "right" => KeyCode::Right,
            "home" => KeyCode::Home,
            "end" => KeyCode::End,
            "pageup" | "pgup" => KeyCode::PageUp,
            "pagedown" | "pgdn" => KeyCode::PageDown,
            lower => KeyCode::F(lower.strip_prefix('f')?.parse().ok().filter(|n| (1..=12).contains(n))?),
        },
    };
    Some(canonical(&KeyEvent::new(code, mods)))
}

/// A plain character, with shift folded into it (`G`, `$`).
fn plain(key: &KeyEvent) -> Option<char> {
    match canonical(key) {
        (KeyCode::Char(c), mods) if mods.is_empty() => Some(c),
        _ => None,
    }
}

fn ctrl(key: &KeyEvent) -> Option<char> {
    match canonical(key) {
        (KeyCode::Char(c), KeyModifiers::CONTROL) => Some(c.to_ascii_lowercase()),
        _ => None,
    }
}

/// A command of normal mode: its id in `keys.toml`, its name in the palette, its default key and what it does.
/// A key is one character or two (`tc`), with nothing between them.
pub struct Command {
    pub id: &'static str,
    pub name: &'static str,
    pub key: &'static str,
    pub action: Action,
}

const fn cmd(id: &'static str, name: &'static str, key: &'static str, action: Action) -> Command {
    Command { id, name, key, action }
}

/// Every command, in the order the palette lists them. The letters group them:
/// `s` searches, `g` sets what the sidebar shows, `a` adds, `d` deletes, `y`
/// copies, `r` resizes, rearranges and renames, and single keys move.
pub const COMMANDS: &[Command] = &[
    cmd("search_all", "Search: everything", "sa", Action::SearchAll),
    cmd("search_agents", "Search: agents, most urgent first", "sh", Action::Agents),
    cmd("search_projects", "Search: spaces, last used first", "sr", Action::Spaces),
    cmd("scope_all", "Scope: every space", "ga", Action::ScopeAll),
    cmd("scope_projects", "Scope: pick projects", "gp", Action::ScopeProjects),
    cmd("search_spaces", "Search: spaces by machine", "ss", Action::Goto),
    cmd("search_keys", "Search: keys and commands", "sk", Action::SearchKeys),
    cmd("settings", "Settings: keys", ",", Action::Settings),
    cmd("next_agent", "Agent: next that waits", "n", Action::NextAttention),
    cmd("previous_agent", "Agent: previous that waits", "p", Action::PreviousAttention),
    cmd("agent_next", "Agent: next in the sidebar", "J", Action::StepAgent { forward: true }),
    cmd("agent_previous", "Agent: previous in the sidebar", "K", Action::StepAgent { forward: false }),
    cmd("agent_back", "Agent: back, to the agent visited before", "H", Action::AgentHistory { forward: false }),
    cmd("agent_forward", "Agent: forward, to the agent visited after", "L", Action::AgentHistory { forward: true }),
    cmd("pin_agent", "Agent: pin or unpin", "m", Action::PinAgent),
    cmd("alternate", "Previous place", "", Action::Alternate),
    cmd("back", "Back: the place visited before", "h", Action::Back),
    cmd("forward", "Forward: the place visited after", "l", Action::Forward),
    cmd("next_space", "Space: next", "j", Action::NextSpace),
    cmd("previous_space", "Space: previous", "k", Action::PreviousSpace),
    cmd("next_group", "Space: next machine", "}", Action::NextGroup),
    cmd("previous_group", "Space: previous machine", "{", Action::PreviousGroup),
    cmd("move_space_down", "Space: move down in the list", "", Action::MoveSpace { down: true }),
    cmd("move_space_up", "Space: move up in the list", "", Action::MoveSpace { down: false }),
    cmd("new_space", "Space: add, in this folder and on this machine", "as", Action::NewSpace),
    cmd("new_global_space", "Space: add in another folder, with a form", "", Action::NewSpaceIn),
    cmd("new_machine_space", "Space: add on a machine you pick, in its home folder", "", Action::NewSpaceOn),
    cmd("new_worktree", "Space: add a git worktree of this repository", "aw", Action::NewWorktree),
    cmd("rename_space", "Space: rename", "rs", Action::RenameSpace),
    cmd("remove_space", "Space: close", "dw", Action::RemoveSpace),
    cmd("remove_worktree", "Space: close and delete its worktree", "dx", Action::RemoveWorktree),
    cmd("copy_info", "Copy: where this pane is, for an agent", "yy", Action::CopyInfo),
    cmd("copy_folder", "Copy: the folder of this pane", "yf", Action::CopyFolder),
    cmd("add_machine", "Machine: add", "", Action::AddMachine),
    cmd("machine_icons", "Machine: icons", "", Action::MachineIcons),
    cmd("connect_machine", "Machine: reconnect", "", Action::ConnectMachine),
    cmd("remove_machine", "Machine: remove", "", Action::RemoveMachine),
    cmd("next_tab", "Tab: next", "]", Action::NextTab),
    cmd("previous_tab", "Tab: previous", "[", Action::PreviousTab),
    cmd("new_tab", "Tab: add", "at", Action::NewTab),
    cmd("rename_tab", "Tab: rename", "rt", Action::RenameTab),
    cmd("close_tab", "Tab: close", "dt", Action::CloseTab),
    cmd("focus_left", "Pane: focus left", "", Action::Focus(Direction::Left)),
    cmd("focus_down", "Pane: focus down", "", Action::Focus(Direction::Down)),
    cmd("focus_up", "Pane: focus up", "", Action::Focus(Direction::Up)),
    cmd("focus_right", "Pane: focus right", "", Action::Focus(Direction::Right)),
    cmd("split_right", "Pane: add to the right", "al", Action::Split(Direction::Right)),
    cmd("split_down", "Pane: add below", "aj", Action::Split(Direction::Down)),
    cmd("split_left", "Pane: add to the left", "ah", Action::Split(Direction::Left)),
    cmd("split_up", "Pane: add above", "ak", Action::Split(Direction::Up)),
    cmd("move_left", "Pane: move left", "rH", Action::SwapPane(Direction::Left)),
    cmd("move_down", "Pane: move down", "rJ", Action::SwapPane(Direction::Down)),
    cmd("move_up", "Pane: move up", "rK", Action::SwapPane(Direction::Up)),
    cmd("move_right", "Pane: move right", "rL", Action::SwapPane(Direction::Right)),
    cmd("resize_left", "Pane: resize left", "rh", Action::Resize(Direction::Left)),
    cmd("resize_down", "Pane: resize down", "rj", Action::Resize(Direction::Down)),
    cmd("resize_up", "Pane: resize up", "rk", Action::Resize(Direction::Up)),
    cmd("resize_right", "Pane: resize right", "rl", Action::Resize(Direction::Right)),
    cmd("zoom", "Pane: zoom", "z", Action::Zoom),
    cmd("close_pane", "Pane: close", "dd", Action::ClosePane),
    cmd("sidebar", "Sidebar: show or hide", "e", Action::ToggleSidebar),
    cmd("sidebar_wider", "Sidebar: wider", "re", Action::SidebarWidth { wider: true }),
    cmd("sidebar_narrower", "Sidebar: narrower", "rE", Action::SidebarWidth { wider: false }),
    cmd("actions", "Actions: pick one from the config", "q", Action::Actions),
    cmd("visual", "Copy text: visual mode", "v", Action::Enter(Mode::Visual)),
    cmd("visual_search", "Visual: search the pane, up from the bottom", "/", Action::Search { forward: false }),
    cmd("visual_links", "Visual: open a URL or file on screen", "f", Action::Links),
    cmd("visual_yank", "Visual: copy the line of the pane's cursor", "yl", Action::Yank),
    cmd("nvim_ready", "Neovim: keep ready in this space", "", Action::ToggleNvimReady),
    cmd("nvim_close", "Neovim: close", "", Action::CloseNvim),
    cmd("commands", "Commands: every command by name", " ", Action::Palette),
    cmd("input", "Input mode", "i", Action::Enter(Mode::Input)),
    cmd("normal", "Normal mode", "", Action::Enter(Mode::Normal)),
    cmd("help", "Help: keys", "?", Action::ToggleHelp),
    cmd("quit", "Quit koalaty", "Q", Action::Quit),
];

/// The second command for the key settings an earlier koalaty had. Its key in a key file goes to `settings`.
const SETTINGS_TWIN: &str = "settings_keys";

/// Commands an earlier koalaty had. A key file that names one still loads.
const RETIRED: [&str; 8] = [
    SETTINGS_TWIN,
    "project_settings",
    "new_checkout",
    "go_global",
    "search_globals",
    "new_project",
    "import_project",
    "search_workspaces",
];

/// A key as the settings and `keys.toml` write it: `t c`, `space`, `}`.
pub fn show_keys(keys: &str) -> String {
    let named = |c: char| if c == ' ' { "space".to_string() } else { c.to_string() };
    keys.chars().map(named).collect::<Vec<_>>().join(" ")
}

/// Reads what `show_keys` writes. None for more than two keys or a word that is no key.
pub fn parse_keys(text: &str) -> Option<String> {
    let key = |word: &str| match (word, word.chars().count()) {
        ("space", _) => Some(' '),
        (_, 1) => word.chars().next(),
        _ => None,
    };
    let keys: Option<String> = text.split_whitespace().map(key).collect();
    keys.filter(|keys| keys.chars().count() <= 2)
}

/// The key of every command of normal mode: the defaults, with the changes from `keys.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keymap {
    /// One entry per `COMMANDS` entry. Empty for a command without a key.
    keys: Vec<String>,
}

impl Default for Keymap {
    fn default() -> Keymap {
        Keymap { keys: COMMANDS.iter().map(|c| c.key.to_string()).collect() }
    }
}

impl Keymap {
    /// The defaults with `changes` applied: command id to key, as `keys.toml` holds them.
    /// The first change that cannot be made is an error.
    #[cfg(test)]
    pub fn with(changes: &std::collections::BTreeMap<String, String>) -> Result<Keymap, String> {
        let (map, flaws) = Keymap::with_flaws(changes);
        match flaws.into_iter().next() {
            Some((_, why)) => Err(why),
            None => Ok(map),
        }
    }

    /// The defaults with every change of `changes` that can be made, and the
    /// ones that cannot: the command's id and why. Such a command keeps its
    /// default key, or has none when another command took that.
    pub fn with_flaws(changes: &std::collections::BTreeMap<String, String>) -> (Keymap, Vec<(String, String)>) {
        let mut map = Keymap::default();
        let mut flaws = Vec::new();
        // Free the keys first, so two commands can trade theirs.
        let mut wanted = Vec::new();
        for (id, text) in changes {
            // An earlier koalaty had the key settings as two commands. A key the file gives the second one is
            // a key of the one that is left, unless the file names that one too.
            let settings = "settings".to_string();
            let id = if id == SETTINGS_TWIN && !changes.contains_key(&settings) { &settings } else { id };
            // A key file may still name a command an earlier koalaty had.
            if RETIRED.contains(&id.as_str()) {
                continue;
            }
            let Some(index) = COMMANDS.iter().position(|c| c.id == id) else {
                flaws.push((id.clone(), format!("no command {id:?}")));
                continue;
            };
            let Some(keys) = parse_keys(text) else {
                flaws.push((id.clone(), format!("{id}: {text:?} is not a key or two")));
                continue;
            };
            map.keys[index].clear();
            wanted.push((index, keys));
        }
        let mut refused = Vec::new();
        for (index, keys) in wanted {
            if let Err(why) = map.set(index, &keys) {
                flaws.push((COMMANDS[index].id.to_string(), why));
                refused.push(index);
            }
        }
        for index in refused {
            let _ = map.set(index, COMMANDS[index].key);
        }
        (map, flaws)
    }

    /// What differs from the defaults, as `keys.toml` holds it.
    pub fn changes(&self) -> std::collections::BTreeMap<String, String> {
        let changed = COMMANDS.iter().zip(&self.keys).filter(|(command, keys)| command.key != keys.as_str());
        changed.map(|(command, keys)| (command.id.to_string(), show_keys(keys))).collect()
    }

    pub fn keys(&self, index: usize) -> &str {
        self.keys.get(index).map_or("", String::as_str)
    }

    /// The key of the command that does `action`, as the help shows it. Empty without one.
    pub fn key_of(&self, action: Action) -> String {
        let index = COMMANDS.iter().position(|c| c.action == action);
        index.map_or(String::new(), |index| show_keys(self.keys(index)))
    }

    /// Gives a command a key, or none with an empty one. Refuses a key that another command has or starts with.
    pub fn set(&mut self, index: usize, keys: &str) -> Result<(), String> {
        let mut chars = keys.chars();
        let first = chars.next();
        if chars.nth(1).is_some() {
            return Err("a key is one or two characters".into());
        }
        if first.is_some_and(|c| c.is_ascii_digit()) {
            return Err("digits go to tabs".into());
        }
        for (other, taken) in self.keys.iter().enumerate().filter(|(other, taken)| *other != index && !taken.is_empty())
        {
            // `t` cannot be a command while `tc` is one, and the other way round.
            let clash =
                !keys.is_empty() && (taken == keys || taken.starts_with(keys) || keys.starts_with(taken.as_str()));
            if clash {
                return Err(format!("{} is taken by {}", show_keys(taken), COMMANDS[other].name));
            }
        }
        self.keys[index] = keys.to_string();
        Ok(())
    }

    fn find(&self, keys: &str) -> Option<Action> {
        let index = self.keys.iter().position(|k| !k.is_empty() && k == keys)?;
        Some(COMMANDS[index].action)
    }

    /// Whether `c` starts a two-key command.
    fn starts(&self, c: char) -> bool {
        self.keys.iter().any(|k| k.chars().count() == 2 && k.starts_with(c))
    }
}

/// Normal mode. `pending` holds the first key of a two-key command (`tc`, `rh`).
/// The any-mode layer runs the same keys, so a key means one thing everywhere.
pub fn normal(map: &Keymap, key: &KeyEvent, pending: &mut Option<char>) -> Action {
    let before = pending.take();
    // Half a page of the pane, in normal mode still.
    match ctrl(key).filter(|_| before.is_none()) {
        Some('u') => return Action::ScrollPane { up: true },
        Some('d') => return Action::ScrollPane { up: false },
        _ => {}
    }
    let Some(c) = plain(key) else { return Action::None };
    match before {
        // A digit alone is that tab of the space.
        None if ('1'..='9').contains(&c) => Action::GoToTab(c as usize - '1' as usize),
        Some(first) => {
            let action = map.find(&format!("{first}{c}")).unwrap_or(Action::None);
            // Resize goes again and again until another key.
            if matches!(action, Action::Resize(_) | Action::SidebarWidth { .. }) {
                *pending = Some(first);
            }
            action
        }
        None => match map.find(&c.to_string()) {
            Some(action) => action,
            None => {
                if map.starts(c) {
                    *pending = Some(c);
                }
                Action::None
            }
        },
    }
}

/// The keys of visual mode as the `?` help lists them. They are fixed, so they are written out here, next to
/// `visual`, which runs them. Keys after a `ctrl+` one are with ctrl too. A test presses every one of them.
pub const VISUAL_HELP: [(&str, &str); 8] = [
    ("h j k l w b e 0 ^ $", "move"),
    ("zt zz zb gg G", "top, middle, bottom of the pane, first, last line"),
    ("ctrl+u d y e", "scroll. full-screen programs scroll themselves"),
    ("v V o", "select, lines, other end"),
    ("y", "yank selection or line"),
    ("/ ? n N", "search forward, back, next, previous"),
    ("f gd", "open a link or file: list, under cursor"),
    ("esc q", "drop selection, leave"),
];

/// Visual mode. `pending` holds the first key of a two-key command (`gg`).
pub fn visual(key: &KeyEvent, pending: &mut Option<char>) -> Action {
    let before = pending.take();
    if let Some(c) = ctrl(key) {
        return match c {
            'u' => Action::Move(Motion::HalfPageUp),
            'd' => Action::Move(Motion::HalfPageDown),
            'y' => Action::Move(Motion::LineUp),
            'e' => Action::Move(Motion::LineDown),
            _ => Action::None,
        };
    }
    match key.code {
        KeyCode::Esc => return Action::Cancel,
        KeyCode::Left => return Action::Move(Motion::Left),
        KeyCode::Right => return Action::Move(Motion::Right),
        KeyCode::Up => return Action::Move(Motion::Up),
        KeyCode::Down => return Action::Move(Motion::Down),
        KeyCode::PageUp => return Action::Move(Motion::PageUp),
        KeyCode::PageDown => return Action::Move(Motion::PageDown),
        KeyCode::Home => return Action::Move(Motion::LineStart),
        KeyCode::End => return Action::Move(Motion::LineEnd),
        _ => {}
    }
    match (before, plain(key)) {
        (Some('g'), Some('g')) => Action::Move(Motion::Top),
        (Some('g'), Some('d')) => Action::OpenHere,
        // The cursor to the top, the middle or the bottom of the pane.
        (Some('z'), Some('t')) => Action::Move(Motion::ScreenTop),
        (Some('z'), Some('z')) => Action::Move(Motion::ScreenMiddle),
        (Some('z'), Some('b')) => Action::Move(Motion::ScreenBottom),
        (_, Some(first @ ('g' | 'z'))) => {
            *pending = Some(first);
            Action::None
        }
        (_, Some('h')) => Action::Move(Motion::Left),
        (_, Some('j')) => Action::Move(Motion::Down),
        (_, Some('k')) => Action::Move(Motion::Up),
        (_, Some('l')) => Action::Move(Motion::Right),
        (_, Some('w')) => Action::Move(Motion::WordForward),
        (_, Some('b')) => Action::Move(Motion::WordBack),
        (_, Some('e')) => Action::Move(Motion::WordEnd),
        (_, Some('0')) => Action::Move(Motion::LineStart),
        (_, Some('^')) => Action::Move(Motion::FirstNonBlank),
        (_, Some('$')) => Action::Move(Motion::LineEnd),
        (_, Some('G')) => Action::Move(Motion::Bottom),
        (_, Some('v')) => Action::ToggleSelection { linewise: false },
        (_, Some('V')) => Action::ToggleSelection { linewise: true },
        (_, Some('o')) => Action::SwapEnds,
        (_, Some('y')) => Action::Yank,
        (_, Some('i')) => Action::Enter(Mode::Input),
        (_, Some('q')) => Action::Enter(Mode::Normal),
        (_, Some('/')) => Action::Search { forward: true },
        (_, Some('?')) => Action::Search { forward: false },
        (_, Some('n')) => Action::SearchNext { reverse: false },
        (_, Some('N')) => Action::SearchNext { reverse: true },
        (_, Some('f')) => Action::Links,
        _ => Action::None,
    }
}

/// `GhosttyKey` value and unshifted character for keys on a US layout
/// (vendor/ghostty/include/ghostty/vt/key/event.h).
fn key_code(c: char) -> Option<(i32, char)> {
    let lower = c.to_ascii_lowercase();
    Some(match lower {
        'a'..='z' => (20 + (lower as i32 - 'a' as i32), lower),
        '0'..='9' => (6 + (lower as i32 - '0' as i32), lower),
        '`' => (1, '`'),
        '\\' => (2, '\\'),
        '[' => (3, '['),
        ']' => (4, ']'),
        ',' => (5, ','),
        '=' => (16, '='),
        '-' => (46, '-'),
        '.' => (47, '.'),
        '\'' => (48, '\''),
        ';' => (49, ';'),
        '/' => (50, '/'),
        ' ' => (63, ' '),
        _ => return None,
    })
}

/// The bytes a key press sends to the program, in the keyboard modes it set.
pub fn encode(screen: &Terminal, key: &KeyEvent) -> Vec<u8> {
    let mut mods = 0u16;
    for (flag, bit) in
        [(KeyModifiers::SHIFT, 1), (KeyModifiers::CONTROL, 2), (KeyModifiers::ALT, 4), (KeyModifiers::SUPER, 8)]
    {
        if key.modifiers.contains(flag) {
            mods |= bit;
        }
    }
    let named = |code: i32| screen.encode_key(code, mods, "", 0);
    match key.code {
        KeyCode::Char(c) => {
            let chord = mods & (2 | 4 | 8) != 0;
            match key_code(c) {
                Some((code, unshifted)) => {
                    // Shift reported apart from the key: the text is still the shifted character.
                    let typed = if mods & 1 != 0 { shifted(c) } else { c };
                    let text = if chord { String::new() } else { typed.to_string() };
                    screen.encode_key(code, mods, &text, unshifted as u32)
                }
                // Not a key the encoder knows by position: `!`, `é`, an emoji.
                None if mods & (2 | 8) != 0 => Vec::new(),
                None => {
                    let mut out = if mods & 4 != 0 { vec![0x1b] } else { Vec::new() };
                    out.extend(c.to_string().as_bytes());
                    out
                }
            }
        }
        KeyCode::Enter => named(58),
        KeyCode::Tab => named(64),
        KeyCode::BackTab => screen.encode_key(64, mods | 1, "", 0),
        KeyCode::Backspace => named(53),
        KeyCode::Esc => named(120),
        KeyCode::Delete => named(68),
        KeyCode::End => named(69),
        KeyCode::Home => named(71),
        KeyCode::Insert => named(72),
        KeyCode::PageDown => named(73),
        KeyCode::PageUp => named(74),
        KeyCode::Down => named(75),
        KeyCode::Left => named(76),
        KeyCode::Right => named(77),
        KeyCode::Up => named(78),
        KeyCode::F(n @ 1..=12) => named(120 + n as i32),
        _ => Vec::new(),
    }
}

/// The bytes a configured key sends, as if it had been pressed.
pub fn encode_chord(screen: &Terminal, chord: Chord) -> Vec<u8> {
    encode(screen, &KeyEvent::new(chord.0, chord.1))
}

/// Pasted text as the program expects it: bracketed when it asked for that,
/// with the escape character removed so the paste cannot end the bracket.
pub fn encode_paste(screen: &Terminal, text: &str) -> Vec<u8> {
    let clean: String = text.chars().filter(|c| *c != '\x1b').collect();
    if screen.dec_mode(2004) {
        format!("\x1b[200~{clean}\x1b[201~").into_bytes()
    } else {
        clean.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_of_the_second_settings_command_goes_to_the_one_that_is_left() {
        let file = |pairs: &[(&str, &str)]| pairs.iter().map(|(id, key)| (id.to_string(), key.to_string())).collect();
        let settings = |map: &Keymap| map.key_of(Action::Settings);
        // An earlier koalaty had `settings` on `,` and `settings_keys` without a key.
        let (map, flaws) = Keymap::with_flaws(&file(&[("settings_keys", "g k")]));
        assert!(flaws.is_empty(), "{flaws:?}");
        assert_eq!(settings(&map), "g k");
        // Saved again, the file names the command there is.
        assert_eq!(map.changes(), file(&[("settings", "g k")]));
        // A file that names both keeps the key of `settings`, and the other line is passed over.
        let (map, flaws) = Keymap::with_flaws(&file(&[("settings", "g s"), ("settings_keys", "g k")]));
        assert!(flaws.is_empty(), "{flaws:?}");
        assert_eq!(settings(&map), "g s");
        // A key that cannot be given is named as the command's that is left, and its default stays.
        let (map, flaws) = Keymap::with_flaws(&file(&[("settings_keys", "a b c")]));
        assert_eq!((flaws.len(), flaws[0].0.as_str(), settings(&map).as_str()), (1, "settings", ","));
    }

    #[test]
    fn the_legacy_leave_key_is_what_a_plain_terminal_sends_for_it() {
        // Byte 0x1C, which is all such a terminal has for ctrl+\, reaches koalaty from crossterm as ctrl+4.
        assert!(is_legacy_leave((KeyCode::Char('4'), KeyModifiers::CONTROL)));
        assert!(is_legacy_leave((KeyCode::Char('\\'), KeyModifiers::CONTROL)));
        assert!(!is_legacy_leave((KeyCode::Char('4'), KeyModifiers::NONE)));
        assert!(!is_legacy_leave((KeyCode::Char('5'), KeyModifiers::CONTROL)));
    }

    #[test]
    fn the_shown_leave_key_is_one_the_terminal_can_send() {
        let ctrl = |c| (KeyCode::Char(c), KeyModifiers::CONTROL);
        // With the protocol every key arrives, so the configured one is named.
        assert_eq!(shown_leave(ctrl(';'), true), ctrl(';'));
        assert_eq!(shown_leave(ctrl('g'), true), ctrl('g'));
        // Without it: a key such a terminal sends is named, any other gives way to ctrl+\.
        assert_eq!(shown_leave(ctrl('g'), false), ctrl('g'));
        assert_eq!(shown_leave((KeyCode::F(5), KeyModifiers::NONE), false), (KeyCode::F(5), KeyModifiers::NONE));
        assert_eq!(
            shown_leave((KeyCode::Char('x'), KeyModifiers::ALT), false),
            (KeyCode::Char('x'), KeyModifiers::ALT)
        );
        for unsent in
            [ctrl(';'), ctrl('i'), ctrl('m'), (KeyCode::Char('g'), KeyModifiers::CONTROL | KeyModifiers::SHIFT)]
        {
            assert_eq!(shown_leave(unsent, false), LEAVE_INPUT_LEGACY);
        }
    }

    fn key(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, mods)
    }

    fn ch(c: char) -> KeyEvent {
        key(KeyCode::Char(c), KeyModifiers::NONE)
    }

    #[test]
    fn a_key_has_one_form_however_it_was_reported() {
        let ctrl = KeyModifiers::CONTROL;
        assert_eq!(parse_chord("ctrl+;"), Some((KeyCode::Char(';'), ctrl)));
        assert_eq!(canonical(&key(KeyCode::Char(';'), ctrl)), parse_chord("ctrl+;").unwrap());
        assert_eq!(canonical(&key(KeyCode::Char('4'), KeyModifiers::SHIFT)), (KeyCode::Char('$'), KeyModifiers::NONE));
        assert_eq!(canonical(&key(KeyCode::Char('m'), KeyModifiers::SHIFT)), parse_chord("M").unwrap());
        assert_eq!(canonical(&key(KeyCode::Char('M'), KeyModifiers::SHIFT)), parse_chord("shift+m").unwrap());
        assert_eq!(canonical(&key(KeyCode::BackTab, KeyModifiers::SHIFT)), parse_chord("shift+tab").unwrap());
        assert_eq!(parse_chord("ctrl++"), Some((KeyCode::Char('+'), ctrl)));
        assert_eq!(parse_chord("f5"), Some((KeyCode::F(5), KeyModifiers::NONE)));
        assert_eq!(parse_chord("ctrl+alt+p"), Some((KeyCode::Char('p'), ctrl | KeyModifiers::ALT)));
        for bad in ["", "ctrl+", "hyper+x", "f13", "word"] {
            assert_eq!(parse_chord(bad), None, "{bad}");
        }
    }

    #[test]
    fn normal_mode_maps_plain_keys() {
        let map = Keymap::default();
        let mut pending = None;
        assert_eq!(normal(&map, &ch('i'), &mut pending), Action::Enter(Mode::Input));
        assert_eq!(normal(&map, &ch('v'), &mut pending), Action::Enter(Mode::Visual));
        // h and l walk the visited places, a digit is a tab, and the capitals are for agents.
        assert_eq!(normal(&map, &ch('l'), &mut pending), Action::Forward);
        assert_eq!(normal(&map, &ch(']'), &mut pending), Action::NextTab);
        assert_eq!(normal(&map, &ch('3'), &mut pending), Action::GoToTab(2));
        assert_eq!(
            normal(&map, &key(KeyCode::Char('J'), KeyModifiers::SHIFT), &mut pending),
            Action::StepAgent { forward: true }
        );
        assert_eq!(
            normal(&map, &key(KeyCode::Char('H'), KeyModifiers::SHIFT), &mut pending),
            Action::AgentHistory { forward: false }
        );
        assert_eq!(normal(&map, &ch('k'), &mut pending), Action::PreviousSpace);
        assert_eq!(normal(&map, &ch(' '), &mut pending), Action::Palette);
        assert_eq!(normal(&map, &ch('q'), &mut pending), Action::Actions);
        assert_eq!(normal(&map, &key(KeyCode::Char('q'), KeyModifiers::SHIFT), &mut pending), Action::Quit);
        assert_eq!(normal(&map, &key(KeyCode::Char('['), KeyModifiers::SHIFT), &mut pending), Action::PreviousGroup);
        assert_eq!(normal(&map, &key(KeyCode::Char('c'), KeyModifiers::CONTROL), &mut pending), Action::None);
        // a adds, d deletes, y copies.
        let mut pair = |first: char, second: char| {
            assert_eq!(normal(&map, &ch(first), &mut pending), Action::None);
            normal(&map, &ch(second), &mut pending)
        };
        assert_eq!(
            (pair('a', 'k'), pair('a', 't'), pair('a', 's'), pair('a', 'n')),
            (Action::Split(Direction::Up), Action::NewTab, Action::NewSpace, Action::None)
        );
        // r rearranges with the capital letters, and resizes with the small ones.
        assert_eq!(
            (pair('r', 'H'), pair('r', 'L')),
            (Action::SwapPane(Direction::Left), Action::SwapPane(Direction::Right))
        );
        // ctrl+u and ctrl+d scroll the pane in normal mode. ctrl+b and ctrl+f do nothing.
        let held = |c: char| normal(&map, &key(KeyCode::Char(c), KeyModifiers::CONTROL), &mut None);
        assert_eq!(
            (held('u'), held('d'), held('b'), held('f')),
            (Action::ScrollPane { up: true }, Action::ScrollPane { up: false }, Action::None, Action::None)
        );
        // In visual mode z t, z z and z b put the cursor at the top, the middle and the bottom of the pane.
        let seen = |first: char, second: char| {
            let mut pending = None;
            visual(&ch(first), &mut pending);
            visual(&ch(second), &mut pending)
        };
        assert_eq!(
            (seen('z', 't'), seen('z', 'z'), seen('z', 'b')),
            (Action::Move(Motion::ScreenTop), Action::Move(Motion::ScreenMiddle), Action::Move(Motion::ScreenBottom))
        );
        assert_eq!(visual(&key(KeyCode::Char('M'), KeyModifiers::SHIFT), &mut None), Action::None);
        assert_eq!(
            (pair('d', 'd'), pair('d', 't'), pair('d', 'w'), pair('d', 'x')),
            (Action::ClosePane, Action::CloseTab, Action::RemoveSpace, Action::RemoveWorktree)
        );
        assert_eq!(
            (pair('y', 'y'), pair('y', 'f'), pair('y', 'l')),
            (Action::CopyInfo, Action::CopyFolder, Action::Yank)
        );
        // A second key that completes nothing drops the command.
        assert_eq!(pair('a', 'q'), Action::None);
        // Resize stays on until another key.
        assert_eq!(normal(&map, &ch('r'), &mut pending), Action::None);
        assert_eq!(normal(&map, &ch('h'), &mut pending), Action::Resize(Direction::Left));
        assert_eq!(normal(&map, &ch('h'), &mut pending), Action::Resize(Direction::Left));
        // So does the sidebar's width: r e e E.
        assert_eq!(normal(&map, &ch('e'), &mut pending), Action::SidebarWidth { wider: true });
        assert_eq!(normal(&map, &ch('e'), &mut pending), Action::SidebarWidth { wider: true });
        assert_eq!(
            normal(&map, &key(KeyCode::Char('E'), KeyModifiers::SHIFT), &mut pending),
            Action::SidebarWidth { wider: false }
        );
        assert_eq!(normal(&map, &key(KeyCode::Esc, KeyModifiers::NONE), &mut pending), Action::None);
        assert_eq!(normal(&map, &ch('h'), &mut pending), Action::Back);
        // s searches. g sets the sidebar's scope.
        assert_eq!(normal(&map, &ch('s'), &mut pending), Action::None);
        assert_eq!(normal(&map, &ch('a'), &mut pending), Action::SearchAll);
        assert_eq!(normal(&map, &ch('g'), &mut pending), Action::None);
        assert_eq!(normal(&map, &ch('p'), &mut pending), Action::ScopeProjects);
        assert_eq!(normal(&map, &ch('g'), &mut pending), Action::None);
        assert_eq!(normal(&map, &ch('a'), &mut pending), Action::ScopeAll);
        // g and a digit is no command.
        assert_eq!(normal(&map, &ch('g'), &mut pending), Action::None);
        assert_eq!(normal(&map, &ch('2'), &mut pending), Action::None);
    }

    #[test]
    fn keys_can_be_changed_and_clashes_are_refused() {
        let changes =
            |pairs: &[(&str, &str)]| pairs.iter().map(|(id, keys)| (id.to_string(), keys.to_string())).collect();
        // Two commands trade keys, and one moves to a free pair.
        let map = Keymap::with(&changes(&[("next_tab", "["), ("previous_tab", "]"), ("search_agents", "x")])).unwrap();
        let mut pending = None;
        assert_eq!(normal(&map, &ch('['), &mut pending), Action::NextTab);
        assert_eq!(normal(&map, &ch('x'), &mut pending), Action::Agents);
        assert_eq!(map.key_of(Action::NewTab), "a t");
        assert_eq!(map.changes(), changes(&[("next_tab", "["), ("previous_tab", "]"), ("search_agents", "x")]));
        assert_eq!(Keymap::with(&map.changes()).unwrap(), map);
        assert!(Keymap::default().changes().is_empty());
        // No two commands share a key, and a key cannot also start another.
        let error = |pairs: &[(&str, &str)]| Keymap::with(&changes(pairs)).unwrap_err();
        assert!(error(&[("zoom", "j")]).contains("taken by Space: next"));
        assert!(error(&[("zoom", "a")]).contains("taken by"));
        assert!(error(&[("zoom", "g")]).contains("taken by"));
        assert!(error(&[("zoom", "3")]).contains("tabs"));
        assert!(error(&[("zoom", "a b c")]).contains("not a key"));
        assert!(error(&[("nope", "x")]).contains("no command"));
        assert!(Keymap::with(&changes(&[("project_settings", "tg")])).is_ok());
        // A keys file with mistakes costs only those keys: the rest is applied, and what was refused keeps its default.
        let (kept, flaws) = Keymap::with_flaws(&changes(&[
            ("next_tab", "x"),
            ("zoom", "j"),
            ("nope", "x"),
            ("search_agents", "a b c"),
        ]));
        let ids: Vec<&str> = flaws.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["nope", "search_agents", "zoom"]);
        assert_eq!(kept.changes(), changes(&[("next_tab", "x")]));
        assert_eq!(
            (show_keys(" "), parse_keys("space"), parse_keys("t c")),
            ("space".into(), Some(" ".into()), Some("tc".into()))
        );
        // Every default is free of clashes.
        let mut fresh = Keymap::default();
        for (index, command) in COMMANDS.iter().enumerate() {
            fresh.set(index, command.key).unwrap();
        }
    }

    #[test]
    fn visual_mode_reads_vim_motions() {
        let mut pending = None;
        assert_eq!(visual(&ch('g'), &mut pending), Action::None);
        assert_eq!(visual(&ch('g'), &mut pending), Action::Move(Motion::Top));
        assert_eq!(visual(&key(KeyCode::Char('G'), KeyModifiers::SHIFT), &mut pending), Action::Move(Motion::Bottom));
        assert_eq!(visual(&key(KeyCode::Char('g'), KeyModifiers::SHIFT), &mut pending), Action::Move(Motion::Bottom));
        assert_eq!(visual(&ch('$'), &mut pending), Action::Move(Motion::LineEnd));
        assert_eq!(visual(&key(KeyCode::Char('4'), KeyModifiers::SHIFT), &mut pending), Action::Move(Motion::LineEnd));
        assert_eq!(
            visual(&key(KeyCode::Char('u'), KeyModifiers::CONTROL), &mut pending),
            Action::Move(Motion::HalfPageUp)
        );
        assert_eq!(
            visual(&key(KeyCode::Char('V'), KeyModifiers::SHIFT), &mut pending),
            Action::ToggleSelection { linewise: true }
        );
        assert_eq!(visual(&ch('y'), &mut pending), Action::Yank);
        assert_eq!(visual(&ch('/'), &mut pending), Action::Search { forward: true });
        assert_eq!(
            visual(&key(KeyCode::Char('/'), KeyModifiers::SHIFT), &mut pending),
            Action::Search { forward: false }
        );
        assert_eq!(visual(&ch('N'), &mut pending), Action::SearchNext { reverse: true });
        assert_eq!(visual(&ch('f'), &mut pending), Action::Links);
        assert_eq!(visual(&ch('g'), &mut pending), Action::None);
        assert_eq!(visual(&ch('d'), &mut pending), Action::OpenHere);
        assert_eq!(visual(&key(KeyCode::Esc, KeyModifiers::NONE), &mut pending), Action::Cancel);
    }

    #[test]
    fn every_key_the_help_lists_for_visual_mode_does_something() {
        for (keys, what) in VISUAL_HELP {
            let mut with_ctrl = false;
            for name in keys.split(' ') {
                let (ctrl, name) = match name.strip_prefix("ctrl+") {
                    Some(rest) => (true, rest),
                    None => (with_ctrl, name),
                };
                with_ctrl = ctrl;
                let mods = if ctrl { KeyModifiers::CONTROL } else { KeyModifiers::NONE };
                let presses: Vec<KeyEvent> = match name {
                    "esc" => vec![key(KeyCode::Esc, mods)],
                    name => name.chars().map(|c| key(KeyCode::Char(c), mods)).collect(),
                };
                let mut pending = None;
                let done: Vec<Action> = presses.iter().map(|press| visual(press, &mut pending)).collect();
                // Only the last key of a name runs something, and nothing is left waiting.
                let (last, first) = done.split_last().unwrap();
                assert!(*last != Action::None && pending.is_none(), "{name:?} of {keys:?} ({what}) does nothing");
                assert!(first.iter().all(|action| *action == Action::None), "{name:?} of {keys:?} runs twice");
            }
        }
    }

    #[test]
    fn keys_reach_the_program_as_a_terminal_would_send_them() {
        let mut screen = Terminal::new(80, 24, 0);
        let send = |screen: &Terminal, code, mods| String::from_utf8(encode(screen, &key(code, mods))).unwrap();
        assert_eq!(send(&screen, KeyCode::Char('a'), KeyModifiers::NONE), "a");
        assert_eq!(send(&screen, KeyCode::Char('A'), KeyModifiers::SHIFT), "A");
        assert_eq!(send(&screen, KeyCode::Char('a'), KeyModifiers::SHIFT), "A");
        assert_eq!(send(&screen, KeyCode::Char('!'), KeyModifiers::SHIFT), "!");
        assert_eq!(send(&screen, KeyCode::Char(';'), KeyModifiers::SHIFT), ":");
        assert_eq!(send(&screen, KeyCode::Char('\u{17e}'), KeyModifiers::NONE), "\u{17e}");
        assert_eq!(send(&screen, KeyCode::Char('c'), KeyModifiers::CONTROL), "\x03");
        assert_eq!(send(&screen, KeyCode::Char('x'), KeyModifiers::ALT), "\x1bx");
        assert_eq!(send(&screen, KeyCode::Enter, KeyModifiers::NONE), "\r");
        assert_eq!(send(&screen, KeyCode::Esc, KeyModifiers::NONE), "\x1b");
        assert_eq!(send(&screen, KeyCode::BackTab, KeyModifiers::SHIFT), "\x1b[Z");
        assert_eq!(String::from_utf8(encode_chord(&screen, parse_chord("shift+tab").unwrap())).unwrap(), "\x1b[Z");
        assert_eq!(send(&screen, KeyCode::Up, KeyModifiers::NONE), "\x1b[A");
        assert_eq!(send(&screen, KeyCode::F(5), KeyModifiers::NONE), "\x1b[15~");
        // A program that asked for the kitty keyboard gets kitty encodings.
        screen.write(b"\x1b[>1u");
        assert_eq!(send(&screen, KeyCode::Esc, KeyModifiers::NONE), "\x1b[27u");
        assert_eq!(send(&screen, KeyCode::Enter, KeyModifiers::SHIFT), "\x1b[13;2u");
    }

    #[test]
    fn pastes_are_bracketed_only_when_asked() {
        let mut screen = Terminal::new(80, 24, 0);
        assert_eq!(encode_paste(&screen, "a\nb"), b"a\rb");
        screen.write(b"\x1b[?2004h");
        assert_eq!(encode_paste(&screen, "a\nb\x1b[201~"), b"\x1b[200~a\nb[201~\x1b[201~");
    }
}
