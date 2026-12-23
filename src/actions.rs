//! What keys do: the commands of each mode, the dialogs they open, and the
//! background jobs those dialogs start.

use crate::app::{App, urgency};
use crate::complete::Complete;
use crate::config::{NVIM, quote};
use crate::info::GitInfo;
use crate::keys::{self, Action, Chord, Mode, Motion};
use crate::links::{self, Target};
use crate::modal::{Closed, Field, Intent, Item, Modal, Picker, TYPED};
use crate::ops::{self, Outcome, machine_label};
use crate::state::{Direction, LOCAL, Location, Node, Space, fresh_id, neighbor, qualify};
use crate::visual::{self, Scroll};
use anyhow::{Result, bail};
use base64::Engine;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use serde_json::json;
use std::collections::HashMap;
use std::future::Future;
use std::io::Write;
use std::time::Duration;

/// Something a background task finished.
pub enum Job {
    /// Work the user started.
    Work {
        label: String,
        result: Result<Outcome>,
    },
    Git {
        key: String,
        space: String,
        info: Option<GitInfo>,
    },
    /// An action's status line, for the slot `<action index>:<space id>`.
    Status {
        key: String,
        slot: String,
        text: String,
    },
    /// A read or write of a machine's layout document came back.
    Doc {
        machine: String,
        outcome: crate::sync::DocOutcome,
    },
    /// The clipboard's image reached a pane's machine: its path there, or why not.
    Pasted {
        pane: String,
        result: std::result::Result<String, String>,
    },
    /// A plugin's program sent something, or ended.
    Plugin(crate::plugins::host::Event),
}

/// Where the clipboard's image is saved: the login's runtime folder, which only the user can read, else the
/// temporary folder. On macOS that one is the user's own already.
fn paste_folder(runtime: Option<std::ffi::OsString>) -> std::path::PathBuf {
    let runtime = runtime.map(std::path::PathBuf::from).filter(|dir| dir.is_absolute() && dir.is_dir());
    runtime.unwrap_or_else(std::env::temp_dir)
}

/// Writes a new file that only the user can read. A file or a link that is there already is left alone: in a
/// folder others can write to, it may be theirs.
fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?.write_all(bytes)
}

/// The clipboard's image saved to a file of its own, when the clipboard
/// holds one. Koalaty reached over ssh cannot see the person's clipboard.
async fn clipboard_image() -> Option<std::path::PathBuf> {
    use tokio::process::Command;
    if std::env::var_os("SSH_CONNECTION").is_some() {
        return None;
    }
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    let path = paste_folder(std::env::var_os("XDG_RUNTIME_DIR")).join(format!("herdr-paste-{stamp}.png"));
    if cfg!(target_os = "macos") {
        // A screenshot is PNG. Some programs copy TIFF only, which sips converts.
        for (class, ext) in [("PNGf", "png"), ("TIFF", "tiff")] {
            let file = path.with_extension(ext);
            let script = format!(
                "set f to open for access POSIX file \"{}\" with write permission\nwrite (the clipboard as \u{ab}class {class}\u{bb}) to f\nclose access f",
                file.display()
            );
            let wrote =
                Command::new("osascript").args(["-e", &script]).output().await.is_ok_and(|out| out.status.success());
            let filled = std::fs::metadata(&file).is_ok_and(|meta| meta.len() > 0);
            if !(wrote && filled) {
                let _ = std::fs::remove_file(&file);
                continue;
            }
            if ext == "png" {
                return Some(file);
            }
            let converted =
                Command::new("sips").args(["-s", "format", "png"]).arg(&file).arg("--out").arg(&path).output().await;
            let _ = std::fs::remove_file(&file);
            return converted.is_ok_and(|out| out.status.success()).then_some(path);
        }
        return None;
    }
    let readers: [(&str, &[&str]); 2] =
        [("wl-paste", &["--type", "image/png"]), ("xclip", &["-selection", "clipboard", "-t", "image/png", "-o"])];
    for (program, args) in readers {
        let Ok(out) = Command::new(program).args(args).stdin(std::process::Stdio::null()).output().await else {
            continue;
        };
        if out.status.success() && out.stdout.starts_with(b"\x89PNG") && write_private(&path, &out.stdout).is_ok() {
            return Some(path);
        }
    }
    None
}

/// Sends a file to the machine of a terminal with `hc put`, as the Herdr app does. Returns its path there.
async fn put_file(address: String, file: std::path::PathBuf) -> std::result::Result<String, String> {
    let out = tokio::process::Command::new("hc")
        .args(["put", "--json", &address])
        .arg(&file)
        .output()
        .await
        .map_err(|e| e.to_string())?;
    let json = |bytes: &[u8]| serde_json::from_slice::<serde_json::Value>(bytes).unwrap_or_default();
    if let Some(path) = json(&out.stdout)["path"].as_str() {
        return Ok(path.to_string());
    }
    if let Some(why) = json(&out.stderr)["error"]["message"].as_str() {
        return Err(why.to_string());
    }
    let text = String::from_utf8_lossy(&out.stderr).trim().to_string();
    Err(if text.is_empty() { "hc put gave no path".to_string() } else { text })
}

/// A path as a shell word: quoted when it holds anything a shell reads.
fn shell_word(path: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+@:,%=".contains(c);
    if !path.is_empty() && path.chars().all(plain) {
        path.to_string()
    } else {
        format!("'{}'", path.replace('\'', "'\\''"))
    }
}

/// The icon a field holds: a hex code point such as `f233` or `U+F233`, or else the text itself.
fn icon_from(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let hex = text.trim_start_matches("U+").trim_start_matches("u+").trim_start_matches("0x");
    let coded =
        (hex.len() >= 4 && hex.chars().all(|c| c.is_ascii_hexdigit())).then(|| u32::from_str_radix(hex, 16).ok());
    Some(coded.flatten().and_then(char::from_u32).map_or_else(|| text.to_string(), String::from))
}

/// The chord of ctrl with a letter.
pub(crate) fn ctrl(letter: char) -> Chord {
    (KeyCode::Char(letter), KeyModifiers::CONTROL)
}

/// What a row of the palette runs.
enum Command {
    Do(Action),
    Overlay(String),
    /// A user action, by its place in the config.
    User(usize),
    Reload,
    Plugin(crate::plugins::Row),
}

/// Columns a key makes the sidebar wider or narrower by.
const SIDEBAR_STEP: u16 = 2;
/// Share of the split a resize key moves the border by.
const RESIZE_STEP: f32 = 0.05;

/// Puts `text` on the clipboard of the terminal koalaty runs in.
pub(crate) fn copy_to_clipboard(text: &str) -> Result<()> {
    let encoded = base64::engine::general_purpose::STANDARD.encode(text);
    let mut out = std::io::stdout();
    write!(out, "\x1b]52;c;{encoded}\x1b\\")?;
    out.flush()?;
    if cfg!(target_os = "macos") && std::env::var_os("SSH_CONNECTION").is_none() {
        use std::process::{Command, Stdio};
        if let Ok(mut child) = Command::new("pbcopy").stdin(Stdio::piped()).spawn() {
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(text.as_bytes())?;
            }
            child.wait()?;
        }
    }
    Ok(())
}

/// Whether the program draws on the alternate screen, which has no scrollback.
fn alternate_screen(vt: &crate::vt::Terminal) -> bool {
    [1049, 1047, 47].iter().any(|mode| vt.dec_mode(*mode))
}

/// What a terminal sends a full-screen program for scrolling `rows` (up is
/// negative) with the mouse over cell `at`, counted from 1: wheel events
/// when it reads the mouse, three rows each, else arrow keys when it asked
/// for those (alternate scroll). Empty when it takes neither.
fn wheel_bytes(vt: &crate::vt::Terminal, rows: i64, at: (u16, u16)) -> Vec<u8> {
    let up = rows < 0;
    if [1000, 1002, 1003].iter().any(|mode| vt.dec_mode(*mode)) {
        let button = if up { 64u16 } else { 65 };
        let event = if vt.dec_mode(1006) {
            format!("\x1b[<{button};{};{}M", at.0, at.1).into_bytes()
        } else {
            let byte = |n: u16| (32 + n).min(255) as u8;
            vec![0x1b, b'[', b'M', byte(button), byte(at.0), byte(at.1)]
        };
        return event.repeat((rows.unsigned_abs() as usize).div_ceil(3).max(1));
    }
    if vt.dec_mode(1007) {
        let arrow = if up { KeyCode::Up } else { KeyCode::Down };
        return keys::encode_chord(vt, (arrow, KeyModifiers::NONE)).repeat(rows.unsigned_abs() as usize);
    }
    Vec::new()
}

/// Opens a URL or a file with the program the system has for it.
fn open_outside(target: &str) -> Result<()> {
    use std::process::{Command, Stdio};
    let program = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let status =
        Command::new(program).arg(target).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status()?;
    if !status.success() {
        log_warn!("{program} ended with {status}");
        bail!("{program} could not open {target}");
    }
    Ok(())
}

