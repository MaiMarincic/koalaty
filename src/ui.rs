//! Drawing: the sidebar, the top row, the panes of the visible tab, the
//! tab bar, dialogs, the help box and the selection.

use crate::app::{App, Geometry, View, urgency};
use crate::keys::{Chord, Mode};
use crate::modal::{Field, Item, Modal};
use crate::state::LOCAL;
use crate::visual::Visual;
use crate::vt::{self, Width};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph, Widget, Wrap};
use unicode_width::UnicodeWidthStr;

/// The colours to draw with: the theme of the config, see `theme.rs`.
fn palette() -> &'static crate::theme::Theme {
    crate::theme::get()
}

/// The glyphs to draw with: the set of the config, see `icons.rs`.
fn icons() -> &'static crate::icons::Icons {
    crate::icons::get()
}

/// Rows of a picker's list.
const PICKER_ROWS: usize = 14;

/// The colours a plugin can name, under the names of the Herdr app's theme, and a few of koalaty's own.
fn named_colors() -> [(&'static str, Color); 18] {
    let look = palette();
    [
        ("foreground", look.text),
        ("muted", look.muted),
        ("dim", look.faint),
        ("accent", look.accent),
        ("working", look.yellow),
        ("blocked", look.red),
        ("done", look.green),
        ("idle", look.faint),
        ("chrome", look.bar_bg),
        ("surface", look.panel_bg),
        ("selected", look.select_bg),
        ("border", look.faint),
        ("red", look.red),
        ("green", look.green),
        ("yellow", look.yellow),
        ("teal", look.teal),
        ("violet", look.violet),
        ("peach", look.peach),
    ]
}

/// The colour of a name a plugin gave. A name that is not known is the text's own colour.
pub fn theme_color(name: &str) -> Color {
    named_colors().iter().find(|(known, _)| *known == name).map_or(palette().text, |(_, color)| *color)
}

/// Every colour a plugin can name, as the config writes colours: `#rrggbb`, or the
/// name or number of one of the terminal's own, or `default`.
pub fn theme() -> Vec<(&'static str, String)> {
    named_colors().iter().map(|(name, color)| (*name, crate::theme::color_name(*color))).collect()
}

fn fg(color: Color) -> Style {
    Style::new().fg(color)
}

fn bold(color: Color) -> Style {
    Style::new().fg(color).add_modifier(Modifier::BOLD)
}

fn color(c: vt::Color) -> Color {
    match c {
        vt::Color::Default => Color::Reset,
        vt::Color::Palette(i) => Color::Indexed(i),
        vt::Color::Rgb(r, g, b) => Color::Rgb(r, g, b),
    }
}

fn style(s: vt::CellStyle) -> Style {
    let mut modifier = Modifier::empty();
    for (on, flag) in [
        (s.bold, Modifier::BOLD),
        (s.italic, Modifier::ITALIC),
        (s.faint, Modifier::DIM),
        (s.inverse, Modifier::REVERSED),
        (s.invisible, Modifier::HIDDEN),
        (s.strikethrough, Modifier::CROSSED_OUT),
        (s.underline, Modifier::UNDERLINED),
    ] {
        if on {
            modifier |= flag;
        }
    }
    Style::new().fg(color(s.fg)).bg(color(s.bg)).add_modifier(modifier)
}

fn status_color(status: &str) -> Color {
    match status {
        "working" => palette().yellow,
        "blocked" | "error" => palette().red,
        "done" => palette().green,
        _ => palette().faint,
    }
}

fn line(buf: &mut Buffer, area: Rect, spans: Vec<Span>) {
    Paragraph::new(Line::from(spans)).render(Rect { height: area.height.min(1), ..area }, buf);
}

fn line_right(buf: &mut Buffer, area: Rect, spans: Vec<Span>) {
    Paragraph::new(Line::from(spans).right_aligned()).render(Rect { height: area.height.min(1), ..area }, buf);
}

fn cut_to(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_string();
    }
    // Room for the sign that says text was cut.
    let ellipsis = icons().ellipsis;
    let mut out = String::new();
    for c in text.chars() {
        if out.width() + 1 + ellipsis.width() > width {
            break;
        }
        out.push(c);
    }
    out + ellipsis
}

/// `~/x` for a path under the home folder.
fn short_path(path: &str) -> String {
    let home = std::env::home_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    match path.strip_prefix(&home) {
        Some(rest) if !home.is_empty() => format!("~{rest}"),
        _ => path.to_string(),
    }
}

/// The key that leaves input mode, as this terminal can send it.
fn leave_name(app: &App) -> String {
    chord_name(crate::keys::shown_leave(app.config.leave_input, app.kitty))
}

/// A chord as the config file writes it.
pub fn chord_name(chord: Chord) -> String {
    use crossterm::event::{KeyCode, KeyModifiers};
    let mut out = String::new();
    let mods = [
        (KeyModifiers::CONTROL, "ctrl+"),
        (KeyModifiers::ALT, "alt+"),
        (KeyModifiers::SHIFT, "shift+"),
        (KeyModifiers::SUPER, "super+"),
    ];
    for (flag, name) in mods {
        if chord.1.contains(flag) {
            out.push_str(name);
        }
    }
    match chord.0 {
        KeyCode::Char(' ') => out.push_str("space"),
        KeyCode::BackTab => out.push_str("shift+tab"),
        KeyCode::Char(c) => out.push(c),
        KeyCode::F(n) => out.push_str(&format!("f{n}")),
        other => out.push_str(&format!("{other:?}").to_lowercase()),
    }
    out
}

/// A terminal's screen inside `area`.
pub fn draw_view(buf: &mut Buffer, area: Rect, view: &mut View) {
    view.render.for_each_cell(|x, y, text, cell_style, wide| {
        if x >= area.width || y >= area.height || wide == Width::Spacer {
            return;
        }
        // A pane that reaches past the frame, while a resize is on its way, draws what fits.
        let Some(cell) = buf.cell_mut((area.x + x, area.y + y)) else { return };
        // A control character, such as DEL, would be an instruction to the terminal koalaty runs in.
        let blank = text.is_empty() || text.chars().any(char::is_control);
        cell.set_symbol(if blank { " " } else { text });
        cell.set_style(style(cell_style));
    });
}

pub fn draw(buf: &mut Buffer, geometry: &Geometry, app: &mut App) {
    if let Some(area) = geometry.sidebar {
        sidebar(buf, area, app);
    }
    let focus = app.focus().map(String::from);
    for pane in &geometry.panes {
        if pane.framed {
            pane_frame(buf, pane.outer, app, &pane.id, focus.as_deref() == Some(pane.id.as_str()));
        }
        match (app.views.get_mut(&pane.id), app.pane_errors.get(&pane.id)) {
            (Some(view), _) => draw_view(buf, pane.content, view),
            _ if pane.content.is_empty() => {}
            (None, Some(error)) => {
                let close = app.config.keymap.key_of(crate::keys::Action::ClosePane);
                hint(
                    buf,
                    pane.content,
                    &[error.as_str(), &format!("i or enter retries {} {close} closes the pane", icons().separator)],
                );
            }
            (None, None) => hint(buf, pane.content, &["starting"]),
        }
    }
    if geometry.panes.is_empty() {
        let spaces = format!("{}  new space      ", app.config.keymap.key_of(crate::keys::Action::NewSpace));
        hint(
            buf,
            geometry.main,
            &[
                "nothing open",
                &format!(
                    "{spaces}{}  new tab      {}  every command",
                    app.config.keymap.key_of(crate::keys::Action::NewTab),
                    app.config.keymap.key_of(crate::keys::Action::Palette)
                ),
            ],
        );
    }
    if geometry.top.height > 0 {
        top_row(buf, geometry.top, app);
    }
    if geometry.status.height > 0 {
        tab_bar(buf, geometry.status, app);
    }
    if app.help {
        help(buf, buf.area, app);
    }
}

