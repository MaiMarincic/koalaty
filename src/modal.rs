//! Dialogs: a form of text fields, a filtered list to pick from, and a
//! yes/no question. Each carries the intent the app acts on when it closes.

use crate::complete::{Complete, Completion};
use crate::keys::{Chord, canonical};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// What a finished dialog asks the app to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Intent {
    /// The form's fields are the name, the command and the folder. `machine` is where it opens.
    NewSpace {
        machine: String,
    },
    /// Picked the machine to open a space on.
    SpaceMachine,
    RenameTab,
    RenameSpace {
        space: String,
    },
    AddMachine,
    /// Picked a place in the navigator, or a command on it.
    Goto,
    /// Picked a space in the spaces panel, or a command on it.
    Spaces,
    /// Picked a command in the palette.
    Command,
    /// Picked an agent: its pane id.
    GoToPane,
    RemoveSpace {
        space: String,
    },
    /// The form's fields are the branch and the base. `folder` is the checkout it is made in.
    NewWorktree {
        space: String,
        folder: String,
    },
    /// Close the space, then delete the git worktree at `top` of the repository `repo`.
    RemoveWorktree {
        space: String,
        repo: String,
        top: String,
    },
    /// The projects picked for the sidebar.
    Scope,
    RemoveMachine {
        machine: String,
    },
    /// Picked a machine to remove or to reconnect.
    PickMachine {
        remove: bool,
    },
    /// The icon form: one field per machine, in this order.
    MachineIcons {
        machines: Vec<String>,
    },
    /// Picked a command in the key settings, or a command on it.
    Keys,
    /// Typed the new key of the command at this place in `keys::COMMANDS`.
    Rebind {
        command: usize,
    },
    /// Typed what visual mode searches for.
    Search {
        forward: bool,
    },
    /// Picked a link visual mode found, or a command on it.
    OpenLink,
    /// A dialog about plugins, or one a plugin opened.
    Plugin(crate::plugins::Ask),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub label: String,
    pub value: String,
    /// Shown while the field is empty.
    pub hint: String,
    /// Byte offset of the cursor in `value`.
    pub cursor: usize,
    /// What tab completes in it.
    pub complete: Complete,
}

impl Field {
    pub fn new(label: &str, value: &str, hint: &str) -> Field {
        Field {
            label: label.to_string(),
            value: value.to_string(),
            hint: hint.to_string(),
            cursor: value.len(),
            complete: Complete::None,
        }
    }

    pub fn completing(mut self, complete: Complete) -> Field {
        self.complete = complete;
        self
    }

    /// Puts `word` in place of the text from `start` to the cursor.
    fn replace_word(&mut self, start: usize, word: &str) {
        let start = start.min(self.cursor);
        self.value.replace_range(start..self.cursor, word);
        self.cursor = start + word.len();
    }

    fn insert(&mut self, text: &str) {
        let clean: String = text.chars().filter(|c| !c.is_control()).collect();
        self.value.insert_str(self.cursor, &clean);
        self.cursor += clean.len();
    }

    fn left(&self) -> usize {
        self.value[..self.cursor].char_indices().next_back().map_or(0, |(i, _)| i)
    }

    fn right(&self) -> usize {
        self.value[self.cursor..].chars().next().map_or(self.cursor, |c| self.cursor + c.len_utf8())
    }