/// Which of `words` name a file or folder on `machine`, each with the path
/// to open it by. A relative word is looked up in `folder`. `a/` and `b/`
/// before a path are a diff's, and go.
async fn existing(core: &crate::core::Core, machine: &str, folder: &str, words: &[String]) -> HashMap<String, String> {
    let mut found = HashMap::new();
    if words.is_empty() {
        return found;
    }
    let tries = |word: &str| -> Vec<String> {
        let bare = word.strip_prefix("a/").or_else(|| word.strip_prefix("b/"));
        [Some(word), bare].into_iter().flatten().map(String::from).collect()
    };
    if machine == LOCAL {
        let home = std::env::home_dir().unwrap_or_default();
        for word in words {
            for path in tries(word) {
                let full = match path.strip_prefix("~/") {
                    Some(rest) => home.join(rest),
                    None => std::path::Path::new(folder).join(&path),
                };
                if full.exists() {
                    found.insert(word.clone(), full.to_string_lossy().into_owned());
                    break;
                }
            }
        }
        return found;
    }
    // One line of output per file that is there: the word's number, then the path.
    let script = "n=0; for f; do n=$((n+1)); case \"$f\" in a/*|b/*) alt=${f#?/};; *) alt=;; esac; \
                  for p in \"$f\" \"$alt\"; do [ -n \"$p\" ] || continue; \
                  case \"$p\" in \"~/\"*) q=\"$HOME/${p#\\~/}\";; *) q=\"$p\";; esac; \
                  if [ -e \"$q\" ]; then printf '%s %s\\n' \"$n\" \"$p\"; break; fi; done; done";
    let mut argv = vec!["sh", "-c", script, "sh"];
    argv.extend(words.iter().map(String::as_str));
    let cwd = Some(folder).filter(|f| !f.is_empty());
    if let Ok(out) = ops::exec(core, machine, cwd, &argv, 20).await {
        for line in out.stdout.lines() {
            if let Some((n, path)) = line.split_once(' ')
                && let Some(word) = n.parse::<usize>().ok().and_then(|n| words.get(n.wrapping_sub(1)))
            {
                found.insert(word.clone(), path.to_string());
            }
        }
    }
    found
}

impl App {
    // ---- keys ----

    pub async fn on_key(&mut self, key: KeyEvent) -> Result<()> {
        self.release_message();
        let handled = self.key(key).await;
        self.record().await;
        handled
    }

    /// Notes the place the user ended up in, for back, forward and the finder's order.
    pub async fn record(&mut self) {
        if let Some(here) = self.state.location() {
            self.history.visit(here);
        }
        if self.state.touch_recent() {
            self.save().await;
        }
    }