fn hint(buf: &mut Buffer, area: Rect, lines: &[&str]) {
    let top = area.y + area.height.saturating_sub(lines.len() as u16) / 2;
    for (i, text) in lines.iter().enumerate() {
        let at = Rect { y: top + i as u16, height: 1, ..area };
        if at.y < area.bottom() {
            let look = if i == 0 { fg(palette().muted) } else { fg(palette().faint) };
            Paragraph::new(Line::from(Span::styled(*text, look)).centered()).render(at, buf);
        }
    }
}

/// An agent's terminal title without the spinner in front.
fn clean_title(title: &str) -> &str {
    title.trim_start_matches(|c: char| !c.is_alphanumeric())
}

/// A pane's frame, as herdr draws it: a box around the pane with its title
/// in the top edge, in the accent colour when the pane has the focus.
fn pane_frame(buf: &mut Buffer, outer: Rect, app: &App, pane: &str, focused: bool) {
    let edge = if focused { palette().accent } else { palette().frame };
    let kind = if focused { icons().frame_focused } else { icons().frame };
    Block::bordered().border_set(kind).border_style(fg(edge)).render(outer, buf);
    if outer.width <= 6 {
        return;
    }
    let term = app.term_of_pane(pane);
    let name = term.map_or("starting", |t| t.program());
    let mut spans =
        vec![Span::styled(format!(" {name} "), if focused { bold(palette().accent) } else { fg(palette().muted) })];
    if let Some(status) = term.and_then(|t| t.shown()) {
        spans.push(Span::styled(format!("{} ", icons().dot), fg(status_color(status))));
        spans.push(Span::styled(format!("{status} "), fg(palette().muted)));
    }
    let zoomed = app.state.active().and_then(|s| s.tab()).is_some_and(|t| t.zoom);
    if zoomed {
        spans.push(Span::styled("zoom ", fg(palette().yellow)));
    }
    let room = outer.width as usize - 4;
    let used: usize = spans.iter().map(Span::width).sum();
    let title = term.map_or("", |t| clean_title(&t.title));
    if !title.is_empty() && title != name && room > used + 6 {
        spans.push(Span::styled(format!("{} ", cut_to(title, room - used - 1)), fg(palette().faint)));
    }
    line(buf, Rect { x: outer.x + 2, y: outer.y, width: room as u16, height: 1 }, spans);
}

// ---- sidebar ----

/// One line of the sidebar: text from the left, text from the right, and its background.
#[derive(Clone)]
struct SideLine {
    left: Vec<Span<'static>>,
    right: Vec<Span<'static>>,
    back: Color,
}

impl SideLine {
    fn new(left: Vec<Span<'static>>) -> Self {
        SideLine { left, right: Vec::new(), back: palette().sidebar_bg }
    }
}

fn draw_lines(buf: &mut Buffer, area: Rect, lines: &[SideLine]) {
    for (n, row) in lines.iter().enumerate().take(area.height as usize) {
        let at = Rect { y: area.y + n as u16, height: 1, ..area };
        buf.set_style(at, Style::new().bg(row.back));
        let used: usize = row.right.iter().map(Span::width).sum();
        line(buf, Rect { width: at.width.saturating_sub(used as u16), ..at }, row.left.clone());
        line_right(buf, at, row.right.clone());
    }
}

/// A section's heading: its name, then a rule to the edge.
fn heading(label: &str, look: Color, width: usize) -> SideLine {
    let rule = width.saturating_sub(label.width() + 3);
    SideLine::new(vec![
        Span::styled(format!(" {label} "), bold(look)),
        Span::styled(icons().rule.repeat(rule), fg(palette().rule)),
    ])
}

/// The mark of an agent's status: `!` needs you, a dot for done and working, a ring for idle.
fn status_mark(status: &str) -> Span<'static> {
    match status {
        "blocked" => Span::styled("! ", bold(palette().red)),
        "idle" => Span::styled(format!("{} ", icons().ring), fg(palette().faint)),
        _ => Span::styled(format!("{} ", icons().dot), fg(status_color(status))),
    }
}

/// The icon of the program an agent is, and its colour.
fn agent_icon(program: &str) -> (&'static str, Color) {
    use crate::agents::Tint;
    let (icon, tint) = crate::icons::agent(program, icons());
    let color = match tint {
        Tint::Peach => palette().peach,
        Tint::Text => palette().text,
        Tint::Blue => palette().accent,
        Tint::Violet => palette().violet,
        Tint::Green => palette().green,
        Tint::Teal => palette().teal,
        Tint::Yellow => palette().yellow,
        Tint::Muted => palette().muted,
    };
    (icon, color)
}

/// An agent in the sidebar, on two rows. First its program's icon and its
/// space, with how long it has had its status, its machine's icon and its
/// mark on the right. Under that what it is doing.
fn agent_rows(app: &App, agent: &crate::app::Agent, width: usize) -> Vec<SideLine> {
    let here = app.focus() == Some(agent.pane.as_str());
    let idle = agent.status == "idle" && !here;
    let back = if here { palette().panel_bg } else { palette().sidebar_bg };
    let edge = || match here {
        true => Span::styled(format!("{} ", icons().edge), fg(palette().accent)),
        false => Span::raw("  "),
    };
    let (icon, tint) = agent_icon(&agent.app);
    let name = if here { bold(palette().bright) } else { bold(if idle { palette().muted } else { palette().text }) };
    let left = vec![
        edge(),
        Span::styled(format!("{icon} "), fg(if idle { palette().faint } else { tint })),
        Span::styled(agent.space.clone(), name),
    ];
    let mut right = Vec::new();
    let since = app.agent_since(agent);
    if !since.is_empty() {
        right.push(Span::styled(format!(" {since}"), fg(palette().faint)));
    }
    let online = app.machine_online(&agent.machine);
    right.push(Span::styled(
        format!(" {}  ", app.machine_icon(&agent.machine)),
        fg(if online { palette().teal } else { palette().faint }),
    ));
    right.push(status_mark(agent.status));
    let doing = if agent.detail.is_empty() { agent.program.as_str() } else { agent.detail.as_str() };
    let under = vec![
        edge(),
        Span::raw("  "),
        Span::styled(cut_to(doing, width.saturating_sub(5)), fg(if here { palette().muted } else { palette().faint })),
    ];
    vec![SideLine { left, right, back }, SideLine { left: under, right: Vec::new(), back }]
}

