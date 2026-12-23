//! Drawing on terminals of every small size, in every mode and with every
//! kind of dialog open: nothing may panic, whatever the size is, down to
//! no columns and no rows.

use super::*;
use crate::core::fake::Fake;
use crate::modal::{Field, Intent, Item, Picker};
use crate::shared::Document;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

const SPLITS: &str = include_str!("../../tests/fixtures/app-0.1.21-splits.json");

/// An app on a fake core with spaces on two machines, agents in every
/// status, git state, a status line and a message: all the sidebar and the rows can show.
async fn crowded(fake: &Fake) -> App {
    let (core, _incoming) = Core::connect_to(&fake.path).await.unwrap();
    let (jobs, _done) = mpsc::unbounded_channel();
    let config =
        Config::parse("[[action]]\nname = \"aws\"\nstatus = \"true\"\nshow = true\nkey = \"A\"\nrun = \"true\"")
            .unwrap();
    let mut app = App::new(core, config, true, (80, 24), jobs);
    let document = Document::parse(&serde_json::from_str(SPLITS).unwrap()).unwrap();
    document.apply(&mut app.state, LOCAL);
    document.apply(&mut app.state, "box");
    app.state.active_space = app.state.spaces.first().map(|space| space.id.clone());
    app.machines = vec![
        MachineInfo { name: "box".into(), state: "connected".into(), version: "0.1.23".into() },
        MachineInfo { name: "far".into(), state: "connecting".into(), version: String::new() },
    ];
    let statuses = ["working", "blocked", "done", "idle", "error"];
    let placed: Vec<String> =
        app.state.spaces.iter().flat_map(|space| space.terminals()).map(|(_, address)| address.to_string()).collect();
    for (at, address) in placed.iter().enumerate() {
        let record = json!({
            "address": address, "state": "live", "cwd": "/home/me/Projects/demo", "title": "\u{2733} a long title of what the agent does now",
            "status": {"state": statuses[at % statuses.len()], "app": "claude-code"}, "turn": at, "status_ms": 1,
            "labels": {"herdr.pinned": if at == 0 { "1" } else { "" }},
        });
        app.terms.extend(TermInfo::from_record(&record));
    }
    app.reindex();
    let spaces: Vec<String> = app.state.spaces.iter().map(|space| space.id.clone()).collect();
    for (at, id) in spaces.iter().enumerate() {
        let top = if at % 2 == 0 { "/w/demo" } else { "/wt/demo/fix" };
        let git = GitInfo {
            top: top.into(),
            repo: "/w/demo".into(),
            branch: "a-long-branch-name".into(),
            ahead: 1,
            behind: 2,
            staged: 3,
            changed: 4,
            untracked: 5,
            conflicts: 6,
            added: 70,
            deleted: 80,
        };
        app.git.insert(id.clone(), git);
        app.statuses.insert(format!("0:{id}"), "123456789012".into());
    }
    app
}

/// Gives the panes of the visible tab a screen, as attaching does, with text on it.
fn show_panes(app: &mut App) {
    app.views.clear();
    for pane in app.geometry().panes {
        let size = (pane.content.width.max(1), pane.content.height.max(1));
        let mut view = View::new("t1", 7, size);
        view.vt.write("one \u{4e2d}\u{6587} two\r\nhttps://example.com/a/b\r\n\x1b[1;31mred\x1b[0m $ ".as_bytes());
        view.refresh();
        app.views.insert(pane.id, view);
    }
}

/// Everything koalaty draws in a frame of `size`, as `App::draw` does.
fn frame(app: &mut App, size: (u16, u16)) -> Buffer {
    app.size = size;
    let mut buffer = Buffer::empty(Rect::new(0, 0, size.0, size.1));
    let geometry = app.geometry();
    for pane in &geometry.panes {
        let inside = |rect: Rect| rect.right() <= size.0 && rect.bottom() <= size.1;
        assert!(inside(pane.outer) && inside(pane.content), "pane {:?} leaves a screen of {size:?}", pane.outer);
    }
    ui::draw(&mut buffer, &geometry, app);
    app.frame = buffer.clone();
    if let Some(visual) = &app.visual {
        ui::draw_selection(&mut buffer, visual);
    }
    if let Some((x, y)) = ui::draw_modal(&mut buffer, app) {
        assert!(
            x < size.0.max(1) + 80 && y < size.1.max(1),
            "the dialog's cursor at {x},{y} is off a screen of {size:?}"
        );
    }
    buffer
}