    async fn key(&mut self, key: KeyEvent) -> Result<()> {
        self.plugins_saw_key();
        if let Some(modal) = &mut self.modal {
            let closed = modal.key(&key);
            self.on_modal(closed).await;
            self.suggest();
            return Ok(());
        }
        if self.panel_key(&key) {
            return Ok(());
        }
        let chord = keys::canonical(&key);
        if let Some(name) = self.config.overlays.iter().find(|o| o.key == chord).map(|o| o.name.clone()) {
            let toggled = self.toggle_overlay(&name).await;
            self.report(toggled);
            return Ok(());
        }
        // ctrl+v with an image on the clipboard, into a pane on another machine.
        if self.mode == Mode::Input && chord == ctrl('v') && self.paste_image().await {
            return Ok(());
        }
        // An overlay gets these keys itself.
        if !matches!(self.mode, Mode::Overlay | Mode::Visual) {
            // ctrl+h/j/k/l focus panes. Neovim in the pane keeps them while typing.
            if let (true, (KeyCode::Char(c @ ('h' | 'j' | 'k' | 'l')), KeyModifiers::CONTROL)) =
                (self.config.pane_focus, chord)
            {
                let direction = match c {
                    'h' => Direction::Left,
                    'j' => Direction::Down,
                    'k' => Direction::Up,
                    _ => Direction::Right,
                };
                let editor = self
                    .focus()
                    .and_then(|pane| self.term_of_pane(pane))
                    .is_some_and(|t| t.runs("nvim") || t.runs("vim"));
                let several =
                    self.state.active().and_then(Space::tab).is_some_and(|t| t.layout.panes().len() > 1 && !t.zoom);
                if self.mode == Mode::Normal || (several && !editor) {
                    self.focus_toward(direction).await;
                    return Ok(());
                }
            }
            // The layer: its modifiers with a key run that normal-mode key from any mode.
            match chord {
                // Ghostty sends ctrl+alt+digit as alt+digit.
                (KeyCode::Char(c @ '1'..='9'), mods)
                    if self.config.layer.is_some_and(|layer| mods == layer || mods == KeyModifiers::ALT) =>
                {
                    let done = self.perform(Action::GoToTab(c as usize - '1' as usize)).await;
                    self.report(done);
                    return Ok(());
                }
                // An action of the config on the same chord wins over the layer.
                (KeyCode::Char(c), mods)
                    if Some(mods) == self.config.layer
                        && self.user_action(chord, self.mode == Mode::Input).is_none()
                        && self.plugin_key(chord, self.mode == Mode::Input).is_none() =>
                {
                    if self.mode == Mode::Input {
                        self.set_mode(Mode::Normal);
                        self.one_shot = Some(Mode::Input);
                    }
                    return self.normal_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)).await;
                }
                _ => {}
            }
        }
        // The key that leaves input mode leaves visual mode too.
        let leave = chord == self.config.leave_input || (!self.kitty && keys::is_legacy_leave(chord));
        if self.mode == Mode::Visual && leave {
            self.set_mode(Mode::Normal);
            return Ok(());
        }
        match self.mode {
            Mode::Overlay => {
                if let Some(view) = &self.overlay {
                    let bytes = keys::encode(&view.vt, &key);
                    if !bytes.is_empty() {
                        self.core.input(view.channel, &bytes).await?;
                    }
                }
            }
            Mode::Input => {
                let legacy = !self.kitty && keys::is_legacy_leave(chord);
                if chord == self.config.leave_input || legacy {
                    self.set_mode(Mode::Normal);
                } else if let Some(index) = self.user_action(chord, true) {
                    let ran = self.run_user_action(index).await;
                    self.report(ran);
                } else if let Some(row) = self.plugin_key(chord, true) {
                    let ran = self.run_plugin_row(row).await;
                    self.report(ran);
                } else if let Some(view) = self.focused_view() {
                    let bytes = keys::encode(&view.vt, &key);
                    if !bytes.is_empty() {
                        self.core.input(view.channel, &bytes).await?;
                    }
                    // A plain enter in an agent's pane may send a message. Its status tells.
                    if self.config.normal_after_submit && chord == (KeyCode::Enter, KeyModifiers::NONE) {
                        let agent =
                            self.focus().and_then(|pane| self.term_of_pane(pane)).filter(|t| t.status.is_some());
                        self.submitted = agent.map(|t| (t.address.clone(), std::time::Instant::now()));
                    }
                } else if key.code == KeyCode::Enter {
                    self.retry_pane().await;
                }
            }
            Mode::Visual => {
                let action = keys::visual(&key, &mut self.pending);
                let done = self.perform(action).await;
                self.report(done);
            }
            Mode::Normal => return self.normal_key(key).await,
        }
        Ok(())
    }

    /// A key in normal mode. The layer sends its keys here too.
    async fn normal_key(&mut self, key: KeyEvent) -> Result<()> {
        let chord = keys::canonical(&key);
        if self.help {
            self.help = false;
        } else if let Some(index) = self.user_action(chord, false).filter(|_| self.pending.is_none()) {
            let ran = self.run_user_action(index).await;
            self.report(ran);
        } else if let Some(row) = self.plugin_key(chord, false).filter(|_| self.pending.is_none()) {
            let ran = self.run_plugin_row(row).await;
            self.report(ran);
        } else {
            let action = keys::normal(&self.config.keymap, &key, &mut self.pending);
            if action != Action::None {
                let done = self.perform(action).await;
                self.report(done);
            }
        }
        // The layer's key was for one command: back to where it was pressed.
        if let Some(mode) = self.one_shot.filter(|_| self.pending.is_none()) {
            self.one_shot = None;
            if self.mode == Mode::Normal {
                self.set_mode(mode);
            }
        }
        Ok(())
    }

    /// The configured action on this key for the focused pane, if any.
    fn user_action(&self, chord: Chord, input_mode: bool) -> Option<usize> {
        let term = self.focus().and_then(|pane| self.term_of_pane(pane));
        self.config.actions.iter().position(|a| {
            a.key == Some(chord)
                && (a.any_mode || !input_mode)
                && a.applies(&self.state.active().map(|s| self.space_name(s)).unwrap_or_default())
                && a.agent.as_ref().is_none_or(|agent| term.is_some_and(|t| t.runs(agent)))
        })
    }

    /// Types the action's text and presses its keys in the focused pane.
    async fn run_user_action(&mut self, index: usize) -> Result<()> {
        if self.plugin_action(index) {
            self.plugins_as_allowed()?;
        }
        let action = self.config.actions[index].clone();
        if let Some(line) = &action.run {
            self.run_in_tab(line, &action.name).await?;
        }
        if action.send.is_none() && action.keys.is_empty() {
            return Ok(());
        }
        let Some(view) = self.focused_view() else { bail!("no terminal to send to") };
        if let Some(text) = &action.send {
            self.core.input(view.channel, text.as_bytes()).await?;
            // Agents open a command menu as the text arrives; enter has to come after it.
            tokio::time::sleep(Duration::from_millis(60)).await;
            let enter = keys::encode_chord(&view.vt, (KeyCode::Enter, crossterm::event::KeyModifiers::NONE));
            self.core.input(view.channel, &enter).await?;
        }
        for chord in &action.keys {
            self.core.input(view.channel, &keys::encode_chord(&view.vt, *chord)).await?;
        }
        if !action.description.is_empty() {
            self.say(action.description);
        }
        Ok(())
    }

    /// Runs a shell line in a new tab of the visible space, with the
    /// folder's direnv environment. The tab stays until enter is pressed.
    async fn run_in_tab(&mut self, line: &str, name: &str) -> Result<()> {
        let Some(space) = self.state.active_space.clone() else { bail!("no space to run it in") };
        let quoted = quote(line);
        let wrapped = format!(
            "if [ -f .envrc ] && command -v direnv >/dev/null 2>&1; then direnv exec . sh -c {quoted}; \
             else sh -c {quoted}; fi; printf '\\n[exit %s] enter closes this tab ' \"$?\"; read -r _"
        );
        self.new_tab(&space, Some(wrapped), name, true).await?;
        self.changed().await;
        self.set_mode(Mode::Input);
        Ok(())
    }

    // ---- places ----

    /// Goes to a place from the history or a mark.
    async fn jump(&mut self, place: Option<Location>, none: &str) -> Result<()> {
        let Some(place) = place else { bail!("{none}") };
        if !self.state.go_to(&place) {
            self.history.forget(|l| l.space == place.space);
            bail!("that space is gone");
        }
        self.activate(&place.space).await;
        self.refocus().await;
        Ok(())
    }

    /// What a tab is called: its name, or the program in its focused pane.
    pub fn tab_name(&self, space: &Space, index: usize) -> String {
        let tab = &space.tabs[index];
        if !tab.name.is_empty() {
            return tab.name.clone();
        }
        self.term_of_pane(&tab.focus).map_or("shell", |t| t.label()).to_string()
    }

    /// What an agent says it is doing: its terminal title without the spinner in front.
    pub(crate) fn agent_title(&self, pane: &str) -> String {
        let Some(term) = self.term_of_pane(pane).filter(|t| t.status.is_some()) else { return String::new() };
        let title = term.title.trim_start_matches(|c: char| !c.is_alphanumeric()).trim();
        // A folder, the program's own name or an address says nothing about the work.
        let path = term
            .title
            .trim_start_matches(|c: char| !c.is_alphanumeric() && c != '~' && c != '/')
            .starts_with(['~', '/']);
        let telling = !path
            && !title.contains('@')
            && !title.eq_ignore_ascii_case(&term.app)
            && !title.eq_ignore_ascii_case(term.agent())
            && title != term.label()
            && title != term.address;
        if telling { title.to_string() } else { String::new() }
    }

    /// Space ids, most recently used first, then the rest in sidebar order.
    pub(crate) fn spaces_by_recency(&self) -> Vec<&Space> {
        let mut order: Vec<&Space> = Vec::new();
        let recent = self.state.recent.iter().filter_map(|id| self.state.space(id));
        for space in recent.chain(self.state.ordered_spaces()) {
            if !order.iter().any(|s| s.id == space.id) {
                order.push(space);
            }
        }
        order
    }

    /// Every command with its key, in the order the palette lists them.
    fn commands(&self) -> Vec<(String, String, Command)> {
        let keymap = &self.config.keymap;
        let builtin = keys::COMMANDS.iter().enumerate();
        let mut all: Vec<(String, String, Command)> = builtin
            .map(|(index, c)| (c.name.to_string(), keys::show_keys(keymap.keys(index)), Command::Do(c.action)))
            .collect();
        all.push(("Config: reload".into(), String::new(), Command::Reload));
        for overlay in &self.config.overlays {
            let key = crate::ui::chord_name(overlay.key);
            all.push((format!("Show or hide {}", overlay.name), key, Command::Overlay(overlay.name.clone())));
        }
        for (index, action) in self.config.actions.iter().enumerate() {
            let name = if action.name.is_empty() { "action".to_string() } else { action.name.clone() };
            let key = action.key.map_or(String::new(), crate::ui::chord_name);
            all.push((format!("Action: {name}"), key, Command::User(index)));
        }
        all.extend(self.plugin_rows().into_iter().map(|(name, key, row)| (name, key, Command::Plugin(row))));
        all
    }

    /// The palette: every command by name, and the typed text as a shell line to run.
    fn open_palette(&mut self) {
        let commands = self.commands().into_iter().enumerate();
        let items =
            commands.map(|(index, (name, key, _))| Item { hint: key, ..Item::new(name, index.to_string()) }).collect();
        let mut picker = Picker::new("Commands", items, Intent::Command);
        picker.filter.hint = "a command, or a shell line to run in a new tab".into();
        picker.fallback = Some("Run in a new tab:".into());
        self.modal = Some(Modal::Picker(picker));
    }

    /// Every command with its key, to look one up by name or by key. Enter runs it.
    fn open_key_search(&mut self) {
        let commands = self.commands().into_iter().enumerate();
        let items =
            commands.map(|(index, (name, key, _))| Item { hint: key, ..Item::new(name, index.to_string()) }).collect();
        let mut picker = Picker::new("Keys", items, Intent::Command);
        picker.header = "     enter runs the command. Settings: keys changes a key".to_string();
        picker.filter.hint = "type a command or a key".into();
        self.modal = Some(Modal::Picker(picker));
    }

    /// The actions of the config, to pick one for the focused pane.
    fn open_actions(&mut self) {
        let commands =
            self.commands().into_iter().enumerate().filter(|(_, (_, _, command))| matches!(command, Command::User(_)));
        let items: Vec<Item> = commands
            .map(|(index, (name, key, _))| Item {
                hint: key,
                ..Item::new(name.trim_start_matches("Action: "), index.to_string())
            })
            .collect();
        if items.is_empty() {
            return self.say("the config has no actions");
        }
        self.modal = Some(Modal::Picker(Picker::new("Actions", items, Intent::Command)));
    }

    async fn run_command(&mut self, picked: &str) -> Result<()> {
        if let Some(line) = picked.strip_prefix(TYPED) {
            let name = line.split_whitespace().next().unwrap_or("run");
            return self.run_in_tab(line, name).await;
        }
        let Some((_, _, command)) = picked.parse().ok().and_then(|index: usize| self.commands().into_iter().nth(index))
        else {
            return Ok(());
        };
        match command {
            Command::Do(action) => self.perform(action).await,
            Command::Overlay(name) => self.toggle_overlay(&name).await,
            Command::User(index) => self.run_user_action(index).await,
            Command::Plugin(row) => self.run_plugin_row(row).await,
            Command::Reload => {
                let (config, problems) = crate::config::Config::load()?;
                self.config = config;
                self.config.dress();
                self.load_plugins(true);
                self.polls.clear();
                self.statuses.clear();
                self.sync_views().await;
                self.message = None;
                self.say_problems(&problems);
                if problems.is_empty() {
                    self.say("config reloaded");
                }
                Ok(())
            }
        }
    }

    /// Tries again to give the focused pane a terminal.
    async fn retry_pane(&mut self) {
        if let Some(pane) = self.focus().map(String::from)
            && self.pane_errors.remove(&pane).is_some()
        {
            self.sync_views().await;
        }
    }

    pub(crate) async fn perform(&mut self, action: Action) -> Result<()> {
        // The visual commands that normal mode has too start visual mode first.
        let visual = matches!(action, Action::Move(_) | Action::Search { .. } | Action::Links | Action::Yank);
        if visual && self.mode != Mode::Visual {
            self.set_mode(Mode::Visual);
        }
        match action {
            Action::None => {}
            Action::Enter(mode) => {
                self.set_mode(mode);
                if mode == Mode::Input {
                    self.retry_pane().await;
                }
            }
            Action::Quit => self.quit = true,
            Action::ToggleHelp => self.help = !self.help,
            Action::Focus(direction) => self.focus_toward(direction).await,
            Action::Split(direction) => {
                let Some(space) = self.state.active().filter(|s| s.tab().is_some()) else { bail!("no tab to split") };
                let (id, machine) = (space.id.clone(), space.machine.clone());
                let address = self.start_terminal(&id, None).await?;
                let (pane, column) = (qualify(&fresh_id("p"), &machine), qualify(&fresh_id("s"), &machine));
                let split = self.state.space_mut(&id).and_then(Space::tab_mut).is_some_and(|tab| {
                    let focus = tab.focus.clone();
                    let split = tab.layout.split(&focus, direction, Node::block(&pane, &address), &column);
                    if split {
                        (tab.focus, tab.zoom) = (pane.clone(), false);
                    }
                    split
                });
                if !split {
                    // The tab went while the terminal started: nothing shows it, so it ends.
                    let _ = self.core.call("terminal.kill", json!({"terminal": address})).await;
                    bail!("no pane to split");
                }
                self.changed().await;
                self.set_mode(Mode::Input);
            }
            Action::Resize(direction) => {
                if let Some(tab) = self.state.active_mut().and_then(Space::tab_mut) {
                    let focus = tab.focus.clone();
                    tab.layout.resize(&focus, direction, RESIZE_STEP);
                    self.changed().await;
                }
            }
            Action::Zoom => {
                if let Some(tab) = self.state.active_mut().and_then(Space::tab_mut) {
                    tab.zoom = !tab.zoom;
                    self.changed().await;
                }
            }
            Action::ClosePane => {
                if let Some(pane) = self.focus().map(String::from) {
                    self.close_panes(vec![pane]).await;
                }
            }
            Action::CloseTab => {
                let panes = self.state.active().and_then(Space::tab).map(|t| t.layout.panes());
                let panes: Vec<String> = panes.unwrap_or_default().into_iter().map(String::from).collect();
                self.close_panes(panes).await;
            }
            Action::RemoveSpace => {
                if let Some(space) = self.state.active() {
                    self.ask_remove_space(&space.id.clone());
                }
            }
            Action::CloseNvim => {
                if let Some(space) = self.state.active_space.clone() {
                    self.set_nvim_ready(&space, false).await?;
                }
            }
            Action::ToggleNvimReady => {
                if let Some(space) = self.state.active() {
                    let (id, ready) = (space.id.clone(), !space.nvim);
                    self.set_nvim_ready(&id, ready).await?;
                }
            }
            Action::NewTab => {
                if let Some(space) = self.state.active_space.clone() {
                    self.new_tab(&space, None, "", true).await?;
                    self.changed().await;
                    self.set_mode(Mode::Input);
                }
            }
            Action::NextTab | Action::PreviousTab => {
                if let Some(space) = self.state.active_mut().filter(|s| !s.tabs.is_empty()) {
                    let count = space.tabs.len();
                    let step = if action == Action::NextTab { 1 } else { count - 1 };
                    space.active_tab = (space.active_tab + step) % count;
                    self.changed().await;
                }
            }
            Action::GoToTab(index) => {
                if let Some(space) = self.state.active_mut().filter(|s| index < s.tabs.len()) {
                    space.active_tab = index;
                    self.changed().await;
                }
            }
            Action::RenameTab => {
                if let Some(tab) = self.state.active().and_then(Space::tab) {
                    let field = Field::new("Name", &tab.name, "empty shows the running program");
                    self.modal = Some(Modal::form("Rename tab", vec![field], Intent::RenameTab));
                }
            }
            Action::RenameSpace => {
                if let Some(space) = self.state.active() {
                    self.ask_rename_space(&space.id.clone());
                }
            }
            Action::NextSpace | Action::PreviousSpace => {
                let order = self.space_cycle();
                if !order.is_empty() {
                    let at = order.iter().position(|id| Some(id) == self.state.active_space.as_ref()).unwrap_or(0);
                    let step = if action == Action::NextSpace { 1 } else { order.len() - 1 };
                    self.activate(&order[(at + step) % order.len()].clone()).await;
                    self.refocus().await;
                }
            }
            Action::MoveSpace { down } => {
                if let Some(id) = self.state.active_space.clone() {
                    self.state.move_space(&id, down);
                    self.save().await;
                }
            }
            Action::NextGroup | Action::PreviousGroup => {
                let Some(active) = self.state.active() else { return Ok(()) };
                let groups = self.groups();
                if groups.len() < 2 {
                    bail!("every space is on one machine");
                }
                let at = groups.iter().position(|group| group.spaces.iter().any(|s| s.id == active.id)).unwrap_or(0);
                let step = if action == Action::NextGroup { 1 } else { groups.len() - 1 };
                let spaces = &groups[(at + step) % groups.len()].spaces;
                // The space last used there, or its first.
                let recent = self.state.recent.iter().find(|id| spaces.iter().any(|s| s.id == **id));
                let target = recent.cloned().unwrap_or_else(|| spaces[0].id.clone());
                self.activate(&target).await;
                self.refocus().await;
            }
            Action::SearchAll => self.open_search_all(),
            Action::Settings => self.open_key_settings(0),
            Action::SearchKeys => self.open_key_search(),
            Action::ConnectMachine | Action::RemoveMachine => {
                if self.machines.is_empty() {
                    bail!("there is no other machine");
                }
                let remove = action == Action::RemoveMachine;
                let items =
                    self.machines.iter().map(|m| Item::new(format!("{} ({})", m.name, m.state), m.name.clone()));
                let title = if remove { "Remove which machine?" } else { "Reconnect which machine?" };
                self.modal = Some(Modal::Picker(Picker::new(title, items.collect(), Intent::PickMachine { remove })));
            }
            Action::Palette => self.open_palette(),
            Action::Actions => self.open_actions(),
            Action::ToggleSidebar => {
                self.state.sidebar = !self.state.sidebar;
                self.changed().await;
            }
            Action::SidebarWidth { wider } => {
                let width = self.sidebar_width();
                let width = if wider { width + SIDEBAR_STEP } else { width.saturating_sub(SIDEBAR_STEP) };
                self.state.sidebar_width = Some(width.clamp(crate::config::SIDEBAR_MIN, crate::config::SIDEBAR_MAX));
                self.state.sidebar = true;
                self.changed().await;
            }
            Action::Goto => self.open_navigator(),
            Action::Spaces => self.open_spaces(),
            Action::Agents => self.open_agents(),
            Action::AddMachine => self.ask_add_machine(),
            Action::SwapPane(direction) => {
                let geometry = self.geometry();
                let rects: Vec<(String, Rect)> = geometry.panes.iter().map(|p| (p.id.clone(), p.outer)).collect();
                let Some(focus) = self.focus().map(String::from) else { return Ok(()) };
                let Some(other) = neighbor(&rects, &focus, direction) else { bail!("no pane on that side") };
                if let Some(tab) = self.state.active_mut().and_then(Space::tab_mut) {
                    tab.layout.swap(&focus, &other);
                }
                self.changed().await;
            }
            Action::PreviousAttention => self.next_attention(false).await?,
            Action::MachineIcons => self.ask_machine_icons(),
            Action::Alternate => {
                let place = self.history.alternate();
                self.jump(place, "no earlier place").await?;
            }
            Action::Back => {
                let place = self.history.back();
                self.jump(place, "at the oldest place").await?;
            }
            Action::Forward => {
                let place = self.history.forward();
                self.jump(place, "at the newest place").await?;
            }
            Action::NewSpaceIn => self.ask_new_space(LOCAL),
            Action::NewSpaceOn => {
                // With this machine alone there is nothing to pick.
                if self.machines.is_empty() {
                    return self.add_space(LOCAL.to_string(), String::new(), String::new(), "").await;
                }
                let mut items = vec![Item::new(machine_label(LOCAL), LOCAL)];
                items.extend(
                    self.machines.iter().map(|m| Item::new(format!("{} ({})", m.name, m.state), m.name.clone())),
                );
                self.modal =
                    Some(Modal::Picker(Picker::new("New space on which machine?", items, Intent::SpaceMachine)));
            }
            Action::NewSpace => {
                // Like the visible space: its folder, machine, command and Neovim. With nothing open, the home folder.
                let space = match self.state.active() {
                    Some(here) => Space {
                        machine: here.machine.clone(),
                        path: here.path.clone(),
                        command: here.command.clone(),
                        nvim: here.nvim,
                        ..Space::default()
                    },
                    None => Space {
                        path: std::env::home_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
                        ..Space::default()
                    },
                };
                let id = self.open_space(space).await?;
                self.activate(&id).await;
                self.refocus().await;
                self.set_mode(Mode::Input);
            }
            Action::NextAttention => self.next_attention(true).await?,
            Action::StepAgent { forward } => self.step_agent(forward).await?,
            Action::AgentHistory { forward } => {
                // The tabs that hold an agent.
                let tabs: Vec<String> = self
                    .agents()
                    .iter()
                    .filter_map(|agent| {
                        self.state
                            .find_pane(&agent.pane)
                            .and_then(|(space, tab)| space.tabs.get(tab))
                            .map(|tab| tab.id.clone())
                    })
                    .collect();
                let place = match forward {
                    true => self.history.forward_to(|place| tabs.contains(&place.tab)),
                    false => self.history.back_to(|place| tabs.contains(&place.tab)),
                };
                self.jump(
                    place,
                    if forward { "no agent visited after this place" } else { "no agent visited before this place" },
                )
                .await?;
            }
            Action::PinAgent => self.toggle_pin().await?,
            Action::ScopeAll => {
                self.state.scope.clear();
                self.save().await;
                self.say("the sidebar shows every space");
            }
            Action::ScopeProjects => self.open_projects(),
            Action::CopyInfo => {
                let text = self.pane_info()?;
                copy_to_clipboard(&text)?;
                self.say("copied where this pane is");
            }
            Action::CopyFolder => {
                let folder = self.pane_folder().await?;
                copy_to_clipboard(&folder)?;
                self.say(format!("copied {folder}"));
            }
            Action::NewWorktree => self.ask_new_worktree()?,
            Action::RemoveWorktree => self.ask_remove_worktree()?,
            Action::ScrollPane { up } => self.scroll_pane(up).await?,
            Action::Move(motion) => self.move_cursor(motion).await?,
            Action::ToggleSelection { linewise } => {
                let geometry = self.geometry();
                if let Some(visual) = &mut self.visual {
                    let region = geometry.region_at(visual.cursor.0, visual.cursor.1);
                    visual.toggle_selection(linewise, region);
                }
            }
            Action::SwapEnds => {
                if let Some(visual) = &mut self.visual {
                    visual.swap_ends();
                }
            }
            Action::Yank => self.yank(),
            Action::Search { forward } => {
                let (title, sign) = if forward { ("Search forward", "/") } else { ("Search back", "?") };
                let hint = match &self.last_search {
                    Some((last, _)) => format!("empty searches for {last} again"),
                    None => "lower case finds both cases".to_string(),
                };
                self.modal = Some(Modal::form(title, vec![Field::new(sign, "", &hint)], Intent::Search { forward }));
            }
            Action::SearchNext { reverse } => {
                let Some((needle, forward)) = self.last_search.clone() else {
                    bail!("nothing searched yet. / searches")
                };
                self.search(&needle, forward != reverse)?;
            }
            Action::Links => self.ask_link(false).await?,
            Action::OpenHere => self.ask_link(true).await?,
            Action::Cancel => match &mut self.visual {
                Some(visual) if visual.anchor.is_some() => visual.anchor = None,
                _ => self.set_mode(Mode::Normal),
            },
        }
        Ok(())
    }

    /// Saves the state and brings the screen in line with it.
    pub(crate) async fn changed(&mut self) {
        self.save().await;
        self.sync_views().await;
        self.refocus().await;
    }

    async fn focus_toward(&mut self, direction: Direction) {
        let geometry = self.geometry();
        let rects: Vec<(String, Rect)> = geometry.panes.iter().map(|p| (p.id.clone(), p.outer)).collect();
        let Some(focus) = self.focus().map(String::from) else { return };
        if let Some(next) = neighbor(&rects, &focus, direction) {
            if let Some(tab) = self.state.active_mut().and_then(Space::tab_mut) {
                tab.focus = next;
            }
            self.save().await;
            self.refocus().await;
        }
    }

    pub(crate) async fn close_panes(&mut self, panes: Vec<String>) {
        for pane in panes {
            match self.state.address_of(&pane).map(String::from) {
                // The core's `finished` event takes the pane out of its tab.
                Some(address) => {
                    let killed = self.core.call("terminal.kill", json!({"terminal": address})).await;
                    self.report(killed);
                }
                None => self.drop_pane(&pane).await,
            }
        }
    }

    // ---- overlays ----

    /// Shows a space's overlay program over the whole screen, or hides it again.
    async fn toggle_overlay(&mut self, name: &str) -> Result<()> {
        if self.mode == Mode::Overlay {
            if let Some(view) = self.overlay.take() {
                let _ = self.core.close(view.channel).await;
            }
            self.overlay_keys = None;
            self.mode = self.before_overlay;
            self.sync_views().await;
            self.refresh_info();
            // The key of another overlay switches to it.
            if self.overlay_name == name {
                return Ok(());
            }
        }
        let Some(space) = self.state.active_space.clone() else { bail!("no space to open {name} in") };
        if self.plugin_overlay(name) {
            self.plugins_as_allowed()?;
        }
        let address = self.ensure_overlay(&space, name).await?;
        let view = self.attach(&address, (self.size.0.max(1), self.size.1.max(1))).await?;
        self.core.focus(view.channel, true).await?;
        if name == NVIM
            && let Some(found) = self.state.space_mut(&space)
            && !found.nvim
        {
            found.nvim = true;
            self.save().await;
        }
        if self.mode == Mode::Visual {
            self.set_mode(Mode::Normal);
        }
        self.help = false;
        self.before_overlay = self.mode;
        self.overlay = Some(view);
        self.overlay_name = name.to_string();
        self.mode = Mode::Overlay;
        Ok(())
    }

    /// Marks a space nvim-ready and starts its Neovim, or ends its Neovim.
    async fn set_nvim_ready(&mut self, space: &str, ready: bool) -> Result<()> {
        let Some(found) = self.state.space_mut(space) else { bail!("no such space") };
        found.nvim = ready;
        let name = self.state.space(space).map(|found| self.space_name(found)).unwrap_or_default();
        self.save().await;
        if ready {
            self.ensure_overlay(space, NVIM).await?;
            self.say(format!("{name}: Neovim is loading in the background"));
            return Ok(());
        }
        let running: Vec<String> = self
            .terms
            .iter()
            .filter(|t| t.role.as_deref() == Some("nvim") && t.space.as_deref() == Some(space))
            .map(|t| t.address.clone())
            .collect();
        for address in &running {
            self.core.call("terminal.kill", json!({"terminal": address})).await?;
        }
        self.terms.retain(|t| !running.contains(&t.address));
        self.say(format!("{name}: closed Neovim"));
        Ok(())
    }

    // ---- pasting ----

    /// A program on another machine reads that machine's clipboard, so
    /// this one's image goes there as a file and its path is pasted, as in
    /// the Herdr app. False when there is nothing to send: a local pane,
    /// whose program reads the clipboard itself, or no image.
    async fn paste_image(&mut self) -> bool {
        let Some(pane) = self.focus().map(String::from) else { return false };
        let Some(address) = self.term_of_pane(&pane).map(|t| t.address.clone()) else { return false };
        let machine = crate::state::machine_of(&address).to_string();
        if machine == LOCAL {
            return false;
        }
        let Some(file) = clipboard_image().await else { return false };
        self.say(format!("sending the image to {machine}"));
        let done = self.jobs_tx.clone();
        tokio::spawn(async move {
            let result = put_file(address, file.clone()).await;
            let _ = std::fs::remove_file(&file);
            let _ = done.send(Job::Pasted { pane, result });
        });
        true
    }

    /// Pastes the path of a sent image into the pane it was sent for.
    async fn on_pasted(&mut self, pane: String, result: std::result::Result<String, String>) {
        let path = match result {
            Ok(path) => path,
            Err(why) => return self.say(format!("could not send the image: {why}")),
        };
        let Some(view) = self.views.get(&pane) else { return };
        let bytes = keys::encode_paste(&view.vt, &shell_word(&path));
        self.message = None;
        let sent = self.core.input(view.channel, &bytes).await;
        self.report(sent);
    }

    // ---- attention ----

    /// Jumps to the next pane whose agent is blocked, failed or finished.
    async fn next_attention(&mut self, forward: bool) -> Result<()> {
        let mut waiting: Vec<(u8, String)> = self
            .terms
            .iter()
            .filter(|t| urgency(t.shown()) >= 3)
            .filter_map(|t| Some((urgency(t.shown()), t.pane.clone()?)))
            .collect();
        waiting.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let here = waiting.iter().position(|(_, pane)| Some(pane.as_str()) == self.focus());
        let next = match here {
            Some(at) => waiting.get((at + if forward { 1 } else { waiting.len() - 1 }) % waiting.len()),
            None if forward => waiting.first(),
            None => waiting.last(),
        };
        let Some((_, pane)) = next.cloned() else { bail!("no agent is waiting") };
        self.go_to_pane(&pane).await;
        Ok(())
    }

    /// To the agent after or before the focused one in the sidebar's list, around the ends.
    async fn step_agent(&mut self, forward: bool) -> Result<()> {
        let shown: Vec<String> = self.shown_spaces().into_iter().map(|space| space.id.clone()).collect();
        let panes: Vec<String> =
            self.agents().into_iter().filter(|agent| shown.contains(&agent.space_id)).map(|agent| agent.pane).collect();
        let here = panes.iter().position(|pane| Some(pane.as_str()) == self.focus());
        let next = match here {
            Some(at) => panes.get((at + if forward { 1 } else { panes.len() - 1 }) % panes.len()),
            None if forward => panes.first(),
            None => panes.last(),
        };
        let Some(pane) = next.cloned() else { bail!("no agent is listed") };
        self.go_to_pane(&pane).await;
        Ok(())
    }

    pub(crate) async fn go_to_pane(&mut self, pane: &str) {
        let Some((space, tab)) = self.state.find_pane(pane).map(|(s, tab)| (s.id.clone(), tab)) else { return };
        if let Some(found) = self.state.space_mut(&space) {
            found.active_tab = tab;
            found.tabs[tab].focus = pane.to_string();
            found.tabs[tab].zoom = false;
        }
        self.activate(&space).await;
        self.refocus().await;
    }

    /// Scrolls the focused pane half a page, in normal mode. A full-screen
    /// program scrolls itself, as under the mouse wheel. Input mode shows the end again.
    async fn scroll_pane(&mut self, up: bool) -> Result<()> {
        let geometry = self.geometry();
        let Some(rect) = self.focus().and_then(|id| geometry.pane(id)).map(|pane| pane.content) else { return Ok(()) };
        let Some(view) = self.focus().map(String::from).and_then(|id| self.views.get_mut(&id)) else { return Ok(()) };
        let rows = (rect.height / 2).max(1) as i64 * if up { -1 } else { 1 };
        let (_, before) = view.vt.scroll_position();
        view.vt.scroll_by(rows as isize);
        view.forget_page();
        let (_, after) = view.vt.scroll_position();
        if before == after && alternate_screen(&view.vt) {
            let wheel = wheel_bytes(&view.vt, rows, (rect.width / 2 + 1, rect.height / 2 + 1));
            if !wheel.is_empty() {
                self.core.input(view.channel, &wheel).await?;
            }
        }
        Ok(())
    }

    // ---- visual mode ----

    async fn move_cursor(&mut self, motion: Motion) -> Result<()> {
        let geometry = self.geometry();
        let Some(visual) = &mut self.visual else { return Ok(()) };
        // A selection scrolls the pane it started in; a bare cursor, the pane under it.
        let at = if visual.anchor.is_some() { (visual.bounds.x, visual.bounds.y) } else { visual.cursor };
        let pane = geometry.pane_at(at.0, at.1);
        let rect = pane.map_or(Rect::default(), |p| p.content);
        let region = if visual.anchor.is_some() { visual.bounds } else { geometry.region_at(at.0, at.1) };
        let Some(mut scroll) = visual.apply(motion, &self.frame, rect, region) else { return Ok(()) };
        let mut wheel = Vec::new();
        let selecting = visual.anchor.is_some();
        let moved = match pane.and_then(|p| self.views.get_mut(&p.id)) {
            Some(view) => {
                let (_, before) = view.vt.scroll_position();
                match scroll {
                    Scroll::By(rows) => view.vt.scroll_by(rows as isize),
                    Scroll::Top => view.vt.scroll_to_row(0),
                    Scroll::Bottom => view.vt.scroll_to_bottom(),
                }
                view.forget_page();
                let (_, after) = view.vt.scroll_position();
                let moved = after as i64 - before as i64;
                // A full-screen program keeps no scrollback here: it scrolls itself, as in any terminal.
                // With a selection the cursor at the pane's edge scrolls it too.
                let paging = matches!(
                    motion,
                    Motion::HalfPageUp
                        | Motion::HalfPageDown
                        | Motion::PageUp
                        | Motion::PageDown
                        | Motion::LineUp
                        | Motion::LineDown
                ) || (selecting && matches!(motion, Motion::Up | Motion::Down));
                if let (true, 0, Scroll::By(rows)) = (paging && alternate_screen(&view.vt), moved, scroll) {
                    // The selection follows the rows by what stays on screen: one step at a
                    // time, and short enough that the pictures before and after share rows.
                    if selecting && visual.follow.as_ref().is_some_and(|follow| follow.waiting) {
                        return Ok(());
                    }
                    let rows = if selecting {
                        rows.clamp(-((rect.height / 3).max(1) as i64), (rect.height / 3).max(1) as i64)
                    } else {
                        rows
                    };
                    scroll = Scroll::By(rows);
                    let at = (visual.cursor.0.saturating_sub(rect.x) + 1, visual.cursor.1.saturating_sub(rect.y) + 1);
                    wheel = wheel_bytes(&view.vt, rows, at);
                    if !wheel.is_empty() {
                        visual.expect_scroll(&self.frame, -rows);
                        self.core.input(view.channel, &wheel).await?;
                        self.thaw = Some(std::time::Instant::now() + Duration::from_millis(500));
                    }
                }
                moved
            }
            None => 0,
        };
        visual.scrolled(-moved);
        self.refresh = true;
        if !wheel.is_empty() {
            return Ok(());
        }
        let Scroll::By(wanted) = scroll else { return Ok(()) };
        match motion {
            // Nothing left to scroll: the cursor leaves the pane instead, unless a selection holds it.
            Motion::Up | Motion::Down if moved == 0 && visual.anchor.is_none() => {
                let bottom = self.size.1.saturating_sub(1) as i64;
                visual.cursor.1 = (visual.cursor.1 as i64 + wanted).clamp(0, bottom) as u16;
            }
            // The scrollback ended before the page did: the cursor covers the rest.
            Motion::HalfPageUp | Motion::HalfPageDown | Motion::PageUp | Motion::PageDown => {
                visual.shift_cursor(wanted - moved, rect);
            }
            _ => {}
        }
        Ok(())
    }

    fn yank(&mut self) {
        let geometry = self.geometry();
        let Some(visual) = &self.visual else { return };
        let region = geometry.region_at(visual.cursor.0, visual.cursor.1);
        let bounds = visual.bounds;
        let view = match visual.anchor {
            Some(_) => geometry.pane_at(bounds.x, bounds.y).and_then(|p| self.views.get_mut(&p.id)),
            None => None,
        };
        let text = match view {
            Some(view) => {
                let (_, top) = view.vt.scroll_position();
                let pad = " ".repeat(bounds.x as usize);
                let row = |y: i64| format!("{pad}{}", view.row_text(top as i64 + y - bounds.y as i64));
                let text = visual.text(&self.frame, region, row);
                view.vt.scroll_to_row(top);
                view.forget_page();
                text
            }
            None => visual.text(&self.frame, region, |_| String::new()),
        };
        let lines = text.lines().count();
        match copy_to_clipboard(&text) {
            Ok(()) => self.say(format!("yanked {lines} line{}", if lines == 1 { "" } else { "s" })),
            Err(e) => self.say(format!("yank failed: {e}")),
        }
        self.set_mode(Mode::Normal);
    }

    /// Moves the cursor to the next match of `needle` in the pane or panel
    /// under it. A pane is searched with its scrollback and scrolls to the match.
    fn search(&mut self, needle: &str, forward: bool) -> Result<()> {
        let geometry = self.geometry();
        let Some(visual) = &mut self.visual else { return Ok(()) };
        let at = if visual.anchor.is_some() { (visual.bounds.x, visual.bounds.y) } else { visual.cursor };
        let region = if visual.anchor.is_some() { visual.bounds } else { geometry.region_at(at.0, at.1) };
        let pane = geometry.pane_at(at.0, at.1).map(|p| p.content);
        let column = visual.cursor.0.saturating_sub(region.x);
        let row = visual.cursor.1 as i64 - region.y as i64;
        let Some((rect, view)) =
            pane.and_then(|rect| Some((rect, self.views.get_mut(&geometry.pane_at(at.0, at.1)?.id)?)))
        else {
            // A panel: only what is drawn.
            let (from, to) = (region.x, region.right().saturating_sub(1));
            let text = |y: i64| visual::row_text(&self.frame, region.y + y as u16, from, to);
            let Some((y, x)) = visual::search(text, region.height as i64, (row, column), needle, forward) else {
                bail!("{needle} is not on this panel");
            };
            visual.cursor = (region.x + x, region.y + y as u16);
            return Ok(());
        };
        let (total, top) = view.vt.scroll_position();
        let text = |y: i64| if forward { view.row_text(y) } else { view.row_text_above(y) };
        let found = visual::search(text, total as i64, (top as i64 + row, column), needle, forward);
        // Reading rows moved the viewport.
        view.vt.scroll_to_row(top);
        view.forget_page();
        let Some((y, x)) = found else { bail!("{needle} is not in this pane") };
        let mut shown = top as i64;
        if !(shown..shown + rect.height as i64).contains(&y) {
            view.vt.scroll_to_row((y - rect.height as i64 / 2).max(0) as u64);
            shown = view.vt.scroll_position().1 as i64;
            visual.scrolled(top as i64 - shown);
            self.refresh = true;
        }
        let x = x.min(rect.width.saturating_sub(1));
        visual.cursor = (rect.x + x, rect.y + (y - shown).clamp(0, rect.height.saturating_sub(1) as i64) as u16);
        Ok(())
    }

    /// Lists the URLs and the files that the panes show, the one under the
    /// cursor first. `here` opens the one under the cursor without a list.
    async fn ask_link(&mut self, here: bool) -> Result<()> {
        let geometry = self.geometry();
        let Some(cursor) = self.visual.as_ref().map(|v| v.cursor) else { return Ok(()) };
        let mut regions: Vec<Rect> = geometry.panes.iter().map(|p| p.content).collect();
        let under = geometry.region_at(cursor.0, cursor.1);
        if !regions.contains(&under) {
            regions.push(under);
        }
        // (under the cursor, link)
        let mut found: Vec<(bool, Target)> = Vec::new();
        for region in regions {
            for y in region.y..region.bottom() {
                let text = visual::row_text(&self.frame, y, region.x, region.right().saturating_sub(1));
                for link in links::scan(&text) {
                    let (from, to) = (region.x + link.columns.0, region.x + link.columns.1);
                    let here = y == cursor.1 && (from..to).contains(&cursor.0);
                    match found.iter_mut().find(|(_, target)| *target == link.target) {
                        Some(known) => known.0 |= here,
                        None => found.push((here, link.target)),
                    }
                }
            }
        }
        let (machine, folder) = self
            .state
            .active()
            .map(|s| (s.machine.clone(), s.path.clone()))
            .unwrap_or((LOCAL.to_string(), String::new()));
        let words: Vec<String> = found
            .iter()
            .filter_map(|(_, t)| if let Target::Path { path, .. } = t { Some(path.clone()) } else { None })
            .collect();
        let files = existing(&self.core, &machine, &folder, &words).await;
        let mut items: Vec<(bool, Item)> = Vec::new();
        for (here, target) in found {
            let item = match target {
                Target::Url(url) => Item { detail: "browser".into(), ..Item::new(url.clone(), format!("u\t{url}")) },
                Target::Path { path, line } => {
                    let Some(file) = files.get(&path) else { continue };
                    let line = line.map(|n| n.to_string()).unwrap_or_default();
                    let label = if line.is_empty() { path.clone() } else { format!("{path}:{line}") };
                    Item { detail: "nvim".into(), ..Item::new(label, format!("p\t{line}\t{file}")) }
                }
            };
            if !items.iter().any(|(_, known)| known.value == item.value) {
                items.push((here, item));
            }
        }
        if here {
            let Some((_, item)) = items.into_iter().find(|(here, _)| *here) else {
                bail!("no URL or file under the cursor")
            };
            return Box::pin(self.open_link(&item.value, "")).await;
        }
        if items.is_empty() {
            bail!("no link or file on screen");
        }
        items.sort_by_key(|(here, _)| !here);
        let mut picker = Picker::new("Open", items.into_iter().map(|(_, item)| item).collect(), Intent::OpenLink);
        let ctrl = |c| (KeyCode::Char(c), KeyModifiers::CONTROL);
        picker.commands = vec![(ctrl('o'), "default app", "system"), (ctrl('y'), "copy", "copy")];
        self.modal = Some(Modal::Picker(picker));
        Ok(())
    }

    /// Opens a picked link: a URL in the browser, a file in the space's Neovim.
    async fn open_link(&mut self, picked: &str, how: &str) -> Result<()> {
        let mut parts = picked.splitn(3, '\t');
        let (kind, second, third) =
            (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let (target, line) = if kind == "u" { (second, "") } else { (third, second) };
        if target.is_empty() {
            return Ok(());
        }
        let remote = self.state.active().is_some_and(|s| s.machine != LOCAL);
        match (how, kind) {
            ("copy", _) => {
                copy_to_clipboard(target)?;
                self.say(format!("yanked {target}"));
                self.set_mode(Mode::Normal);
            }
            ("system", "p") if remote => bail!("{target} is on another machine. enter opens it in Neovim there"),
            ("system", _) | (_, "u") => {
                open_outside(target)?;
                self.say(format!("opened {target}"));
                self.set_mode(Mode::Normal);
            }
            _ => {
                Box::pin(self.toggle_overlay(NVIM)).await?;
                // ctrl+\ ctrl+n reaches normal mode from any mode. The keys go out with Neovim's next output.
                let at = if line.is_empty() { String::new() } else { format!("+{line} ") };
                let keys = format!("\x1c\x0e:edit {at}{}\r", links::vim_escape(target));
                self.overlay_keys = Some(keys.into_bytes());
            }
        }
        Ok(())
    }

    /// Opens a space on a machine and shows it, ready to type. `~` is the
    /// home folder of that machine, and so is an empty path.
    pub(crate) async fn add_space(&mut self, machine: String, name: String, command: String, path: &str) -> Result<()> {
        let home = match machine.as_str() {
            LOCAL => std::env::home_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
            _ => ops::exec(&self.core, &machine, None, &["sh", "-c", "printf %s \"$HOME\""], 20)
                .await?
                .stdout
                .trim()
                .to_string(),
        };
        let path = ops::space_folder(path, &home);
        let id = self.open_space(Space { name, command, path, machine, ..Space::default() }).await?;
        self.activate(&id).await;
        self.refocus().await;
        self.set_mode(Mode::Input);
        Ok(())
    }

    /// Asks for the folder of a new space on a machine. Folders complete on this machine only.
    pub(crate) fn ask_new_space(&mut self, machine: &str) {
        let path = Field::new("Path", "", "folder to start in. empty is home");
        let fields = vec![
            Field::new("Name", "", "empty takes the folder's"),
            Field::new("Command", "", "program each tab starts with. empty for a shell"),
            if machine == LOCAL { path.completing(Complete::Dir) } else { path },
        ];
        let title = if machine == LOCAL { "New space".to_string() } else { format!("New space on {machine}") };
        self.modal = Some(Modal::form(&title, fields, Intent::NewSpace { machine: machine.to_string() }));
        self.suggest();
    }

    fn ask_add_machine(&mut self) {
        let fields = vec![
            Field::new("Target", "", "ssh target, such as user@host or a Host from ~/.ssh/config"),
            Field::new("Name", "", "empty takes the host name"),
            Field::new("Via", "", "optional. a command to use instead of ssh, such as wsl.exe -d Ubuntu -e sh -c"),
        ];
        self.modal = Some(Modal::form("Add machine", fields, Intent::AddMachine));
    }

    /// One icon field per machine. An icon is a pasted glyph or its code, such as `f233`.
    fn ask_machine_icons(&mut self) {
        let mut machines = vec![LOCAL.to_string()];
        machines.extend(self.machines.iter().map(|m| m.name.clone()));
        let hint = "paste a Nerd Font glyph, or type its code such as f233. empty for the default";
        let fields = machines.iter().map(|machine| {
            let picked = self.state.machine_icons.get(machine).cloned().unwrap_or_default();
            Field::new(machine_label(machine), &picked, hint)
        });
        self.modal = Some(Modal::form("Machine icons", fields.collect(), Intent::MachineIcons { machines }));
    }

    fn ask_rename_space(&mut self, space: &str) {
        if let Some(found) = self.state.space(space) {
            let field = Field::new("Name", &found.name, "empty shows the folder");
            self.modal =
                Some(Modal::form("Rename space", vec![field], Intent::RenameSpace { space: space.to_string() }));
        }
    }

    pub(crate) fn ask_remove_space(&mut self, space: &str) {
        if let Some(found) = self.state.space(space) {
            if !self.machine_online(&found.machine) {
                return self.say(format!("{} is offline: its terminals cannot be ended now", found.machine));
            }
            let question = format!("Close space {} and end its terminals?", self.space_name(found));
            self.modal = Some(Modal::Confirm { question, intent: Intent::RemoveSpace { space: space.to_string() } });
        }
    }

    /// Asks for the branch of a new worktree of the repository the visible space is in.
    fn ask_new_worktree(&mut self) -> Result<()> {
        let Some(space) = self.state.active() else { bail!("no space is open") };
        if !self.machine_online(&space.machine) {
            bail!("{} is offline", space.machine);
        }
        let Some(git) = self.git.get(&space.id).filter(|git| !git.branch.is_empty()) else {
            bail!("this space is in no git checkout")
        };
        let fields = vec![
            Field::new("Branch", "", "one that exists is checked out. another name starts a new branch"),
            Field::new("Base", "", &format!("what a new branch starts from. empty is {}", git.branch)),
        ];
        let title = format!("New worktree of {}", crate::state::folder_name(crate::info::project_folder(&git.repo)));
        let intent = Intent::NewWorktree { space: space.id.clone(), folder: git.top.clone() };
        self.modal = Some(Modal::form(&title, fields, intent));
        Ok(())
    }

    /// Opens a space in a worktree that is ready, under the space it was made from.
    /// A worktree that already has a space shows that one.
    async fn open_worktree(&mut self, from: &str, worktree: ops::Worktree) -> Result<()> {
        let Some(source) = self.state.space(from).cloned() else {
            bail!("the worktree {} is ready, but its space is gone", worktree.path)
        };
        let open =
            self.state.spaces.iter().find(|s| {
                s.machine == source.machine && self.git.get(&s.id).is_some_and(|git| git.top == worktree.path)
            });
        let id = match open.map(|s| s.id.clone()) {
            Some(id) => id,
            None => {
                let space = Space {
                    machine: source.machine.clone(),
                    path: worktree.path.clone(),
                    command: source.command.clone(),
                    nvim: source.nvim,
                    ..Space::default()
                };
                let id = self.open_space(space).await?;
                // Known before git answers, so the space is under its repository from the first frame.
                let known = GitInfo {
                    top: worktree.path.clone(),
                    repo: worktree.repo.clone(),
                    branch: worktree.branch.clone(),
                    ..GitInfo::default()
                };
                self.git.insert(id.clone(), known);
                id
            }
        };
        self.activate(&id).await;
        self.refocus().await;
        self.set_mode(Mode::Input);
        let copied = if worktree.copied.is_empty() {
            String::new()
        } else {
            format!(", with {}", worktree.copied.join(" and "))
        };
        let copied = if worktree.envrc_held { format!("{copied}. {}", ops::ENVRC_HELD) } else { copied };
        match worktree.created {
            true => self.say(format!("made the worktree {}{copied}", worktree.path)),
            false => self.say(format!("{} is already checked out in {}", worktree.branch, worktree.path)),
        }
        Ok(())
    }

    /// Asks before the visible space closes and its worktree is deleted.
    /// The main checkout of a repository is never deleted.
    fn ask_remove_worktree(&mut self) -> Result<()> {
        let Some(space) = self.state.active() else { bail!("no space is open") };
        if !self.machine_online(&space.machine) {
            bail!("{} is offline", space.machine);
        }
        let Some(git) = self.git.get(&space.id).filter(|git| !git.branch.is_empty()) else {
            bail!("this space is in no git checkout")
        };
        if git.top == git.repo {
            bail!(
                "this is the main checkout of {}, not a worktree. {} closes the space",
                git.repo,
                self.config.keymap.key_of(Action::RemoveSpace)
            );
        }
        let question = format!("Close space {} and delete the worktree {}?", self.space_name(space), git.top);
        let intent = Intent::RemoveWorktree { space: space.id.clone(), repo: git.repo.clone(), top: git.top.clone() };
        self.modal = Some(Modal::Confirm { question, intent });
        Ok(())
    }

    /// The folder the focused pane is in now.
    async fn pane_folder(&mut self) -> Result<String> {
        let Some(space) = self.state.active() else { bail!("no space is open") };
        let term = self.focus().and_then(|pane| self.term_of_pane(pane));
        let at = crate::info::Whereabouts {
            machine: space.machine.clone(),
            running: term.and_then(|t| t.running.clone()),
            pid: term.and_then(|t| t.pid),
            started: term.map(|t| t.cwd.clone()).filter(|cwd| !cwd.is_empty()).unwrap_or_else(|| space.path.clone()),
            home: String::new(),
        };
        crate::info::folder(&self.core, &at).await
    }

    /// Where the focused pane is, in words an agent can act on: the ids
    /// koalaty and the Herdr app use, and the terminal's address for `hc`.
    fn pane_info(&self) -> Result<String> {
        let Some(space) = self.state.active() else { bail!("no space is open") };
        let mut lines = vec![format!("space: {} ({})", self.space_name(space), space.local_id())];
        if let Some(tab) = space.tab() {
            let name = if tab.name.is_empty() { String::new() } else { format!(" {}", tab.name) };
            lines.push(format!(
                "tab: {}{name} ({})",
                space.active_tab + 1,
                crate::state::local(&tab.id, &space.machine)
            ));
        }
        let term = self.focus().and_then(|pane| self.term_of_pane(pane));
        if let Some(term) = term {
            lines.push(format!("terminal: {} (read it with `hc read {}`)", term.address, term.address));
            if let Some(status) = term.shown() {
                lines.push(format!("agent: {} {status}", term.agent()));
            }
        }
        lines.push(format!("machine: {}", ops::machine_label(&space.machine)));
        let folder = term
            .and_then(|t| t.running.clone())
            .or(self.git.get(&space.id).map(|git| git.top.clone()))
            .unwrap_or_else(|| space.path.clone());
        lines.push(format!("folder: {folder}"));
        if let Some(git) = self.git.get(&space.id).filter(|git| !git.branch.is_empty()) {
            lines.push(format!("branch: {}", git.branch));
            if git.top != git.repo {
                lines.push(format!("worktree of: {}", git.repo));
            }
        }
        Ok(lines.join("\n"))
    }

    /// Works out what tab would complete in the focused field of the open form.
    pub(crate) fn suggest(&mut self) {
        let Some(Modal::Form(form)) = &mut self.modal else { return };
        let home = std::env::home_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let Some(field) = form.fields.get(form.focus) else { return };
        form.completion = crate::complete::complete(&field.complete, &field.value[..field.cursor], "", &home);
    }

    async fn on_modal(&mut self, closed: Closed) {
        let result = match closed {
            Closed::No => return,
            Closed::Cancelled => {
                self.modal = None;
                return;
            }
            Closed::Done(intent, values) => {
                self.modal = None;
                self.on_done(intent, values).await
            }
            Closed::Declined(_) => {
                self.modal = None;
                Ok(())
            }
        };
        self.report(result);
    }

    async fn on_done(&mut self, intent: Intent, values: Vec<String>) -> Result<()> {
        let value = |i: usize| values.get(i).map_or("", |v| v.trim()).to_string();
        match intent {
            Intent::NewSpace { machine } => self.add_space(machine, value(0), value(1), &value(2)).await?,
            // On a machine that was picked there is no form: a shell in its home folder.
            Intent::SpaceMachine => self.add_space(value(0), String::new(), String::new(), "").await?,
            Intent::Scope => {
                self.state.scope = values.into_iter().filter(|name| !name.is_empty()).collect();
                // The visible space stays listed. Outside the scope it gives way to the last one used inside.
                let outside = self.state.active().is_some_and(|space| !self.in_scope(space));
                let inside = self
                    .spaces_by_recency()
                    .into_iter()
                    .find(|space| self.in_scope(space))
                    .map(|space| space.id.clone());
                self.save().await;
                if let (true, Some(target)) = (outside, inside) {
                    self.activate(&target).await;
                    self.refocus().await;
                }
            }
            Intent::NewWorktree { space, folder } => {
                let (branch, base) = (value(0), value(1));
                if branch.is_empty() {
                    bail!("type a branch name");
                }
                let Some(machine) = self.state.space(&space).map(|s| s.machine.clone()) else { bail!("no such space") };
                let (core, directory, copy) =
                    (self.core.clone(), self.config.worktrees.clone(), self.config.worktree_copy.clone());
                self.spawn(format!("worktree {branch}"), async move {
                    let worktree =
                        ops::add_worktree(&core, &machine, &folder, &branch, &base, &directory, &copy).await?;
                    Ok(Outcome::Worktree { from: space, worktree })
                });
            }
            Intent::RemoveWorktree { space, repo, top } => {
                let Some(machine) = self.state.space(&space).map(|s| s.machine.clone()) else { bail!("no such space") };
                // Git refuses a worktree with changes that are not committed. Nothing is forced. The files
                // koalaty copied in, and that nobody changed since, are not such changes.
                let copy = self.config.worktree_copy.clone();
                let out = ops::remove_worktree(&self.core, &machine, &repo, &top, &copy).await?;
                if out.code != 0 {
                    log_warn!("git worktree remove ended with status {}", out.code);
                    bail!("git kept the worktree: {}", out.stderr.trim());
                }
                self.remove_space(&space).await?;
                self.say(format!("deleted the worktree {top}"));
            }
            Intent::RenameTab => {
                if let Some(tab) = self.state.active_mut().and_then(Space::tab_mut) {
                    tab.name = value(0);
                    self.save().await;
                }
            }
            Intent::RenameSpace { space } => {
                if let Some(found) = self.state.space_mut(&space) {
                    found.name = value(0);
                    self.save().await;
                }
            }
            Intent::AddMachine => {
                let (core, target, name, via) = (self.core.clone(), value(0), value(1), value(2));
                self.spawn(ops::adding_machine(&target, &name), async move {
                    ops::add_machine(&core, &target, &name, &via).await
                });
            }
            Intent::Spaces => {
                let (picked, tag) = (value(0), value(1));
                if tag == "new" {
                    self.ask_new_space(LOCAL);
                    return Ok(());
                }
                self.jump(Some(Location { space: picked, ..Location::default() }), "").await?;
            }
            Intent::Goto => {
                let picked = value(0);
                // `space`, `space|tab` or `space|tab|pane`.
                let mut parts = picked.split('|');
                let (space, tab, pane) =
                    (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                let focus =
                    self.state.space(space).and_then(|s| s.tabs.iter().find(|t| t.id == tab)).map(|t| t.focus.clone());
                let pane = if pane.is_empty() { focus.unwrap_or_default() } else { pane.to_string() };
                let place = Location { space: space.to_string(), tab: tab.to_string(), pane };
                self.jump(Some(place), "").await?;
            }
            Intent::RemoveSpace { space } => self.remove_space(&space).await?,
            Intent::Search { forward } => {
                let needle = Some(values.first().cloned().unwrap_or_default()).filter(|n| !n.is_empty());
                let Some(needle) = needle.or_else(|| self.last_search.clone().map(|(last, _)| last)) else {
                    return Ok(());
                };
                self.last_search = Some((needle.clone(), forward));
                self.search(&needle, forward)?;
            }
            Intent::OpenLink => {
                let picked = values.first().cloned().unwrap_or_default();
                self.open_link(&picked, &value(1)).await?;
            }
            Intent::GoToPane => {
                let pane = value(0);
                self.go_to_pane(&pane).await;
            }
            Intent::Command => {
                let picked = values.first().cloned().unwrap_or_default();
                Box::pin(self.run_command(&picked)).await?;
            }
            Intent::Keys => return self.keys_command(&value(0), &value(1)),
            Intent::Plugin(ask) => return self.on_plugin_done(ask, values).await,
            Intent::Rebind { command } => return self.rebind(command, &values.first().cloned().unwrap_or_default()),
            Intent::MachineIcons { machines } => {
                for (at, machine) in machines.into_iter().enumerate() {
                    match icon_from(&value(at)) {
                        Some(icon) => self.state.machine_icons.insert(machine, icon),
                        None => self.state.machine_icons.remove(&machine),
                    };
                }
                self.save().await;
            }
            Intent::PickMachine { remove: true } => {
                let machine = value(0);
                let question = format!("Remove machine {machine}?");
                self.modal = Some(Modal::Confirm { question, intent: Intent::RemoveMachine { machine } });
            }
            Intent::PickMachine { remove: false } => {
                let machine = value(0);
                self.core.call("machine.connect", json!({"machine": machine})).await?;
                self.say(format!("connecting to {machine}"));
                self.refresh_machines().await;
            }
            Intent::RemoveMachine { machine } => {
                self.core.call("machine.rm", json!({"machine": machine})).await?;
                self.refresh_machines().await;
            }
        }
        Ok(())
    }

    /// The space to show once `gone` are removed: the one used last, or else the first in the sidebar.
    pub(crate) fn space_after(&self, gone: &[String]) -> Option<String> {
        let left = |space: &&Space| !gone.contains(&space.id);
        self.spaces_by_recency().into_iter().find(left).map(|s| s.id.clone())
    }

    /// Ends a space's terminals and takes it off the list. Files stay.
    pub(crate) async fn remove_space(&mut self, space: &str) -> Result<()> {
        let running: Vec<String> =
            self.terms.iter().filter(|t| t.space.as_deref() == Some(space)).map(|t| t.address.clone()).collect();
        for address in &running {
            let killed = self.core.call("terminal.kill", json!({"terminal": address})).await;
            self.report(killed);
        }
        self.terms.retain(|t| !running.contains(&t.address));
        self.state.spaces.retain(|s| s.id != space);
        self.forget_space(space);
        if self.state.active_space.as_deref() == Some(space) {
            self.state.active_space = self.space_after(&[space.to_string()]);
        }
        match self.state.active_space.clone() {
            Some(next) => self.activate(&next).await,
            None => self.changed().await,
        }
        self.refocus().await;
        Ok(())
    }

    // ---- jobs ----

    fn spawn(&mut self, label: String, work: impl Future<Output = Result<Outcome>> + Send + 'static) {
        self.jobs.push(label.clone());
        let done = self.jobs_tx.clone();
        tokio::spawn(async move {
            let _ = done.send(Job::Work { label, result: work.await });
        });
    }

    pub async fn on_job(&mut self, job: Job) {
        let (label, result) = match job {
            Job::Work { label, result } => (label, result),
            Job::Doc { machine, outcome } => return self.on_doc(machine, outcome).await,
            Job::Pasted { pane, result } => return self.on_pasted(pane, result).await,
            Job::Plugin(event) => return self.on_plugin(event).await,
            other => return self.on_info(other),
        };
        self.dirty = true;
        if let Some(at) = self.jobs.iter().position(|known| *known == label) {
            self.jobs.remove(at);
        }
        match result {
            Err(e) => self.say(format!("{label} failed: {e:#}")),
            Ok(Outcome::Note(note)) => {
                self.refresh_machines().await;
                self.say(note);
            }
            Ok(Outcome::Worktree { from, worktree }) => {
                let opened = self.open_worktree(&from, worktree).await;
                self.report(opened);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clipboard_image_is_a_new_file_only_the_user_reads() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("koalaty-paste-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // The login's runtime folder when there is one, else the temporary folder.
        assert_eq!(paste_folder(Some(dir.clone().into_os_string())), dir);
        assert_eq!(paste_folder(Some(dir.join("gone").into_os_string())), std::env::temp_dir());
        assert_eq!(paste_folder(Some("relative".into())), std::env::temp_dir());
        assert_eq!(paste_folder(None), std::env::temp_dir());
        let file = dir.join("herdr-paste-1.png");
        write_private(&file, b"png").unwrap();
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read(&file).unwrap(), b"png");
        // Nothing that is there already is written to, and no link is followed.
        assert!(write_private(&file, b"again").is_err());
        let (link, target) = (dir.join("herdr-paste-2.png"), dir.join("theirs"));
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(write_private(&link, b"png").is_err() && !target.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_pasted_path_is_one_shell_word() {
        assert_eq!(
            shell_word("/home/m/.local/state/herdr-core/default/files/t9/herdr-paste-1.png"),
            "/home/m/.local/state/herdr-core/default/files/t9/herdr-paste-1.png"
        );
        assert_eq!(shell_word("/w/my files/it's.png"), r"'/w/my files/it'\''s.png'");
    }
}