/// The rows of some blocks, each a heading or an agent, in `room` rows.
/// Agents that do not fit give way to a count.
fn fit(blocks: &[(bool, Vec<SideLine>)], room: usize) -> Vec<SideLine> {
    let rows = |blocks: &[(bool, Vec<SideLine>)]| blocks.iter().flat_map(|(_, rows)| rows.clone()).collect::<Vec<_>>();
    if blocks.iter().map(|(_, rows)| rows.len()).sum::<usize>() <= room {
        return rows(blocks);
    }
    let (mut kept, mut used) = (0, 0);
    while kept < blocks.len() && used + blocks[kept].1.len() < room {
        used += blocks[kept].1.len();
        kept += 1;
    }
    // A heading with nothing under it says nothing, the first one aside.
    while kept > 1 && !blocks[kept - 1].0 {
        kept -= 1;
    }
    let hidden = blocks[kept..].iter().filter(|(agent, _)| *agent).count();
    let mut lines = rows(&blocks[..kept]);
    if room > 0 {
        lines.push(SideLine::new(vec![Span::styled(format!("    +{hidden} more"), fg(palette().faint))]));
    }
    lines
}

/// How many rows each of some groups has in `room` rows, given what each
/// needs. Every group has an even share, and one that needs more takes
/// the rows the others leave.
fn share(needs: &[usize], room: usize) -> Vec<usize> {
    let slot = room / needs.len().max(1);
    let mut sizes: Vec<usize> = needs.iter().map(|need| (*need).min(slot)).collect();
    let mut spare = room.saturating_sub(sizes.iter().sum());
    for (size, need) in sizes.iter_mut().zip(needs) {
        let more = (need - *size).min(spare);
        *size += more;
        spare -= more;
    }
    sizes
}

/// The agents of the sidebar, as the Herdr app lists them: the pinned
/// ones, then under a heading each the ones that need you, are done, work
/// and idle, with an empty row between the groups. `room` rows at most:
/// in a group the last agents give way to a count.
fn agent_lines(app: &App, width: usize, room: usize) -> Vec<SideLine> {
    // The list follows the sidebar's scope. What waits outside it is counted in a last line.
    let shown: Vec<&str> = app.shown_spaces().into_iter().map(|space| space.id.as_str()).collect();
    let (agents, hidden): (Vec<_>, Vec<_>) =
        app.agents().into_iter().partition(|agent| shown.contains(&agent.space_id.as_str()));
    let waiting = hidden.iter().filter(|agent| matches!(agent.status, "blocked" | "done")).count();
    if (agents.is_empty() && waiting == 0) || room < 4 {
        return Vec::new();
    }
    let mut lines = vec![heading("AGENTS", palette().faint, width)];
    let room = room - 1 - usize::from(waiting > 0);
    // A group under its heading. Pinned agents are a group of their own.
    let group = |name: &'static str| -> Vec<(bool, Vec<SideLine>)> {
        let of_group: Vec<_> = agents
            .iter()
            .filter(|a| if a.pinned { name == "Pinned" } else { crate::app::section(a.status) == name })
            .collect();
        let look = match name {
            "Needs you" => palette().red,
            "Done" => palette().green,
            "Working" => palette().yellow,
            _ => palette().muted,
        };
        let title = SideLine::new(vec![
            Span::styled(format!(" {name} "), bold(look)),
            Span::styled(of_group.len().to_string(), fg(palette().faint)),
        ]);
        let mut blocks = vec![(false, vec![title])];
        blocks.extend(of_group.into_iter().map(|agent| (true, agent_rows(app, agent, width))));
        blocks
    };
    let groups: Vec<_> = ["Pinned", "Needs you", "Done", "Working", "Idle"]
        .into_iter()
        .map(group)
        .filter(|blocks| blocks.len() > 1)
        .collect();
    // A group before another one ends on an empty row.
    let gap = |at: usize| usize::from(at + 1 < groups.len());
    let needs: Vec<usize> = groups
        .iter()
        .enumerate()
        .map(|(at, blocks)| blocks.iter().map(|(_, rows)| rows.len()).sum::<usize>() + gap(at))
        .collect();
    for (at, size) in share(&needs, room).into_iter().enumerate() {
        lines.extend(fit(&groups[at], size.saturating_sub(gap(at))));
        if gap(at) > 0 && size > 0 {
            lines.push(SideLine::new(Vec::new()));
        }
    }
    if waiting > 0 {
        let blocked = hidden.iter().any(|agent| agent.status == "blocked");
        let mut row =
            SideLine::new(vec![Span::styled(format!(" {waiting} waiting outside the scope"), fg(palette().muted))]);
        row.right = vec![status_mark(if blocked { "blocked" } else { "done" })];
        lines.push(row);
    }
    lines
}