fn sizes() -> impl Iterator<Item = (u16, u16)> {
    let wide = [0u16, 1, 2, 3, 4, 5, 6, 7, 8, 10, 15, 16, 17, 20, 30, 39, 40, 41, 56, 69, 70, 71, 80, 120, 300];
    let tall = [0u16, 1, 2, 3, 4, 5, 6, 7, 8, 10, 12, 24, 60];
    wide.into_iter().flat_map(move |width| tall.into_iter().map(move |height| (width, height)))
}

fn text(buffer: &Buffer) -> String {
    buffer.content.iter().map(|cell| cell.symbol()).collect()
}

#[tokio::test]
async fn a_space_outside_git_shows_its_folder_and_no_branch_icon() {
    let fake = Fake::start();
    let mut app = crowded(&fake).await;
    let branch = crate::icons::get().branch;
    let inside = text(&frame(&mut app, (120, 40)));
    assert!(inside.contains(&format!("{branch} a-long-branch-name")));
    // What `info::git` gives outside git: the folder, and no branch.
    for (at, space) in app.state.spaces.iter_mut().enumerate() {
        space.path = format!("/srv/data/folder{at}");
        let outside = GitInfo { top: space.path.clone(), repo: space.path.clone(), ..GitInfo::default() };
        app.git.insert(space.id.clone(), outside);
    }
    let outside = text(&frame(&mut app, (120, 40)));
    assert!(!outside.contains(branch), "a branch icon without a branch");
    assert!(outside.contains("/srv/data/folder0") && outside.contains("/srv/data/folder1"));
}

#[test]
fn no_control_character_of_a_pane_reaches_the_terminal() {
    // DEL is a character a cell can hold, and Ghostty keeps it. What a cell holds is drawn.
    let mut view = View::new("t1", 7, (20, 3));
    view.vt.write("a\u{7f}b \u{1b}[1mc\u{7f}\r\nok".as_bytes());
    view.refresh();
    let mut held = false;
    view.render.for_each_cell(|_, _, text, _, _| held |= text.chars().any(char::is_control));
    assert!(held, "the screen holds no control character, so this test shows nothing");
    let mut buffer = Buffer::empty(Rect::new(0, 0, 20, 3));
    ui::draw_view(&mut buffer, Rect::new(0, 0, 20, 3), &mut view);
    let drawn = text(&buffer);
    assert!(drawn.contains("ok") && drawn.starts_with('a'), "{drawn:?}");
    assert!(!drawn.chars().any(char::is_control), "{drawn:?}");
}

#[tokio::test]
async fn every_size_draws_in_every_mode() {
    let fake = Fake::start();
    let mut app = crowded(&fake).await;
    for size in sizes() {
        app.size = size;
        for sidebar in [true, false] {
            app.state.sidebar = sidebar;
            for zoom in [false, true] {
                if let Some(tab) = app.state.active_mut().and_then(Space::tab_mut) {
                    tab.zoom = zoom;
                }
                show_panes(&mut app);
                for mode in [Mode::Normal, Mode::Input, Mode::Visual, Mode::Normal] {
                    app.set_mode(mode);
                    frame(&mut app, size);
                }
                app.help = true;
                frame(&mut app, size);
                app.help = false;
            }
        }
    }
    // At a usual size all of it is on screen.
    app.state.sidebar = true;
    show_panes(&mut app);
    let drawn = text(&frame(&mut app, (120, 40)));
    for wanted in ["NORMAL", "AGENTS", "MACHINES", "a-long-branch-name", "Needs you", "agents"] {
        assert!(drawn.contains(wanted), "{wanted} is not drawn");
    }
}

