//! A plugin's panel: a box over the panes that the program draws line by
//! line, and whose keys go to the program. One panel is open at a time. The
//! key that leaves input mode always closes it, so no program can hold the
//! keyboard.

use super::api::{BAD_PARAMS, Refusal, clean, refuse};
use crate::app::App;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};
use serde_json::{Value, json};

/// The most lines a panel keeps, and the widest a line is, in columns.
const LINES: usize = 500;
const COLUMNS: usize = 400;

/// A width or a height: a share of the screen, or a count of cells.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Size {
    Share(f64),
    Cells(u16),
}

impl Size {
    /// A number up to 1 is a share, a larger one counts cells. None for anything else.
    fn parse(value: &Value, default: f64) -> Option<Size> {
        match value.as_f64() {
            None if value.is_null() => Some(Size::Share(default)),
            Some(n) if n > 0.0 && n <= 1.0 => Some(Size::Share(n)),
            Some(n) if n > 1.0 && n <= 1000.0 => Some(Size::Cells(n as u16)),
            _ => None,
        }
    }

    fn of(self, whole: u16) -> u16 {
        match self {
            Size::Share(share) => (f64::from(whole) * share).round() as u16,
            Size::Cells(cells) => cells,
        }
    }
}

/// A piece of a line with its look.
#[derive(Clone, Debug, PartialEq)]
struct Run {
    text: String,
    color: Option<String>,
    bg: Option<String>,
    bold: bool,
    dim: bool,
}

pub struct Panel {
    plugin: String,
    run: u64,
    id: String,
    title: String,
    footer: String,
    width: Size,
    height: Size,
    /// Whether esc goes to the program instead of closing the panel.
    all_keys: bool,
    lines: Vec<Vec<Run>>,
    /// Where the program wants the cursor: a column and a line of its content.
    cursor: Option<(u16, u16)>,
    /// The size of the content as the program was last told.
    told: (u16, u16),
}

impl Panel {
    pub fn plugin(&self) -> &str {
        &self.plugin
    }
}

/// The lines of a `panel.draw`: each a string, or a list of strings and of spans.
fn lines(value: &Value) -> Vec<Vec<Run>> {
    let run = |span: &Value| match span.as_str() {
        Some(text) => Run { text: text.to_string(), color: None, bg: None, bold: false, dim: false },
        None => Run {
            text: span["text"].as_str().unwrap_or("").to_string(),
            color: span["color"].as_str().map(String::from),
            bg: span["bg"].as_str().map(String::from),
            bold: span["bold"].as_bool().unwrap_or(false),
            dim: span["dim"].as_bool().unwrap_or(false),
        },
    };
    let line = |line: &Value| {
        let mut room = COLUMNS;
        let runs: Vec<Run> = match line.as_array() {
            Some(spans) => spans.iter().map(run).collect(),
            None => vec![run(line)],
        };
        // Each piece is cleaned, and the line as a whole is no wider than a line may be.
        let fit = |mut run: Run| {
            run.text = clean(&run.text, room);
            room -= unicode_width::UnicodeWidthStr::width(run.text.as_str()).min(room);
            run
        };
        runs.into_iter().map(fit).filter(|run| !run.text.is_empty()).collect()
    };
    value.as_array().into_iter().flatten().take(LINES).map(line).collect()
}

/// Where a panel is on a screen: the box with its border. None when the screen is too small for one.
fn place(panel: &Panel, screen: Rect) -> Option<Rect> {
    // The content has a border around it and a column of room at each side.
    let width = (panel.width.of(screen.width) + 4).clamp(16, screen.width.saturating_sub(2).max(16));
    let height = (panel.height.of(screen.height) + 2).clamp(3, screen.height.saturating_sub(2).max(3));
    (width <= screen.width && height <= screen.height).then(|| {
        Rect::new(screen.x + (screen.width - width) / 2, screen.y + (screen.height - height) / 2, width, height)
    })
}

/// The size of a panel's content on a screen.
fn content(panel: &Panel, screen: Rect) -> (u16, u16) {
    place(panel, screen).map_or((0, 0), |frame| (frame.width.saturating_sub(4), frame.height.saturating_sub(2)))
}