/// The sidebar. On top the spaces, machine by machine as the Herdr app
/// lists them. Under them the agents, and at the bottom the machines when
/// there is more than this one.
fn sidebar(buf: &mut Buffer, area: Rect, app: &App) {
    Clear.render(area, buf);
    buf.set_style(area, Style::new().bg(palette().sidebar_bg));
    let width = area.width as usize;
    let map = &app.config.keymap;
    let visible = |id: &str| app.state.active_space.as_deref() == Some(id);

    let mut machines_block: Vec<SideLine> = Vec::new();
    // Machines matter once there is another one to be down.
    if !app.machines.is_empty() {
        let bottom = &mut machines_block;
        bottom.push(SideLine::new(Vec::new()));
        bottom.push(heading("MACHINES", palette().faint, width));
        let mut machines: Vec<&str> = vec![LOCAL];
        machines.extend(app.machines.iter().map(|m| m.name.as_str()));
        for name in machines {
            let state = app.machines.iter().find(|m| m.name == name).map_or("connected", |m| m.state.as_str());
            let look = match state {
                "connected" | "ready" | "up" => palette().green,
                "connecting" => palette().yellow,
                _ => palette().red,
            };
            let label = crate::ops::machine_label(name).to_string();
            let mut row = SideLine::new(vec![
                Span::styled(format!("  {}  ", app.machine_icon(name)), fg(look)),
                Span::styled(label, fg(palette().muted)),
            ]);
            if look != palette().green {
                row.right = vec![Span::styled(format!("{state} "), fg(palette().faint))];
            }
            bottom.push(row);
        }
    }
    // The agents have the lower half of what the machines leave, as in the Herdr app.
    let above = (area.height as usize).saturating_sub(machines_block.len());
    let room = above - above / 2;
    let agents_block = agent_lines(app, width, room);
    let mut bottom = machines_block;
    // How many spaces the sidebar lists, of all there are, and what it is narrowed to.
    let (listed, all) = (app.shown_spaces().len(), app.state.spaces.len());
    let mut count = SideLine::new(vec![Span::styled(
        format!(" {listed}/{all} spaces"),
        fg(if listed < all { palette().accent } else { palette().faint }),
    )]);
    if !app.state.scope.is_empty() {
        count.left.push(Span::styled(format!("  {}", app.state.scope.join(", ")), fg(palette().muted)));
    }
    for (text, color) in crate::plugins::api::segments(app, crate::plugins::Place::Sidebar).into_iter().take(3) {
        bottom.push(SideLine::new(vec![Span::styled(format!(" {text}"), fg(color))]));
    }
    bottom.push(count);
    let pinned = (bottom.len() as u16).min(area.height.saturating_sub(6));
    draw_lines(buf, Rect { y: area.bottom() - pinned, height: pinned, ..area }, &bottom);

    let top = Rect { height: area.height - pinned, ..area };
    let groups = app.groups();
    if groups.is_empty() {
        let how = format!("{} opens a space", map.key_of(crate::keys::Action::NewSpace));
        return hint(buf, top, &["no space is open", &how]);
    }

    // A bar across the top, in line with the top row. It has the koala.
    let mut title = SideLine::new(vec![Span::styled(format!(" {}", icons().logo), bold(palette().on_accent))]);
    title.back = palette().title_bg;
    let count = app.shown_spaces().len();
    if count > 1 {
        title.right = vec![Span::styled(format!("{count} "), fg(palette().on_accent_muted).bg(palette().title_bg))];
    }
    let fixed = vec![title, SideLine::new(Vec::new())];

    // The list: every space, under its machine once there is more than this one.
    let several = groups.iter().any(|group| group.machine != LOCAL);
    let mut tree: Vec<SideLine> = Vec::new();
    let mut focus = 0;
    for (at, group) in groups.iter().enumerate() {
        if several {
            if at > 0 {
                tree.push(SideLine::new(Vec::new()));
            }
            // The icon alone, in colour while the machine is up. Its name is under MACHINES.
            let online = app.machine_online(&group.machine);
            let icon = format!(" {} ", app.machine_icon(&group.machine));
            let mut row = SideLine::new(vec![
                Span::styled(icon, fg(if online { palette().teal } else { palette().faint })),
                Span::styled(icons().rule.repeat(width.saturating_sub(4)), fg(palette().rule)),
            ]);
            if !online {
                row.right = vec![Span::styled(" offline ", fg(palette().red))];
            }
            tree.push(row);
        }
        for space in &group.spaces {
            if visible(&space.id) {
                focus = tree.len();
            }
            tree.extend(space_lines(app, space));
        }
    }
    // With agents the spaces have the upper half. A list taller than its
    // room scrolls to keep the visible space on screen.
    let half = if agents_block.is_empty() { top.height as usize } else { top.height as usize / 2 };
    let room = half.saturating_sub(fixed.len());
    let skip = if tree.len() > room { (focus + 5).saturating_sub(room).min(tree.len() - room) } else { 0 };
    draw_lines(buf, top, &fixed);
    let below = Rect { y: top.y + fixed.len() as u16, height: room as u16, ..top };
    draw_lines(buf, below, &tree[skip..]);
    let under = Rect { y: top.y + half as u16, height: top.height.saturating_sub(half as u16), ..top };
    draw_lines(buf, under, &agents_block);
}

/// A space in the sidebar, on two rows. First its name, with its count of
/// tabs on the right. Under that its branch and what it changes, or
/// its folder outside git, with a mark per agent on the right. The visible
/// space is a lighter block with a bar down its left edge.
fn space_lines(app: &App, space: &crate::state::Space) -> Vec<SideLine> {
    let visible = app.state.active_space.as_deref() == Some(space.id.as_str());
    let offline = !app.machine_online(&space.machine);
    let back = if visible { palette().panel_bg } else { palette().sidebar_bg };
    let edge = || match visible {
        true => Span::styled(format!("{}  ", icons().edge), fg(palette().accent)),
        false => Span::raw("   "),
    };
    // A worktree hangs under its repository.
    let nested = app.nested(space);
    let mut left = vec![edge()];
    if nested {
        left.push(Span::styled(format!("{} ", icons().nested), fg(palette().faint)));
    }
    // Names are bold: a terminal has one letter size, so weight is what sets them apart.
    left.push(Span::styled(
        app.space_name(space),
        bold(if visible {
            palette().bright
        } else if offline {
            palette().muted
        } else {
            palette().text
        }),
    ));
    let mut right = Vec::new();
    if space.tabs.len() > 1 {
        right.push(Span::styled(format!("{}{} ", space.tabs.len(), icons().tabs), fg(palette().faint)));
    }
    let name = SideLine { left, right, back };

    let mut left = vec![edge(), Span::raw(if nested { "  " } else { "" })];
    // Outside git the state is known and has no branch: the folder is shown, as before the state arrived.
    match app.git.get(&space.id).filter(|git| !git.branch.is_empty()) {
        Some(git) => {
            left.push(Span::styled(
                format!("{} {}", icons().branch, git.branch),
                fg(if visible { palette().muted } else { palette().faint }),
            ));
            let counts = [
                (icons().ahead, git.ahead, palette().teal),
                (icons().behind, git.behind, palette().teal),
                ("+", git.added, palette().green),
                ("-", git.deleted, palette().red),
                ("!", git.conflicts, palette().red),
            ];
            for (sign, count, color) in counts.into_iter().filter(|(_, count, _)| *count > 0) {
                left.push(Span::styled(format!(" {sign}{count}"), fg(color)));
            }
        }
        None => left.push(Span::styled(short_path(&space.path), fg(palette().faint))),
    }
    // One mark per agent of the space, the most urgent first.
    let mut statuses: Vec<&str> =
        app.terms.iter().filter(|t| t.space.as_deref() == Some(space.id.as_str())).filter_map(|t| t.shown()).collect();
    statuses.sort_by_key(|status| std::cmp::Reverse(urgency(Some(status))));
    let mut right = vec![Span::raw(" ")];
    right.extend(statuses.into_iter().take(6).map(status_mark));
    vec![name, SideLine { left, right, back }]
}