#[tokio::test]
async fn every_size_draws_what_is_missing_and_what_is_said() {
    let fake = Fake::start();
    let mut app = crowded(&fake).await;
    for size in sizes() {
        // Panes without a terminal: starting, and failed with a reason.
        app.views.clear();
        frame(&mut app, size);
        for pane in app.geometry().panes {
            app.pane_errors.insert(pane.id, "the terminal is gone and this is a long reason for it".into());
        }
        app.say("a message that is longer than most terminals are wide, to see where the tabs go when it is said");
        app.jobs = vec!["making a worktree".into(), "copying".into()];
        app.pending = Some('a');
        frame(&mut app, size);
        (app.message, app.pending) = (None, None);
        frame(&mut app, size);
        app.jobs.clear();
        // Nothing open at all, and a scope that hides every space but the visible one.
        let kept = std::mem::take(&mut app.state.spaces);
        frame(&mut app, size);
        app.state.spaces = kept;
        app.state.scope = vec!["nothing".into()];
        frame(&mut app, size);
        app.state.scope.clear();
    }
}

#[tokio::test]
async fn every_size_draws_every_dialog() {
    let fake = Fake::start();
    let mut app = crowded(&fake).await;
    let items: Vec<Item> = (0..40)
        .map(|n| Item {
            detail: format!("detail {n} that is long enough to be cut"),
            hint: "hint".into(),
            dot: Some("working".into()),
            code: format!("{n}"),
            ..Item::new(format!("row {n}"), n.to_string())
        })
        .collect();
    let mut picker = Picker::new("A picker with a long title \u{b7} and a note", items, Intent::Command);
    picker.header = "a header".into();
    picker.selected = 39;
    picker.marks = Some(["3".to_string()].into_iter().collect());
    let mut empty = Picker::new("Nothing", Vec::new(), Intent::Command);
    empty.filter = Field::new("", "typed \u{4e2d}\u{6587} text that is longer than the dialog is wide", "");
    let fields = (0..9)
        .map(|n| Field::new(&format!("Field {n}"), "a value \u{e9} that is longer than its field", "a hint"))
        .collect();
    let mut form = Modal::form("A form", fields, Intent::AddMachine);
    if let Modal::Form(form) = &mut form {
        form.focus = 8;
        form.completion.candidates = vec!["/home/me/Projects/".into(), "/home/me/Pictures/".into()];
    }
    let question = "Close space demo and end its terminals? ".repeat(8);
    let dialogs = vec![
        Modal::Picker(picker),
        Modal::Picker(empty),
        form,
        Modal::form("No fields", Vec::new(), Intent::AddMachine),
        Modal::Capture { title: "Key for zoom".into(), keys: "ab".into(), intent: Intent::Command },
        Modal::Confirm { question, intent: Intent::Command },
    ];
    for dialog in dialogs {
        app.modal = Some(dialog);
        for size in sizes() {
            frame(&mut app, size);
        }
    }
}

#[tokio::test]
async fn visual_mode_moves_and_selects_on_every_size() {
    let fake = Fake::start();
    let mut app = crowded(&fake).await;
    let press = |c: char| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
    for size in sizes().filter(|(width, height)| *width <= 41 && *height <= 8) {
        app.size = size;
        show_panes(&mut app);
        app.set_mode(Mode::Normal);
        frame(&mut app, size);
        app.set_mode(Mode::Visual);
        for key in "vllj$0wbeGggHMLVkko^".chars() {
            app.on_key(press(key)).await.unwrap();
            frame(&mut app, size);
        }
        // The terminal shrinks under a selection.
        frame(&mut app, (size.0 / 2, size.1 / 2));
        app.set_mode(Mode::Normal);
    }
}