/// Draws the open panel. The outer None is for no panel, the inner one for a panel without a cursor.
pub fn draw(buf: &mut Buffer, app: &App) -> Option<Option<(u16, u16)>> {
    let panel = app.plugins.live.panel.as_ref()?;
    let Some(frame) = place(panel, buf.area) else {
        return Some(None);
    };
    let inner = crate::ui::panel(buf, frame, &panel.title, &panel.footer, "");
    let inner = Rect { x: inner.x + 1, width: inner.width.saturating_sub(2), ..inner };
    let look = |run: &Run| {
        let mut style = Style::new();
        if let Some(color) = &run.color {
            style = style.fg(crate::ui::theme_color(color));
        }
        if let Some(bg) = &run.bg {
            style = style.bg(crate::ui::theme_color(bg));
        }
        if run.bold {
            style = style.add_modifier(Modifier::BOLD);
        }
        if run.dim {
            style = style.add_modifier(Modifier::DIM);
        }
        style
    };
    for (row, line) in panel.lines.iter().take(inner.height as usize).enumerate() {
        let spans: Vec<Span> = line.iter().map(|run| Span::styled(run.text.as_str(), look(run))).collect();
        Paragraph::new(Line::from(spans)).render(Rect { y: inner.y + row as u16, height: 1, ..inner }, buf);
    }
    let cursor = panel.cursor.filter(|(x, y)| *x < inner.width && *y < inner.height);
    Some(cursor.map(|(x, y)| (inner.x + x, inner.y + y)))
}

impl App {
    /// `panel.open`: opens a panel for a program. Gives the size of its content.
    pub(crate) fn open_panel(&mut self, plugin: &str, params: &Value) -> Result<Value, Refusal> {
        let text = |key: &str, columns: usize| clean(params[key].as_str().unwrap_or(""), columns);
        let id = text("id", 40);
        if id.is_empty() {
            return Err((BAD_PARAMS, "panel.open needs an id".into()));
        }
        let (Some(width), Some(height)) = (Size::parse(&params["width"], 0.6), Size::parse(&params["height"], 0.6))
        else {
            return Err((BAD_PARAMS, "width and height are a share up to 1 or a count of cells".into()));
        };
        let all_keys = match params["keys"].as_str() {
            None => false,
            Some("all") => true,
            Some(other) => return Err((BAD_PARAMS, format!("keys is \"all\" or left out, not {other:?}"))),
        };
        let Some(run) = self.plugins.live.run_of(plugin) else {
            return refuse("the program is gone");
        };
        // Opening its own panel again only changes it. Any other panel needs the user's go.
        if !self
            .plugins
            .live
            .panel
            .as_ref()
            .is_some_and(|open| open.plugin == plugin && open.run == run && open.id == id)
        {
            if self.plugins.live.panel.is_some() {
                return refuse("another panel is open");
            }
            self.plugin_may_ask(plugin)?;
        }
        let title = match text("title", 60) {
            title if title.is_empty() => plugin.to_string(),
            title => title,
        };
        let footer = match text("footer", 60) {
            footer if footer.is_empty() => format!("{} closes", crate::ui::chord_name(self.config.leave_input)),
            footer => footer,
        };
        let kept = self.plugins.live.panel.take().map(|open| (open.lines, open.cursor)).unwrap_or_default();
        let mut panel = Panel {
            plugin: plugin.to_string(),
            run,
            id,
            title,
            footer,
            width,
            height,
            all_keys,
            lines: kept.0,
            cursor: kept.1,
            told: (0, 0),
        };
        panel.told = content(&panel, Rect::new(0, 0, self.size.0, self.size.1));
        let size = json!({"width": panel.told.0, "height": panel.told.1});
        self.plugins.live.panel = Some(panel);
        self.dirty = true;
        Ok(size)
    }

    /// `panel.draw`: the whole content of the program's panel.
    pub(crate) fn draw_panel(&mut self, plugin: &str, params: &Value) -> Result<Value, Refusal> {
        let Some(panel) =
            self.plugins.live.panel.as_mut().filter(|open| open.plugin == plugin && params["id"] == open.id.as_str())
        else {
            return refuse("that panel is not open");
        };
        panel.lines = lines(&params["lines"]);
        let at = |index: usize| params["cursor"][index].as_u64().and_then(|n| u16::try_from(n).ok());
        panel.cursor = at(0).zip(at(1));
        self.dirty = true;
        Ok(Value::Null)
    }

    /// `panel.close`: the program closes its panel.
    pub(crate) fn close_panel(&mut self, plugin: &str, params: &Value) -> Result<Value, Refusal> {
        if self.plugins.live.panel.take_if(|open| open.plugin == plugin && params["id"] == open.id.as_str()).is_some() {
            self.dirty = true;
        }
        Ok(Value::Null)
    }