    /// Edits the text. Returns false for keys that are not text editing.
    fn key(&mut self, key: &KeyEvent) -> bool {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('u') if ctrl => {
                self.value.drain(..self.cursor);
                self.cursor = 0;
            }
            KeyCode::Char('w') if ctrl => {
                let head = &self.value[..self.cursor];
                let start = head.trim_end().rfind(char::is_whitespace).map_or(0, |i| i + 1);
                self.value.drain(start..self.cursor);
                self.cursor = start;
            }
            KeyCode::Char('a') if ctrl => self.cursor = 0,
            KeyCode::Char('e') if ctrl => self.cursor = self.value.len(),
            KeyCode::Char(c) if !ctrl && !key.modifiers.contains(KeyModifiers::ALT) => {
                self.insert(c.encode_utf8(&mut [0; 4]));
            }
            KeyCode::Backspace => {
                let start = self.left();
                self.value.drain(start..self.cursor);
                self.cursor = start;
            }
            KeyCode::Delete => {
                let end = self.right();
                self.value.drain(self.cursor..end);
            }
            KeyCode::Left => self.cursor = self.left(),
            KeyCode::Right => self.cursor = self.right(),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.value.len(),
            _ => return false,
        }
        true
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    pub title: String,
    pub fields: Vec<Field>,
    pub focus: usize,
    pub intent: Intent,
    /// What the focused field could be completed to. The app fills it after each key.
    pub completion: Completion,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Item {
    pub label: String,
    /// Shown dim after the label: a tab's program, an agent's title.
    pub detail: String,
    /// What the app gets back: a space id, a machine name.
    pub value: String,
    /// Shown dim at the right: a key, a branch.
    pub hint: String,
    /// An agent status, drawn as a coloured dot before the label.
    pub dot: Option<String>,
    /// Digits that address the row, such as `231`: typing them goes straight to it.
    pub code: String,
}

impl Item {
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Item {
        Item { label: label.into(), value: value.into(), ..Item::default() }
    }