#[tokio::test]
async fn a_layout_that_makes_no_sense_still_draws() {
    let fake = Fake::start();
    let mut app = crowded(&fake).await;
    // What another client, or a damaged document, could leave behind.
    fn spoil(node: &mut crate::state::Node, weights: &mut std::vec::IntoIter<f32>) {
        node.weight = weights.next();
        node.children.iter_mut().for_each(|child| spoil(child, weights));
    }
    let mut weights = vec![0.0, -3.0, 1e30, f32::NAN, f32::INFINITY, 1e-30].into_iter();
    for space in &mut app.state.spaces {
        space.active_tab = 99;
        space.tabs.iter_mut().for_each(|tab| spoil(&mut tab.layout, &mut weights));
    }
    let bare = Space { id: "sp-bare".into(), path: "/nowhere".into(), ..Space::default() };
    app.state.spaces.push(bare);
    for active in [app.state.spaces[0].id.clone(), "sp-bare".to_string(), "sp-gone".to_string()] {
        app.state.active_space = Some(active);
        for size in sizes() {
            app.size = size;
            show_panes(&mut app);
            for mode in [Mode::Normal, Mode::Input, Mode::Visual, Mode::Normal] {
                app.set_mode(mode);
                frame(&mut app, size);
            }
        }
    }
}

/// Frames that show all koalaty draws itself: the sidebar and the rows, the help, a list, a form and a question.
fn showcase(app: &mut App, size: (u16, u16)) -> Vec<Buffer> {
    app.state.sidebar = true;
    // No program's own output: only what koalaty draws.
    app.views.clear();
    app.jobs = vec!["making a worktree".into()];
    let mut frames = vec![frame(app, size)];
    app.jobs.clear();
    app.help = true;
    frames.push(frame(app, size));
    app.help = false;
    let items: Vec<Item> = (0..6)
        .map(|n| Item {
            detail: "a detail that is cut ".repeat(9),
            dot: Some("done".into()),
            ..Item::new(format!("row {n}"), n.to_string())
        })
        .collect();
    let mut picker = Picker::new("A list", items, Intent::Command);
    picker.marks = Some(["3".to_string()].into_iter().collect());
    let fields = vec![Field::new("Name", "", "a hint that is longer than the field it is in, so that it is cut short")];
    let question = Modal::Confirm { question: "Close the space?".into(), intent: Intent::Command };
    for dialog in [Modal::Picker(picker), Modal::form("A form", fields, Intent::AddMachine), question] {
        app.modal = Some(dialog);
        frames.push(frame(app, size));
    }
    app.modal = None;
    frames
}

#[tokio::test]
async fn each_set_of_icons_draws_only_what_it_promises() {
    let fake = Fake::start();
    let mut app = crowded(&fake).await;
    app.state.machine_icons.insert("box".into(), "\u{f303}".into());
    for (set, allowed) in [(crate::icons::Set::Unicode, false), (crate::icons::Set::Ascii, true)] {
        crate::icons::set_in_test(Some(set));
        for size in [(120, 40), (60, 20), (41, 8)] {
            for (at, drawn) in showcase(&mut app, size).iter().enumerate() {
                for cell in &drawn.content {
                    let fits = if allowed { cell.symbol().is_ascii() } else { crate::icons::fits(cell.symbol(), set) };
                    assert!(fits, "{:?} in frame {at} of {size:?} is not in the {} set", cell.symbol(), set.word());
                }
            }
        }
        // And no size breaks it: the sign for cut text is three columns wide in ASCII.
        for size in sizes().filter(|(width, height)| *width <= 80 && *height <= 12) {
            showcase(&mut app, size);
        }
    }
    crate::icons::set_in_test(Some(crate::icons::Set::Ascii));
    let drawn = text(&showcase(&mut app, (120, 40))[0]);
    for wanted in ["koalaty", "@ a-long-branch-name", "making a worktree ...", "+-", "* "] {
        assert!(drawn.contains(wanted), "{wanted:?} is not drawn in {drawn}");
    }
    crate::icons::set_in_test(None);
}