    /// Takes a key for the open panel. False when no panel is open.
    pub(crate) fn panel_key(&mut self, key: &KeyEvent) -> bool {
        let Some(panel) = &self.plugins.live.panel else {
            return false;
        };
        let (plugin, id) = (panel.plugin.clone(), panel.id.clone());
        let chord = crate::keys::canonical(key);
        let closes =
            chord == self.config.leave_input || (chord == (KeyCode::Esc, KeyModifiers::NONE) && !panel.all_keys);
        if closes {
            self.plugins.live.panel = None;
            self.dirty = true;
            self.notify_plugin(&plugin, "panel.closed", json!({"panel": id}));
        } else {
            self.plugin_touched(&plugin);
            self.notify_plugin(&plugin, "panel.key", json!({"panel": id, "key": crate::ui::chord_name(chord)}));
        }
        true
    }

    /// Each tick: closes a panel whose program is gone, and tells the program a new size.
    pub(crate) fn pulse_panel(&mut self) {
        let Some(open) = &self.plugins.live.panel else { return };
        let gone = self.plugins.live.run_of(&open.plugin) != Some(open.run);
        let Some(panel) = &mut self.plugins.live.panel else {
            return;
        };
        if gone {
            self.plugins.live.panel = None;
            self.dirty = true;
            return;
        }
        let size = content(panel, Rect::new(0, 0, self.size.0, self.size.1));
        if size != panel.told {
            panel.told = size;
            let (plugin, id) = (panel.plugin.clone(), panel.id.clone());
            self.notify_plugin(&plugin, "panel.size", json!({"panel": id, "width": size.0, "height": size.1}));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(width: Size, height: Size) -> Panel {
        Panel {
            plugin: "p".into(),
            run: 1,
            id: "main".into(),
            title: String::new(),
            footer: String::new(),
            width,
            height,
            all_keys: false,
            lines: Vec::new(),
            cursor: None,
            told: (0, 0),
        }
    }

    #[test]
    fn a_size_is_a_share_or_cells() {
        assert_eq!(Size::parse(&json!(0.5), 0.6), Some(Size::Share(0.5)));
        assert_eq!(Size::parse(&json!(1), 0.6), Some(Size::Share(1.0)));
        assert_eq!(Size::parse(&json!(40), 0.6), Some(Size::Cells(40)));
        assert_eq!(Size::parse(&Value::Null, 0.6), Some(Size::Share(0.6)));
        assert_eq!(Size::parse(&json!(-3), 0.6), None);
        assert_eq!(Size::parse(&json!("wide"), 0.6), None);
    }

    #[test]
    fn a_panel_stays_on_the_screen() {
        let screen = Rect::new(0, 0, 100, 40);
        assert_eq!(place(&panel(Size::Cells(40), Size::Cells(10)), screen), Some(Rect::new(28, 14, 44, 12)));
        // One that asks for more than there is gets what there is, less a margin.
        assert_eq!(place(&panel(Size::Cells(500), Size::Share(1.0)), screen), Some(Rect::new(1, 1, 98, 38)));
        assert_eq!(content(&panel(Size::Cells(500), Size::Share(1.0)), screen), (94, 36));
        assert_eq!(place(&panel(Size::Share(0.5), Size::Share(0.5)), Rect::new(0, 0, 10, 2)), None);
    }

    #[test]
    fn lines_are_strings_or_spans_and_are_cleaned() {
        let drawn = lines(&json!(["plain", [{"text": "a\u{1b}b", "color": "accent", "bold": true}, "c"], 7]));
        assert_eq!(drawn.len(), 3);
        assert_eq!(drawn[0][0].text, "plain");
        assert_eq!(
            (drawn[1][0].text.as_str(), drawn[1][0].color.as_deref(), drawn[1][0].bold),
            ("ab", Some("accent"), true)
        );
        assert_eq!(drawn[1][1].text, "c");
        assert!(drawn[2].is_empty());
        let long = "x".repeat(COLUMNS + 50);
        assert_eq!(lines(&json!([[long.clone(), long]]))[0].iter().map(|run| run.text.len()).sum::<usize>(), COLUMNS);
        assert_eq!(lines(&json!(vec!["l"; LINES + 9])).len(), LINES);
    }
}