/// The row above the panes: the space, git state, and the status lines of
/// user actions.
fn top_row(buf: &mut Buffer, area: Rect, app: &App) {
    buf.set_style(area, Style::new().bg(palette().bar_bg).fg(palette().text));
    let Some(space) = app.state.active() else { return };
    let gap = || Span::styled("   ", fg(palette().faint));
    let mut spans = vec![Span::raw(" ")];
    spans.push(Span::styled(app.space_name(space), bold(palette().accent)));
    if let Some(git) = app.git.get(&space.id).filter(|git| !git.branch.is_empty()) {
        spans.push(gap());
        spans.push(Span::styled(format!("{} {}", icons().branch, git.branch), fg(palette().violet)));
        let counts = [
            (icons().ahead, git.ahead, palette().teal),
            (icons().behind, git.behind, palette().teal),
            ("+", git.staged, palette().green),
            ("~", git.changed, palette().yellow),
            ("?", git.untracked, palette().muted),
            ("!", git.conflicts, palette().red),
        ];
        for (sign, count, color) in counts.into_iter().filter(|(_, count, _)| *count > 0) {
            spans.push(Span::styled(format!(" {sign}{count}"), fg(color)));
        }
    }
    for (index, action) in app.config.actions.iter().enumerate().filter(|(_, a)| a.show) {
        let Some(text) = app.statuses.get(&format!("{index}:{}", space.id)).filter(|t| !t.is_empty()) else { continue };
        spans.push(gap());
        if !action.name.is_empty() {
            spans.push(Span::styled(format!("{} ", action.name), fg(palette().faint)));
        }
        spans.push(Span::styled(cut_to(text, 48), fg(palette().text)));
    }
    // What plugins show, while the row has room to spare.
    for (text, color) in crate::plugins::api::segments(app, crate::plugins::Place::Top) {
        let used: usize = spans.iter().map(Span::width).sum();
        if used + text.width() + 27 <= area.width as usize {
            spans.push(gap());
            spans.push(Span::styled(text, fg(color)));
        }
    }
    // Where this is, at the right: the machine, then the folder.
    let mut right = Vec::new();
    if space.machine != LOCAL {
        let offline = if app.machine_online(&space.machine) { "" } else { " offline" };
        right.push(Span::styled(
            format!("{} {}{offline}  ", app.machine_icon(&space.machine), space.machine),
            fg(palette().teal),
        ));
    }
    right.push(Span::styled(format!("{} ", short_path(&space.path)), fg(palette().faint)));
    let used: usize = spans.iter().map(Span::width).sum();
    let room = (area.width as usize).saturating_sub(used + 2);
    // Without room for both, the folder goes first: the machine says more.
    while !right.is_empty() && right.iter().map(Span::width).sum::<usize>() > room {
        right.pop();
    }
    line_right(buf, area, right);
    line(buf, Rect { width: (area.width as usize).min(used) as u16, ..area }, spans);
}

/// The bottom row: the mode, the tabs of the visible space, and messages.
fn tab_bar(buf: &mut Buffer, area: Rect, app: &App) {
    let (name, badge) = match app.mode {
        Mode::Normal => (" NORMAL ".to_string(), palette().accent),
        Mode::Visual => (" VISUAL ".to_string(), palette().violet),
        Mode::Input => (" INPUT ".to_string(), palette().green),
        Mode::Overlay => (format!(" {} ", app.overlay_name.to_uppercase()), palette().green),
    };
    let (right, right_look) = match (&app.message, app.mode) {
        (Some((text, _)), _) => (text.clone(), fg(palette().text)),
        (None, _) if !app.jobs.is_empty() => {
            (format!("{} {}", app.jobs.join(", "), icons().ellipsis), fg(palette().yellow))
        }
        (None, Mode::Input) => (format!("{} normal", leave_name(app)), fg(palette().faint)),
        (None, _) => (format!("space commands  {}  ? keys", icons().separator), fg(palette().faint)),
    };
    buf.set_style(area, Style::new().bg(palette().bar_bg).fg(palette().text));
    let mut spans =
        vec![Span::styled(name.clone(), Style::new().fg(palette().on_accent).bg(badge).add_modifier(Modifier::BOLD))];
    let typed = app.pending.map_or(String::new(), String::from);
    if !typed.is_empty() {
        spans.push(Span::styled(format!(" {typed}"), bold(palette().yellow)));
    }
    // A message may take most of the row; the tabs come back when it goes.
    let most = if app.message.is_some() { area.width.saturating_sub(area.width / 4) } else { area.width / 2 };
    let right_width = (right.width() + 2).min(most as usize) as u16;
    // What plugins show, left of the hint. A message, or a row too short, has no place for it.
    let mut segments = if app.message.is_some() {
        Vec::new()
    } else {
        crate::plugins::api::segments(app, crate::plugins::Place::Bottom)
    };
    // Counted as usize: a plugin may fill many segments, and a name may be long.
    let width_of = |segments: &[(String, Color)]| segments.iter().map(|(text, _)| text.width() + 2).sum::<usize>();
    while width_of(&segments) > (area.width / 4) as usize {
        segments.pop();
    }
    let segments_width = width_of(&segments) as u16;
    let room = (area.width as usize).saturating_sub(name.width() + right_width as usize + segments_width as usize + 4);
    if let Some(space) = app.state.active() {
        // One cell per tab: its number, name, pane count, zoom and status.
        let cells: Vec<(Vec<Span>, usize)> = (0..space.tabs.len())
            .map(|index| {
                let tab = &space.tabs[index];
                let active = index == space.active_tab;
                let back = if active { palette().here_bg } else { palette().bar_bg };
                let number = if active { bold(palette().bright) } else { fg(palette().faint) };
                let text = if active { bold(palette().bright) } else { fg(palette().muted) };
                let panes = tab.layout.panes();
                let mut cell = vec![
                    Span::styled(format!(" {} ", index + 1), number.bg(back)),
                    Span::styled(app.tab_name(space, index), text.bg(back)),
                ];
                if panes.len() > 1 {
                    let zoom = if tab.zoom { " zoom" } else { "" };
                    cell.push(Span::styled(
                        format!(" {}{}{zoom}", icons().panes, panes.len()),
                        fg(if active { palette().muted } else { palette().faint }).bg(back),
                    ));
                }
                let statuses = panes.iter().filter_map(|p| app.term_of_pane(p)?.shown());
                if let Some(status) = statuses.max_by_key(|s| urgency(Some(s))) {
                    cell.push(Span::styled(format!(" {}", icons().dot), fg(status_color(status)).bg(back)));
                }
                cell.push(Span::styled(" ", Style::new().bg(back)));
                let width = cell.iter().map(Span::width).sum();
                (cell, width)
            })
            .collect();
        // Skip tabs on the left until the active one fits.
        let mut first = 0;
        // The active tab, kept inside the list whatever the document says.
        let active = space.active_tab.min(cells.len().saturating_sub(1));
        while first < active && cells[first..=active].iter().map(|(_, w)| w + 1).sum::<usize>() > room {
            first += 1;
        }
        spans.push(Span::styled(
            if first > 0 { format!(" {}", icons().more_left) } else { "  ".to_string() },
            fg(palette().faint),
        ));
        let mut used = 0;
        for (cell, width) in cells.into_iter().skip(first) {
            if used + width > room {
                spans.push(Span::styled(icons().more_right, fg(palette().faint)));
                break;
            }
            used += width + 1;
            spans.extend(cell);
            spans.push(Span::raw(" "));
        }
    }
    line(buf, area, spans);
    let at = Rect::new(area.x + area.width - right_width, area.y, right_width.saturating_sub(1), 1);
    line_right(buf, at, vec![Span::styled(cut_to(&right, at.width as usize), right_look)]);
    if segments_width > 0 {
        let at = Rect::new(at.x.saturating_sub(segments_width), area.y, segments_width, 1);
        line(
            buf,
            at,
            segments.into_iter().flat_map(|(text, color)| [Span::styled(text, fg(color)), Span::raw("  ")]).collect(),
        );
    }
}

// ---- dialogs ----