#[tokio::test]
async fn every_theme_draws_with_its_own_colours_and_none_draws_with_none() {
    use ratatui::style::Color;
    let fake = Fake::start();
    let mut app = crowded(&fake).await;
    for theme in crate::theme::BUILT_IN {
        crate::theme::set_in_test(Some(theme));
        let own: Vec<Color> = theme.colors().into_iter().map(|(_, color)| color).chain([Color::Reset]).collect();
        for (at, drawn) in showcase(&mut app, (120, 40)).iter().enumerate() {
            for cell in &drawn.content {
                assert!(
                    own.contains(&cell.fg) && own.contains(&cell.bg),
                    "frame {at} of {}: {:?} on {:?} is not of the theme",
                    theme.name,
                    cell.fg,
                    cell.bg
                );
            }
        }
    }
    // What NO_COLOR asks for: not one colour on the screen.
    crate::theme::set_in_test(Some(&crate::theme::PLAIN));
    for drawn in showcase(&mut app, (120, 40)) {
        assert!(drawn.content.iter().all(|cell| cell.fg == Color::Reset && cell.bg == Color::Reset));
    }
    // The terminal theme leaves every colour to the terminal's palette.
    crate::theme::set_in_test(Some(&crate::theme::TERMINAL));
    for drawn in showcase(&mut app, (120, 40)) {
        assert!(
            drawn.content.iter().all(|cell| !matches!(cell.fg, Color::Rgb(..)) && !matches!(cell.bg, Color::Rgb(..)))
        );
    }
    crate::theme::set_in_test(None);
}

#[tokio::test]
async fn an_error_shown_to_the_user_is_not_logged() {
    let fake = Fake::start();
    let mut app = crowded(&fake).await;
    show_panes(&mut app);
    frame(&mut app, (120, 40));
    // A search in visual mode for a word that is not on the screen: the message quotes what was typed.
    let ((), logged) = crate::log::captured(async {
        app.set_mode(Mode::Visual);
        for key in "/hunter2-typed".chars().map(KeyCode::Char).chain([KeyCode::Enter]) {
            app.on_key(KeyEvent::new(key, KeyModifiers::NONE)).await.unwrap();
        }
        let failed: Result<()> = Err(anyhow::anyhow!("xdg-open could not open https://example.com/secret"));
        app.report(failed);
    })
    .await;
    assert_eq!(
        app.message.as_ref().map(|(text, _)| text.as_str()),
        Some("xdg-open could not open https://example.com/secret")
    );
    assert!(!logged.iter().any(|line| line.contains("hunter2") || line.contains("example.com")), "{logged:?}");
}