    /// The text the filter runs on. Match positions count characters in it.
    pub fn haystack(&self) -> String {
        format!("{} {} {}", self.label, self.detail, self.hint)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picker {
    pub title: String,
    pub filter: Field,
    pub items: Vec<Item>,
    pub selected: usize,
    pub intent: Intent,
    /// With an empty filter, the digits 1-9 pick that row at once.
    pub quick: bool,
    /// A key that moves to the next row, so the key that opened the picker cycles through it.
    pub next: Option<Chord>,
    /// Label of a last row that offers the typed text itself, such as `run`.
    pub fallback: Option<String>,
    /// Keys that act on the selected row: the chord, what the footer calls it, and the tag the app gets.
    pub commands: Vec<(Chord, &'static str, &'static str)>,
    /// A line above the rows: the column titles of a table.
    pub header: String,
    /// The widest the panel gets.
    pub width: u16,
    /// With this, space marks the selected row and enter gives back every
    /// marked value. Without a mark enter gives back the selected one.
    pub marks: Option<std::collections::BTreeSet<String>>,
}

/// Starts the value of a picker's fallback row; the typed text follows.
pub const TYPED: char = '\u{1}';

impl Picker {
    pub fn new(title: &str, items: Vec<Item>, intent: Intent) -> Picker {
        Picker {
            title: title.to_string(),
            filter: Field::new("", "", "type to filter"),
            items,
            selected: 0,
            intent,
            quick: false,
            next: None,
            fallback: None,
            commands: Vec::new(),
            header: String::new(),
            width: 88,
            marks: None,
        }
    }

    /// Items that match the filter, best match first, each with the
    /// positions in its haystack that matched. Equal matches keep their
    /// order, and an empty filter keeps them all.
    pub fn matches(&self) -> Vec<(Item, Vec<usize>)> {
        // Digits address rows by their codes: `2` keeps what is under 2, `231` is one row.
        let typed = self.filter.value.trim();
        if !typed.is_empty()
            && typed.chars().all(|c| c.is_ascii_digit())
            && self.items.iter().any(|i| !i.code.is_empty())
        {
            let under = self.items.iter().filter(|item| item.code.starts_with(typed));
            return under.map(|item| (item.clone(), Vec::new())).collect();
        }
        let mut scored: Vec<(i64, Item, Vec<usize>)> = self
            .items
            .iter()
            .filter_map(|item| {
                let (score, hits) = crate::nav::fuzzy_hits(&self.filter.value, &item.haystack())?;
                Some((score, item.clone(), hits))
            })
            .collect();
        scored.sort_by_key(|(score, ..)| std::cmp::Reverse(*score));
        let mut out: Vec<(Item, Vec<usize>)> = scored.into_iter().map(|(_, item, hits)| (item, hits)).collect();
        let typed = self.filter.value.trim();
        if let Some(label) = self.fallback.as_ref().filter(|_| !typed.is_empty()) {
            let item = Item {
                label: label.clone(),
                detail: typed.to_string(),
                value: format!("{TYPED}{typed}"),
                ..Item::default()
            };
            out.push((item, Vec::new()));
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Modal {
    Form(Form),
    Picker(Picker),
    Confirm {
        question: String,
        intent: Intent,
    },
    /// Waits for the one or two keys of a normal-mode command.
    Capture {
        title: String,
        keys: String,
        intent: Intent,
    },
}

/// How a key left the dialog.
#[derive(Clone, Debug, PartialEq)]
pub enum Closed {
    /// Still open.
    No,
    Cancelled,
    /// A form's field values, a picker's chosen value, or nothing for a yes.
    Done(Intent, Vec<String>),
    /// A question answered with no.
    Declined(Intent),
}

impl Modal {
    pub fn form(title: &str, fields: Vec<Field>, intent: Intent) -> Modal {
        Modal::Form(Form { title: title.to_string(), fields, focus: 0, intent, completion: Completion::default() })
    }

    pub fn paste(&mut self, text: &str) {
        match self {
            Modal::Form(form) => {
                if let Some(field) = form.fields.get_mut(form.focus) {
                    field.insert(text);
                }
            }
            Modal::Picker(picker) => {
                picker.filter.insert(text);
                picker.selected = 0;
            }
            Modal::Confirm { .. } | Modal::Capture { .. } => {}
        }
    }

    pub fn key(&mut self, key: &KeyEvent) -> Closed {
        if key.code == KeyCode::Esc {
            return Closed::Cancelled;
        }
        match self {
            Modal::Form(form) => {
                let last = form.fields.len().saturating_sub(1);
                // ctrl+s confirms from any field, so one change in a long form takes one key.
                let save = canonical(key) == (KeyCode::Char('s'), KeyModifiers::CONTROL);
                if save || (key.code == KeyCode::Enter && form.focus == last) {
                    return Closed::Done(form.intent.clone(), form.fields.iter().map(|f| f.value.clone()).collect());
                }
                match key.code {
                    // Tab takes a suggestion while there is one to take, and goes on to the next field after.
                    KeyCode::Tab if form.completion.common().is_some() => {
                        let (start, word) = (form.completion.start, form.completion.common().unwrap_or_default());
                        // A form without fields has nothing to complete.
                        let Some(field) = form.fields.get_mut(form.focus) else { return Closed::No };
                        let typed = field.value.get(start.min(field.cursor)..field.cursor).unwrap_or("").to_string();
                        // A finished folder stays as it is: tab goes on, and a typed letter looks inside.
                        let open = !typed.is_empty() && !typed.ends_with('/');
                        if !open {
                            form.focus = (form.focus + 1).min(last);
                        } else if word.len() > typed.len() {
                            field.replace_word(start, &word);
                        } else if form.completion.candidates.len() == 1 {
                            // Complete already: on to the next field. With several left, the next letter decides.
                            form.focus = (form.focus + 1).min(last);
                        }
                    }
                    KeyCode::Enter | KeyCode::Tab | KeyCode::Down => form.focus = (form.focus + 1).min(last),
                    KeyCode::BackTab | KeyCode::Up => form.focus = form.focus.saturating_sub(1),
                    _ => {
                        if let Some(field) = form.fields.get_mut(form.focus) {
                            field.key(key);
                        }
                    }
                }
            }
            Modal::Picker(picker) => {
                let matches = picker.matches();
                let count = matches.len().max(1);
                let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                let pick = |at: usize| match matches.get(at) {
                    Some((item, _)) => Closed::Done(picker.intent.clone(), vec![item.value.clone()]),
                    None => Closed::Cancelled,
                };
                // A command key closes the picker with the selected row's value, or none, and the command's tag.
                if let Some((_, _, tag)) = picker.commands.iter().find(|(chord, ..)| *chord == canonical(key)) {
                    let value = matches.get(picker.selected).map_or(String::new(), |(item, _)| item.value.clone());
                    return Closed::Done(picker.intent.clone(), vec![value, tag.to_string()]);
                }
                match key.code {
                    _ if picker.next == Some(canonical(key)) => picker.selected = (picker.selected + 1) % count,
                    KeyCode::Char(' ') if picker.marks.is_some() && !ctrl => {
                        let value = matches.get(picker.selected).map(|(item, _)| item.value.clone());
                        if let (Some(value), Some(marks)) = (value, &mut picker.marks)
                            && !marks.remove(&value)
                        {
                            marks.insert(value);
                        }
                        picker.selected = (picker.selected + 1) % count;
                    }
                    KeyCode::Enter if picker.marks.as_ref().is_some_and(|marks| !marks.is_empty()) => {
                        let marked = picker.marks.clone().unwrap_or_default().into_iter().collect();
                        return Closed::Done(picker.intent.clone(), marked);
                    }
                    KeyCode::Enter => return pick(picker.selected),
                    KeyCode::Char(digit @ '1'..='9') if picker.quick && picker.filter.value.is_empty() && !ctrl => {
                        let at = digit as usize - '1' as usize;
                        if at < matches.len() {
                            return pick(at);
                        }
                    }
                    KeyCode::Down | KeyCode::Tab => picker.selected = (picker.selected + 1) % count,
                    KeyCode::Up | KeyCode::BackTab => picker.selected = (picker.selected + count - 1) % count,
                    KeyCode::Char('n' | 'j') if ctrl => picker.selected = (picker.selected + 1) % count,
                    KeyCode::Char('p' | 'k') if ctrl => picker.selected = (picker.selected + count - 1) % count,
                    _ => {
                        if picker.filter.key(key) {
                            picker.selected = 0;
                            // A code that names one row and starts no other opens it at once.
                            let typed = picker.filter.value.trim().to_string();
                            let coded: Vec<&Item> = picker
                                .items
                                .iter()
                                .filter(|i| !i.code.is_empty() && i.code.starts_with(&typed))
                                .collect();
                            if !typed.is_empty() && coded.len() == 1 && coded[0].code == typed {
                                return Closed::Done(picker.intent.clone(), vec![coded[0].value.clone()]);
                            }
                        }
                    }
                }
            }
            Modal::Capture { keys, intent, .. } => match canonical(key) {
                (KeyCode::Enter, _) => return Closed::Done(intent.clone(), vec![keys.clone()]),
                (KeyCode::Backspace, _) => {
                    keys.pop();
                }
                (KeyCode::Char(c), mods) if mods.is_empty() => {
                    keys.push(c);
                    if keys.chars().count() == 2 {
                        return Closed::Done(intent.clone(), vec![keys.clone()]);
                    }
                }
                _ => {}
            },
            Modal::Confirm { intent, .. } => match key.code {
                KeyCode::Char('y' | 'Y') | KeyCode::Enter => return Closed::Done(intent.clone(), Vec::new()),
                KeyCode::Char('n' | 'N' | 'q') => return Closed::Declined(intent.clone()),
                _ => {}
            },
        }
        Closed::No
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(modal: &mut Modal, keys: &[KeyCode]) -> Closed {
        keys.iter().map(|k| modal.key(&KeyEvent::new(*k, KeyModifiers::NONE))).last().unwrap()
    }

    fn new_space() -> Intent {
        Intent::NewSpace { machine: String::new() }
    }

    fn typed(text: &str) -> Vec<KeyCode> {
        text.chars().map(KeyCode::Char).collect()
    }

    #[test]
    fn a_form_returns_its_fields_on_enter_in_the_last_one() {
        let fields = vec![Field::new("Name", "", ""), Field::new("Path", "~/x", "")];
        let mut form = Modal::form("New", fields, new_space());
        assert_eq!(press(&mut form, &typed("ab")), Closed::No);
        assert_eq!(press(&mut form, &[KeyCode::Left, KeyCode::Char('z'), KeyCode::Enter]), Closed::No);
        assert_eq!(press(&mut form, &[KeyCode::Backspace, KeyCode::Char('y')]), Closed::No);
        assert_eq!(press(&mut form, &[KeyCode::Enter]), Closed::Done(new_space(), vec!["azb".into(), "~/y".into()]));
        assert_eq!(press(&mut form, &[KeyCode::Esc]), Closed::Cancelled);
        // ctrl+s confirms from any field.
        let mut form = Modal::form("New", vec![Field::new("Name", "a", ""), Field::new("Path", "", "")], new_space());
        let save = KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL);
        assert_eq!(form.key(&save), Closed::Done(new_space(), vec!["a".into(), String::new()]));
    }

    #[test]
    fn fields_edit_like_a_shell_line() {
        let mut field = Field::new("", "one two thr\u{e9}e", "");
        let ctrl = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
        field.key(&ctrl('w'));
        assert_eq!(field.value, "one two ");
        field.key(&KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
        field.key(&ctrl('u'));
        assert_eq!((field.value.as_str(), field.cursor), (" ", 0));
        field.insert("pas\nted\u{e9}");
        field.key(&KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(field.value, "pasted ");
    }

    #[test]
    fn a_picker_filters_by_every_word() {
        let items = ["koalaty main", "koalaty feat-x", "atlas"]
            .iter()
            .enumerate()
            .map(|(i, label)| Item::new(*label, format!("s{i}")))
            .collect();
        let mut picker = Modal::Picker(Picker::new("Go to", items, Intent::Goto));
        assert_eq!(press(&mut picker, &[KeyCode::Down, KeyCode::Down]), Closed::No);
        assert_eq!(press(&mut picker.clone(), &[KeyCode::Enter]), Closed::Done(Intent::Goto, vec!["s2".into()]));
        assert_eq!(press(&mut picker, &typed("FEAT koal")), Closed::No);
        assert_eq!(press(&mut picker.clone(), &[KeyCode::Enter]), Closed::Done(Intent::Goto, vec!["s1".into()]));
        assert_eq!(press(&mut picker, &typed("zzz")), Closed::No);
        assert_eq!(press(&mut picker, &[KeyCode::Enter]), Closed::Cancelled);
    }

    #[test]
    fn codes_narrow_the_rows_and_a_full_code_opens_its_row() {
        let coded = |code: &str| Item { code: code.into(), ..Item::new(format!("row {code}"), code) };
        let items = vec![coded("1"), coded("11"), coded("111"), coded("112"), coded("2"), coded("21"), coded("211")];
        let mut modal = Modal::Picker(Picker::new("Go to", items, Intent::Goto));
        assert_eq!(press(&mut modal, &typed("2")), Closed::No);
        let Modal::Picker(picker) = &modal else { unreachable!() };
        assert_eq!(picker.matches().iter().map(|(item, _)| item.code.as_str()).collect::<Vec<_>>(), ["2", "21", "211"]);
        assert_eq!(press(&mut modal, &typed("1")), Closed::No);
        assert_eq!(press(&mut modal, &typed("1")), Closed::Done(Intent::Goto, vec!["211".into()]));
    }

    #[test]
    fn a_picker_takes_digits_wraps_and_offers_the_typed_text() {
        let items = vec![Item::new("one", "1"), Item::new("two", "2"), Item::new("three", "3")];
        let mut picker = Picker::new("Go to", items, Intent::Goto);
        picker.quick = true;
        picker.next = Some((KeyCode::Char(' '), KeyModifiers::CONTROL));
        picker.fallback = Some("run".into());
        let mut modal = Modal::Picker(picker);
        assert_eq!(press(&mut modal.clone(), &[KeyCode::Char('2')]), Closed::Done(Intent::Goto, vec!["2".into()]));
        assert_eq!(
            press(&mut modal.clone(), &[KeyCode::Up, KeyCode::Enter]),
            Closed::Done(Intent::Goto, vec!["3".into()])
        );
        let next = KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL);
        let mut cycled = modal.clone();
        cycled.key(&next);
        cycled.key(&next);
        assert_eq!(press(&mut cycled, &[KeyCode::Enter]), Closed::Done(Intent::Goto, vec!["3".into()]));
        // Once text is typed, digits are text, and the last row offers it as is.
        assert_eq!(press(&mut modal, &typed("ls 2")), Closed::No);
        assert_eq!(press(&mut modal, &[KeyCode::Enter]), Closed::Done(Intent::Goto, vec![format!("{TYPED}ls 2")]));
    }

    #[test]
    fn a_question_takes_yes_or_no() {
        let ask = || Modal::Confirm { question: "Remove?".into(), intent: Intent::RemoveSpace { space: "s1".into() } };
        let intent = Intent::RemoveSpace { space: "s1".into() };
        assert_eq!(press(&mut ask(), &[KeyCode::Char('x')]), Closed::No);
        assert_eq!(press(&mut ask(), &[KeyCode::Char('y')]), Closed::Done(intent.clone(), vec![]));
        assert_eq!(press(&mut ask(), &[KeyCode::Char('n')]), Closed::Declined(intent));
    }
}