/// A cleared, rounded box. Returns the area inside its border.
pub(crate) fn panel(buf: &mut Buffer, frame: Rect, title: &str, footer: &str, keys: &str) -> Rect {
    Clear.render(frame, buf);
    let mut block = Block::bordered()
        .border_set(icons().frame)
        .border_style(fg(palette().accent))
        .style(Style::new().bg(palette().bar_bg).fg(palette().text))
        .title(Line::from(Span::styled(format!(" {title} "), bold(palette().accent))));
    if !footer.is_empty() {
        block =
            block.title_bottom(Line::from(Span::styled(format!(" {footer} "), fg(palette().faint))).right_aligned());
    }
    if !keys.is_empty() {
        block = block.title_bottom(Line::from(Span::styled(format!(" {keys} "), fg(palette().muted))));
    }
    let inner = block.inner(frame);
    block.render(frame, buf);
    inner
}

fn help(buf: &mut Buffer, area: Rect, app: &App) {
    let leave = leave_name(app);
    let held = app.config.layer.map(|mods| chord_name((crossterm::event::KeyCode::Char(' '), mods)));
    let held = held.map_or("off".to_string(), |name| name.trim_end_matches("space").to_string());
    let mut left: Vec<(String, &str)> = vec![("ANY MODE".into(), ""), (leave, "normal mode, from input and visual")];
    if app.config.pane_focus {
        left.push(("ctrl+h j k l".into(), "focus pane"));
    }
    for overlay in &app.config.overlays {
        left.push((chord_name(overlay.key), overlay.name.as_str()));
    }
    left.extend([
        (format!("{held}1-9"), "tab n"),
        (format!("{held}key"), "that normal-mode key"),
        (String::new(), ""),
        ("NORMAL MODE".into(), ""),
    ]);
    use crate::keys::Action as A;
    use crate::state::Direction as D;
    let map = &app.config.keymap;
    // The keys of some commands on one line. The second key alone when they share a first: `s a h p`.
    let keys = |actions: &[A]| {
        let all: Vec<String> = actions.iter().map(|a| map.key_of(*a)).filter(|k| !k.is_empty()).collect();
        let first = all.first().and_then(|k| k.split_once(' ')).map(|(first, _)| first.to_string());
        match first {
            Some(first) if all.iter().all(|k| k.starts_with(&format!("{first} "))) => {
                let rest: Vec<&str> = all.iter().map(|k| &k[first.len() + 1..]).collect();
                format!("{first} + {}", rest.join(" "))
            }
            _ if all.iter().any(|k| k.contains(' ')) => all.join(", "),
            _ => all.join(" "),
        }
    };
    let rows: [(&[A], &str); 30] = [
        (&[A::Enter(Mode::Input)], "input mode"),
        (&[A::Palette], "every command"),
        (&[A::ScopeProjects, A::ScopeAll], "sidebar: pick projects, show every space"),
        (&[A::Spaces], "switch space, last used first"),
        (&[A::SearchAll, A::Agents], "search all, agents"),
        (&[A::Goto, A::SearchKeys], "search spaces by machine, keys"),
        (&[A::NextSpace, A::PreviousSpace], "next, previous space in the sidebar"),
        (&[A::PreviousGroup, A::NextGroup], "previous, next machine"),
        (&[A::Back, A::Forward], "back, forward through visited places"),
        (&[A::PreviousTab, A::NextTab], "previous, next tab"),
        (&[A::NextAttention, A::PreviousAttention], "next, previous agent that waits"),
        (&[A::StepAgent { forward: true }, A::StepAgent { forward: false }], "next, previous agent of the sidebar"),
        (
            &[A::AgentHistory { forward: false }, A::AgentHistory { forward: true }],
            "back, forward through visited agents",
        ),
        (&[A::NewSpace, A::NewTab], "add a space like this one, a tab"),
        (&[A::Split(D::Left), A::Split(D::Down), A::Split(D::Up), A::Split(D::Right)], "add a pane toward"),
        (&[A::ClosePane, A::CloseTab, A::RemoveSpace], "close the pane, the tab, the space"),
        (&[A::NewWorktree, A::RemoveWorktree], "add a git worktree. close the space and delete its worktree"),
        (&[A::CopyInfo, A::CopyFolder], "copy where this pane is, its folder"),
        (&[A::RenameTab, A::RenameSpace], "rename the tab, the space"),
        (&[A::PinAgent], "pin or unpin the agent"),
        (&[A::Resize(D::Left), A::Resize(D::Down), A::Resize(D::Up), A::Resize(D::Right)], "resize, until another key"),
        (
            &[A::SwapPane(D::Left), A::SwapPane(D::Down), A::SwapPane(D::Up), A::SwapPane(D::Right)],
            "rearrange: move the pane",
        ),
        (&[A::Zoom], "zoom the pane"),
        (&[A::ToggleSidebar], "show or hide the sidebar"),
        (
            &[A::SidebarWidth { wider: true }, A::SidebarWidth { wider: false }],
            "sidebar wider, narrower, until another key",
        ),
        (&[A::Settings], "settings: keys"),
        (&[A::Actions], "actions of the config"),
        (&[A::Enter(Mode::Visual)], "visual mode: copy text"),
        (&[A::Search { forward: false }, A::Links, A::Yank], "visual: search up, open link, copy line"),
        (&[A::ToggleHelp, A::Quit], "this help, quit"),
    ];
    for (actions, what) in rows {
        let shown = keys(actions);
        if !shown.is_empty() {
            left.push((shown, what));
        }
    }
    left.push(("1-9".into(), "tab n"));
    let mut right: Vec<(String, &str)> = vec![
        ("IN A PANEL".into(), ""),
        ("type".into(), "filter"),
        ("enter".into(), "open the row"),
        ("digits".into(), "navigator: a row by its numbers, such as 231"),
        ("ctrl+key".into(), "the commands in its footer"),
        (String::new(), ""),
        ("VISUAL".into(), ""),
    ];
    right.extend(crate::keys::VISUAL_HELP.iter().map(|(keys, what)| (keys.to_string(), *what)));
    let keyed: Vec<_> = app.config.actions.iter().filter_map(|a| Some((a.key?, a))).collect();
    if !keyed.is_empty() {
        right.push((String::new(), ""));
        right.push(("ACTIONS".into(), ""));
        for (key, action) in keyed {
            right.push((chord_name(key), action.name.as_str()));
        }
    }
    let column = |rows: &[(String, &str)]| -> Vec<Line<'static>> {
        let key_width = rows.iter().map(|(k, _)| k.width()).max().unwrap_or(0);
        rows.iter()
            .map(|(key, what)| {
                let look = if what.is_empty() { bold(palette().accent) } else { fg(palette().yellow) };
                Line::from(vec![
                    Span::styled(format!("{key:<key_width$}  "), look),
                    Span::styled(what.to_string(), fg(palette().text)),
                ])
            })
            .collect()
    };
    let (left, right) = (column(&left), column(&right));
    let widths = [&left, &right].map(|lines| lines.iter().map(Line::width).max().unwrap_or(0) as u16);
    let width = (widths[0] + widths[1] + 9).min(area.width);
    let height = (left.len().max(right.len()) as u16 + 4).min(area.height);
    let frame = Rect::new(area.x + (area.width - width) / 2, area.y + (area.height - height) / 2, width, height);
    let inner = panel(buf, frame, "keys", "any key closes", "");
    let inner = Rect {
        x: inner.x + 2,
        y: inner.y + 1,
        width: inner.width.saturating_sub(3),
        height: inner.height.saturating_sub(1),
    };
    Paragraph::new(left).render(Rect { width: widths[0].min(inner.width), ..inner }, buf);
    let used = widths[0] + 3;
    if inner.width > used {
        Paragraph::new(right).render(Rect { x: inner.x + used, width: inner.width - used, ..inner }, buf);
    }
}