#[tokio::test]
async fn a_keys_file_with_a_mistake_is_never_written_over() {
    let folder = std::env::temp_dir().join(format!("koalaty-keys-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let keys = folder.join("keys.toml");
    let written = "# my keys\n[normal]\nzoom = \"Z\"\nsplit_right = \"S\nprevious_tab = \"X\"\n";
    std::fs::write(&keys, written).unwrap();
    let (config, problems) = Config::load_from(folder.join("config.toml"), keys.clone()).unwrap();
    assert_eq!(problems.len(), 1);
    assert_eq!(config.keys_trouble.as_ref(), problems.first());
    let fake = Fake::start();
    let mut app = crowded(&fake).await;
    app.config = config;
    let zoom = crate::keys::COMMANDS.iter().position(|command| command.id == "zoom").unwrap();
    let before = app.config.keymap.changes();
    let refused = format!("{:#}", app.rebind(zoom, "U").unwrap_err());
    assert!(refused.starts_with(&format!("{} has a mistake and is not written", keys.display())), "{refused}");
    assert!(
        refused.contains("The default keys are used") && refused.ends_with("Fix the file, then pick Config: reload"),
        "{refused}"
    );
    // Nothing changed: not the keys koalaty runs with, not the file.
    assert_eq!(app.config.keymap.changes(), before);
    assert_eq!(std::fs::read_to_string(&keys).unwrap(), written);
    // A line that names no command is a mistake of the same kind: the file keeps it.
    std::fs::write(&keys, "[normal]\nzoom = \"Z\"\nfly = \"F\"\n").unwrap();
    let (config, _) = Config::load_from(folder.join("config.toml"), keys.clone()).unwrap();
    assert_eq!(config.keys_trouble.as_ref().map(|trouble| trouble.key.as_str()), Some("normal.fly"));
    // A file without one is written as before.
    std::fs::write(&keys, "[normal]\nzoom = \"Z\"\n").unwrap();
    let (config, problems) = Config::load_from(folder.join("config.toml"), keys.clone()).unwrap();
    assert!(problems.is_empty() && config.keys_trouble.is_none());
    let _ = std::fs::remove_dir_all(&folder);
}

#[tokio::test]
async fn config_mistakes_lead_with_their_count_and_stay_until_a_key() {
    let fake = Fake::start();
    let mut app = crowded(&fake).await;
    let problem = |file: &str, key: &str, reason: &str| Problem {
        file: format!("/c/{file}").into(),
        key: key.into(),
        reason: reason.into(),
    };
    let problems = [
        problem(
            "config.toml",
            "keys.leave",
            "unknown field `leave`, expected one of `leave_input`, `nvim_toggle` and many more",
        ),
        problem("config.toml", "[[action]] 2 (deploy)", "needs `send`"),
        problem("keys.toml", "", "not TOML. The default keys are used"),
    ];
    // What the core said at the start does not hide it.
    app.say("the core is older than this koalaty");
    app.say_problems(&problems);
    let said = app.message.as_ref().unwrap().0.clone();
    assert!(
        said.starts_with("3 config mistakes, see koalaty doctor: config.toml: keys.leave: unknown field"),
        "{said}"
    );
    // The count and the pointer are what a narrow row still shows.
    let row = text(&frame(&mut app, (100, 20)));
    assert!(row.contains("3 config mistakes, see koalaty doctor"), "{row}");
    // Nothing takes its place and no time ends it.
    app.say("a machine connected");
    app.message.as_mut().unwrap().1 = Instant::now() - Duration::from_secs(600);
    app.on_tick().await;
    assert_eq!(app.message.as_ref().map(|(text, _)| text.as_str()), Some(said.as_str()));
    // A key does.
    app.on_key(KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE)).await.unwrap();
    assert!(app.message.is_none() && !app.message_held);
    app.say("back to normal");
    assert_eq!(app.message.as_ref().map(|(text, _)| text.as_str()), Some("back to normal"));
    // One mistake in the keys file is named by its file.
    app.say_problems(&problems[2..]);
    assert_eq!(
        app.message.as_ref().unwrap().0,
        "1 config mistake, see koalaty doctor: keys.toml: not TOML. The default keys are used"
    );
}

#[tokio::test]
async fn the_bottom_row_names_a_leave_key_the_terminal_can_send() {
    let fake = Fake::start();
    let mut app = crowded(&fake).await;
    show_panes(&mut app);
    let bottom = |app: &mut App| {
        app.set_mode(Mode::Input);
        let drawn = frame(app, (120, 30));
        let row: String = (0..120).map(|x| drawn[(x, 29)].symbol().to_string()).collect();
        app.set_mode(Mode::Normal);
        row
    };
    assert!(bottom(&mut app).contains("ctrl+; normal"));
    // Without the kitty keyboard protocol ctrl+; cannot arrive, so the fallback is named and works.
    app.kitty = false;
    assert!(bottom(&mut app).contains("ctrl+\\ normal"));
    for sent in [KeyCode::Char('4'), KeyCode::Char('\\')] {
        app.set_mode(Mode::Input);
        // Byte 0x1C, all such a terminal sends for ctrl+\, is ctrl+4 to crossterm.
        app.on_key(KeyEvent::new(sent, KeyModifiers::CONTROL)).await.unwrap();
        assert_eq!(app.mode, Mode::Normal);
    }
    // A configured key that such a terminal sends is the one named.
    app.config.leave_input = (KeyCode::Char('g'), KeyModifiers::CONTROL);
    assert!(bottom(&mut app).contains("ctrl+g normal"));
    // With the protocol ctrl+4 is a key like any other and goes to the program.
    app.kitty = true;
    app.set_mode(Mode::Input);
    app.on_key(KeyEvent::new(KeyCode::Char('4'), KeyModifiers::CONTROL)).await.unwrap();
    assert_eq!(app.mode, Mode::Input);
}