/// A field's text cut to `width` columns around its cursor, and the cursor's column in it.
fn field_window(field: &Field, width: usize) -> (String, usize) {
    let before = field.value[..field.cursor].width();
    let skip = (before + 1).saturating_sub(width);
    let mut out = String::new();
    let mut column = 0;
    for c in field.value.chars() {
        let w = unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
        if column >= skip && column + w <= skip + width {
            out.push(c);
        }
        column += w;
    }
    (out, before.saturating_sub(skip))
}

/// `text` with the characters at `hits` (counted from `offset`) in the accent colour.
fn highlighted(text: &str, offset: usize, hits: &[usize], base: Style) -> Vec<Span<'static>> {
    let mut spans: Vec<Span> = Vec::new();
    for (i, c) in text.chars().enumerate() {
        let look =
            if hits.contains(&(offset + i)) { base.fg(palette().accent).add_modifier(Modifier::BOLD) } else { base };
        match spans.last_mut() {
            Some(last) if last.style == look => last.content.to_mut().push(c),
            _ => spans.push(Span::styled(c.to_string(), look)),
        }
    }
    spans
}

/// One row of a picker. `number` is the quick-pick digit, or a blank that keeps its column.
fn picker_row(
    buf: &mut Buffer,
    at: Rect,
    item: &Item,
    hits: &[usize],
    number: Option<String>,
    selected: bool,
    marked: Option<bool>,
) {
    let back = if selected { palette().select_bg } else { palette().bar_bg };
    buf.set_style(at, Style::new().bg(back));
    let base = Style::new().bg(back);
    let mut spans = vec![Span::styled(if selected { icons().bar } else { " " }, base.fg(palette().accent))];
    // A panel with marks has a column for them.
    if let Some(marked) = marked {
        spans.push(Span::styled(
            if marked { format!("{} ", icons().check) } else { "  ".to_string() },
            base.fg(palette().green),
        ));
    }
    if let Some(number) = number {
        spans.push(Span::styled(
            format!("{number} "),
            base.fg(if selected { palette().accent } else { palette().muted }),
        ));
    }
    match &item.dot {
        Some(status) => spans.push(Span::styled(format!("{} ", icons().dot), base.fg(status_color(status)))),
        None => spans.push(Span::styled("  ", base)),
    }
    let label = item.label.chars().count();
    let weight = if selected { Modifier::BOLD } else { Modifier::empty() };
    spans.extend(highlighted(&item.label, 0, hits, base.fg(palette().text).add_modifier(weight)));
    let hint_width = item.hint.width() + 2;
    let used: usize = spans.iter().map(Span::width).sum();
    let room = (at.width as usize).saturating_sub(used + hint_width + 2);
    if !item.detail.is_empty() && room > 4 {
        spans.push(Span::styled("  ", base));
        spans.extend(highlighted(&cut_to(&item.detail, room), label + 1, hits, base.fg(palette().muted)));
    }
    line(buf, Rect { width: at.width.saturating_sub(hint_width as u16), ..at }, spans);
    let detail = item.detail.chars().count();
    let mut hint = highlighted(&item.hint, label + detail + 2, hits, base.fg(palette().faint));
    hint.push(Span::styled(" ", base));
    line_right(buf, at, hint);
}

/// Draws the open dialog. Returns where the text cursor goes.
pub fn draw_modal(buf: &mut Buffer, app: &App) -> Option<(u16, u16)> {
    let modal = app.modal.as_ref()?;
    let screen = buf.area;
    let matches = match modal {
        Modal::Picker(picker) => picker.matches(),
        _ => Vec::new(),
    };
    let (title, width, rows, footer) = match modal {
        Modal::Form(form) => {
            let footer = format!("tab next {0} ctrl+s saves {0} esc cancels", icons().separator);
            (form.title.clone(), 78, form.fields.len() as u16 * 2 + 1, footer)
        }
        Modal::Picker(picker) => {
            let shown = matches.len().clamp(1, PICKER_ROWS) as u16;
            let header = u16::from(!picker.header.is_empty());
            (
                picker.title.clone(),
                picker.width,
                shown + 2 + header,
                format!("{}/{}", matches.len(), picker.items.len()),
            )
        }
        Modal::Capture { title, .. } => {
            (title.clone(), 60, 4, format!("enter for one key {} esc cancels", icons().separator))
        }
        Modal::Confirm { question, .. } => {
            let width = 60u16.min(screen.width.saturating_sub(4));
            let lines = (question.width() as u16).div_ceil(width.saturating_sub(6).max(1));
            ("confirm".to_string(), 60, lines + 3, String::new())
        }
    };
    let width = screen.width.saturating_sub(4).min(width);
    let height = (rows + 2).min(screen.height);
    if width < 16 || height < 3 {
        return None;
    }
    let frame = Rect::new((screen.width - width) / 2, (screen.height - height) / 4, width, height);
    let keys = match modal {
        Modal::Picker(picker) => {
            let named = picker
                .commands
                .iter()
                .map(|(chord, name, _)| format!("{} {name}", chord_name(*chord).replace("ctrl+", "^")));
            named.collect::<Vec<_>>().join("  ")
        }
        _ => String::new(),
    };
    let inner = panel(buf, frame, &title, &footer, &keys);
    let row = |i: u16| Rect { x: inner.x + 1, y: inner.y + i, width: inner.width.saturating_sub(2), height: 1 };
    let mut cursor = None;
    match modal {
        Modal::Form(form) => {
            let label_width = form.fields.iter().map(|f| f.label.width()).max().unwrap_or(0) + 2;
            // A form taller than the screen shows the fields around the focused one.
            let fits = (inner.height as usize / 2).max(1);
            let first = (form.focus + 1).saturating_sub(fits);
            for (i, field) in form.fields.iter().enumerate().skip(first) {
                let at = row((i - first) as u16 * 2 + 1);
                if at.y >= inner.bottom() {
                    break;
                }
                let room = (at.width as usize).saturating_sub(label_width);
                let focused = i == form.focus;
                let look = if focused { bold(palette().accent) } else { fg(palette().muted) };
                let (text, column) = field_window(field, room.saturating_sub(1));
                // The value sits on a darker strip, so an empty field still shows where to type.
                let well = Rect { x: at.x + label_width as u16, width: room as u16, ..at };
                buf.set_style(well, Style::new().bg(if focused { palette().select_bg } else { palette().panel_bg }));
                let value = match (field.value.is_empty(), focused) {
                    (true, true) => Span::styled(cut_to(&field.hint, room.saturating_sub(2)), fg(palette().faint)),
                    (true, false) => Span::raw(""),
                    _ => Span::styled(text, fg(palette().text)),
                };
                line(buf, at, vec![Span::styled(field.label.clone(), look)]);
                line(buf, Rect { x: well.x + 1, width: well.width.saturating_sub(1), ..well }, vec![value]);
                if focused {
                    cursor = Some((well.x + 1 + column as u16, at.y));
                    // What tab would type, on the free row under the field.
                    let below = Rect { x: well.x + 1, y: at.y + 1, width: well.width.saturating_sub(1), ..at };
                    let found = &form.completion.candidates;
                    if !found.is_empty() && below.y < inner.bottom() {
                        let last = |c: &String| {
                            c.trim_end_matches('/')
                                .rsplit('/')
                                .next()
                                .map(|n| format!("{n}{}", if c.ends_with('/') { "/" } else { "" }))
                        };
                        let names: Vec<String> = found.iter().filter_map(last).collect();
                        let text = cut_to(&names.join("  "), (below.width as usize).saturating_sub(5));
                        line(
                            buf,
                            below,
                            vec![Span::styled("tab  ", fg(palette().accent)), Span::styled(text, fg(palette().muted))],
                        );
                    }
                }
            }
        }
        Modal::Picker(picker) => {
            let at = row(0);
            let (text, column) = field_window(&picker.filter, at.width.saturating_sub(3) as usize);
            let shown = match text.is_empty() {
                true => Span::styled(picker.filter.hint.clone(), fg(palette().faint)),
                false => Span::styled(text, bold(palette().text)),
            };
            line(buf, at, vec![Span::styled(format!("{} ", icons().prompt), bold(palette().accent)), shown]);
            cursor = Some((at.x + 2 + column as u16, at.y));
            let numbered = picker.quick && picker.filter.value.is_empty();
            let top = picker.selected.saturating_sub(PICKER_ROWS - 1);
            let header = u16::from(!picker.header.is_empty());
            if header > 0 {
                let at = Rect { x: inner.x, width: inner.width, ..row(2) };
                line(buf, at, vec![Span::styled(cut_to(&picker.header, at.width as usize), fg(palette().faint))]);
            }
            for (i, (item, hits)) in matches.iter().enumerate().skip(top).take(PICKER_ROWS) {
                let at = Rect { x: inner.x, width: inner.width, ..row((i - top) as u16 + 2 + header) };
                if at.y >= inner.bottom() {
                    break;
                }
                let number = numbered.then(|| if i < 9 { (i + 1).to_string() } else { " ".to_string() });
                // Rows with codes show them in a column of their own.
                let coded = picker.items.iter().map(|item| item.code.len()).max().unwrap_or(0);
                let number = if coded > 0 { Some(format!("{:<coded$}", item.code)) } else { number };
                let marked = picker.marks.as_ref().map(|marks| marks.contains(&item.value));
                picker_row(buf, at, item, hits, number, i == picker.selected, marked);
            }
            if matches.is_empty() && inner.height > 2 + header {
                line(buf, row(2 + header), vec![Span::styled("  nothing matches", fg(palette().faint))]);
            }
        }
        Modal::Capture { keys, .. } => {
            let typed = if keys.is_empty() {
                Span::styled("press one key, or two", fg(palette().faint))
            } else {
                Span::styled(crate::keys::show_keys(keys), bold(palette().yellow))
            };
            line(buf, row(1), vec![Span::styled("  key  ", fg(palette().muted)), typed]);
        }
        Modal::Confirm { question, .. } => {
            let text = Rect {
                x: inner.x + 2,
                y: inner.y + 1,
                width: inner.width.saturating_sub(4),
                height: inner.height.saturating_sub(2),
            };
            Paragraph::new(question.as_str()).style(fg(palette().text)).wrap(Wrap { trim: true }).render(text, buf);
            let keys = vec![
                Span::styled(" y", bold(palette().green)),
                Span::styled(" yes   ", fg(palette().muted)),
                Span::styled("n", bold(palette().red)),
                Span::styled(" no", fg(palette().muted)),
            ];
            line(buf, row(inner.height.saturating_sub(1)), keys);
        }
    }
    cursor
}

/// Marks the selected cells on top of a drawn frame.
pub fn draw_selection(buf: &mut Buffer, visual: &Visual) {
    let area = buf.area;
    for y in 0..area.height {
        let Some((from, to)) = visual.drawn_columns(y) else { continue };
        for x in from..=to.min(area.width.saturating_sub(1)) {
            // A screen without columns has no cell to mark.
            let Some(cell) = buf.cell_mut((area.x + x, area.y + y)) else { break };
            cell.set_style(cell.style().add_modifier(Modifier::REVERSED));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_field_shows_the_part_around_its_cursor() {
        let mut field = Field::new("", "abcdefghij", "");
        assert_eq!(field_window(&field, 20), ("abcdefghij".to_string(), 10));
        assert_eq!(field_window(&field, 5), ("ghij".to_string(), 4));
        field.cursor = 2;
        assert_eq!(field_window(&field, 5), ("abcde".to_string(), 2));
        // A dialog too narrow for the field draws nothing instead of failing.
        assert_eq!(field_window(&field, 0), (String::new(), 0));
    }

    #[test]
    fn chords_are_named_as_the_config_writes_them() {
        use crate::keys::parse_chord;
        for spec in ["ctrl+shift+space", "ctrl+space", "shift+tab", "ctrl+alt+p", "M", "f5", "ctrl+;"] {
            assert_eq!(chord_name(parse_chord(spec).unwrap()), spec);
        }
    }

    #[test]
    fn matched_letters_are_marked_by_position() {
        let spans = highlighted("koalaty", 3, &[3, 5, 6, 40], Style::new());
        let parts: Vec<(&str, bool)> =
            spans.iter().map(|s| (s.content.as_ref(), s.style.fg == Some(palette().accent))).collect();
        assert_eq!(parts, [("k", true), ("o", false), ("al", true), ("aty", false)]);
    }

    #[test]
    fn groups_share_the_rows() {
        assert_eq!(share(&[4, 3, 5], 30), [4, 3, 5]);
        // One that needs more than its share takes what the others leave.
        assert_eq!(share(&[20, 3, 5], 30), [20, 3, 5]);
        assert_eq!(share(&[40, 3, 40], 30), [17, 3, 10]);
        assert_eq!(share(&[], 30), Vec::<usize>::new());
    }

    #[test]
    fn agents_without_room_give_way_to_a_count() {
        let rows = |n: usize| (0..n).map(|_| SideLine::new(Vec::new())).collect::<Vec<_>>();
        let blocks = vec![(false, rows(1)), (true, rows(2)), (true, rows(2)), (false, rows(1)), (true, rows(2))];
        assert_eq!(fit(&blocks, 8).len(), 8);
        let text = |line: &SideLine| line.left.iter().map(|span| span.content.to_string()).collect::<String>();
        // Two agents fit, and the heading after them is dropped with its agent.
        let cut = fit(&blocks, 7);
        assert_eq!((cut.len(), text(&cut[5]).trim().to_string()), (6, "+1 more".to_string()));
        let cut = fit(&blocks, 4);
        assert_eq!((cut.len(), text(&cut[3]).trim().to_string()), (4, "+2 more".to_string()));
    }
}
