//! Visual mode: a cursor and a selection over the drawn frame, so anything on
//! screen can be yanked. The pane under the cursor can scroll; the selection
//! then keeps its start in rows that left the screen.

use crate::keys::Motion;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use unicode_width::UnicodeWidthStr;

/// A pane scroll the app has to carry out, because only it owns the terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scroll {
    /// Rows to move the viewport. Up is negative.
    By(i64),
    Top,
    Bottom,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Visual {
    /// Screen cell under the cursor.
    pub cursor: (u16, u16),
    /// Where the selection started: column and screen row. The row leaves
    /// `0..height` when the pane scrolls after the selection began.
    pub anchor: Option<(u16, i64)>,
    pub linewise: bool,
    /// The pane or panel the selection started in. The selection and the
    /// cursor stay inside it, so a yank never takes the neighbour's text.
    pub bounds: Rect,
    /// Set while a full-screen program scrolls itself under the selection.
    /// Such a program keeps its own history, so the rows that leave the
    /// screen are kept here.
    pub follow: Option<Follow>,
}

/// What is known of a pane whose program scrolls itself.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Follow {
    /// The rows of the pane as last drawn, top first.
    rows: Vec<String>,
    /// Which way the content was asked to move down the screen: 1 or -1.
    way: i64,
    /// A scroll was asked for and the program has not shown it yet.
    pub waiting: bool,
    /// The rows of the pane that scroll, once known. The others, such as an input box, stay.
    region: Option<(usize, usize)>,
    /// Rows that were on screen, by their distance below the start of the
    /// selection, laid out in screen columns.
    kept: std::collections::BTreeMap<i64, String>,
}

/// How far the rows of a pane moved down between two pictures of it, and the
/// first and last row that took part, in the newer picture's terms. `way` is
/// the direction asked for. None when the pictures share too little.
pub fn shift(old: &[String], new: &[String], way: i64) -> Option<(i64, (usize, usize))> {
    let n = old.len().min(new.len()) as i64;
    let mut best: Option<(usize, i64, (usize, usize))> = None;
    for by in 1..n {
        let d = by * way.signum();
        // A row that is the same in both pictures stays in place, like a border of an input box: it says nothing.
        let stays = |i: i64| old[i as usize] == new[i as usize];
        let same = |i: &i64| {
            let (i, to) = (*i, *i + d);
            (0..n).contains(&to)
                && !old[i as usize].trim().is_empty()
                && old[i as usize] == new[to as usize]
                && !stays(i)
                && !stays(to)
        };
        let matched: Vec<i64> = (0..n).filter(same).collect();
        let (Some(first), Some(last)) = (matched.first(), matched.last()) else { continue };
        // The rows that moved, and the ones that came in at the edge they left.
        let region = ((*first).min(first + d) as usize, (*last).max(last + d) as usize);
        if best.as_ref().is_none_or(|(count, ..)| matched.len() > *count) {
            best = Some((matched.len(), d, region));
        }
    }
    let (count, d, region) = best?;
    // A few rows that agree can be chance: a blank form, a repeated line.
    (count >= 3 || count as i64 >= n / 2).then_some((d, region))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Blank,
    Word,
    Punctuation,
}

fn class(screen: &Buffer, i: usize) -> Class {
    // Cell `i` of the screen, row by row. Past its end there is nothing.
    match screen.content.get(i).and_then(|cell| cell.symbol().chars().next()) {
        None => Class::Blank,
        Some(c) if c.is_whitespace() => Class::Blank,
        Some(c) if c.is_alphanumeric() || c == '_' => Class::Word,
        Some(_) => Class::Punctuation,
    }
}

impl Visual {
    pub fn new(cursor: (u16, u16)) -> Visual {
        Visual { cursor, anchor: None, linewise: false, bounds: Rect::default(), follow: None }
    }

    /// Starts a selection at the cursor. With one already there, switches its
    /// kind, or drops it when the kind is the same.
    /// `region` is the pane or panel under the cursor.
    pub fn toggle_selection(&mut self, linewise: bool, region: Rect) {
        match self.anchor {
            Some(_) if self.linewise == linewise => (self.anchor, self.follow) = (None, None),
            Some(_) => self.linewise = linewise,
            None => {
                self.anchor = Some((self.cursor.0, self.cursor.1 as i64));
                self.linewise = linewise;
                self.bounds = region;
            }
        }
    }

    fn on_screen(&self, y: i64) -> bool {
        (self.bounds.y as i64..self.bounds.bottom() as i64).contains(&y)
    }

    /// Puts the cursor at the other end of the selection, when that end is on screen.
    pub fn swap_ends(&mut self) {
        if let Some((x, y)) = self.anchor
            && self.on_screen(y)
        {
            self.anchor = Some((self.cursor.0, self.cursor.1 as i64));
            self.cursor = (x, y as u16);
        }
    }

    /// The pane scrolled: `rows` is how far its content moved down the screen.
    pub fn scrolled(&mut self, rows: i64) {
        if let Some((_, y)) = &mut self.anchor {
            *y += rows;
        }
    }

    fn pane_rows(&self, screen: &Buffer) -> Vec<String> {
        let b = self.bounds.intersection(screen.area);
        let pad = " ".repeat(b.x as usize);
        (b.y..b.bottom()).map(|y| format!("{pad}{}", row_text(screen, y, b.x, b.right().saturating_sub(1)))).collect()
    }

    /// A full-screen program under the selection was asked to scroll.
    /// `way` is where its content goes on screen: 1 is down. `screen` is the
    /// frame from before.
    pub fn expect_scroll(&mut self, screen: &Buffer, way: i64) {
        if self.anchor.is_none() {
            return;
        }
        let rows = self.pane_rows(screen);
        let follow = self.follow.get_or_insert_with(Follow::default);
        (follow.rows, follow.way, follow.waiting) = (rows, way.signum(), true);
    }

    /// Gives up waiting for a scroll the program did not show, at the end of its history.
    pub fn stop_waiting(&mut self) {
        if let Some(follow) = &mut self.follow {
            follow.waiting = false;
        }
    }

    /// Takes a new frame of a pane that scrolls itself: when its rows moved,
    /// the selection moves with them and the rows are kept for the yank.
    pub fn followed(&mut self, screen: &Buffer) {
        let rows = self.pane_rows(screen);
        let (Some(follow), Some(anchor)) = (&mut self.follow, &mut self.anchor) else { return };
        if rows == follow.rows {
            return;
        }
        let top = self.bounds.y as i64;
        if let Some((d, (first, last))) = shift(&follow.rows, &rows, follow.way) {
            let keep = |from: &[String], anchor: i64, kept: &mut std::collections::BTreeMap<i64, String>| {
                for (i, row) in from.iter().enumerate().filter(|(i, _)| (first..=last).contains(i)) {
                    kept.insert(top + i as i64 - anchor, row.clone());
                }
            };
            keep(&follow.rows, anchor.1, &mut follow.kept);
            anchor.1 += d;
            keep(&rows, anchor.1, &mut follow.kept);
            (follow.region, follow.waiting) = (Some((first, last)), false);
        }
        follow.rows = rows;
    }

    /// Whether screen row `y` shows what the selection is on. False for a
    /// row the program keeps in place over the rows that scroll, such as its input box.
    fn shows(&self, y: i64) -> bool {
        let at = y - self.bounds.y as i64;
        let scrolls = |(first, last): (usize, usize)| (first as i64..=last as i64).contains(&at);
        self.on_screen(y) && self.follow.as_ref().and_then(|f| f.region).is_none_or(scrolls)
    }

    /// The text of a row a program scrolled away, if it was seen.
    fn kept(&self, y: i64) -> Option<&String> {
        self.follow.as_ref()?.kept.get(&(y - self.anchor?.1))
    }

    /// Moves the cursor by `rows` inside `pane`, stopping at its edges.
    pub fn shift_cursor(&mut self, rows: i64, pane: Rect) {
        let (top, bottom) = (pane.y as i64, (pane.y + pane.height).saturating_sub(1) as i64);
        self.cursor.1 = (self.cursor.1 as i64 + rows).clamp(top, bottom.max(top)) as u16;
    }

    /// Moves the cursor. Returns a scroll when the motion needs rows that are
    /// not on screen. `pane` is the scrollable pane under the cursor, empty
    /// when there is none. `region` is the pane or panel under the cursor:
    /// line and word motions stay inside it.
    pub fn apply(&mut self, motion: Motion, screen: &Buffer, pane: Rect, region: Rect) -> Option<Scroll> {
        let scroll = self.step(motion, screen, pane, region);
        if self.anchor.is_some() && !self.bounds.is_empty() {
            let b = self.bounds;
            self.cursor = (self.cursor.0.clamp(b.x, b.right() - 1), self.cursor.1.clamp(b.y, b.bottom() - 1));
        }
        scroll
    }

    fn step(&mut self, motion: Motion, screen: &Buffer, pane: Rect, region: Rect) -> Option<Scroll> {
        let area = screen.area;
        let (width, height) = (area.width as usize, area.height as usize);
        if width == 0 || height == 0 {
            return None;
        }
        let (x, y) = self.cursor;
        let (right, bottom) = (area.width - 1, area.height - 1);
        let in_pane = pane.contains(ratatui::layout::Position::new(x, y));
        let (pane_top, pane_bottom) = (pane.y, (pane.y + pane.height).saturating_sub(1));
        let here = ratatui::layout::Position::new(x, y);
        let r = if region.contains(here) { region.intersection(area) } else { area };
        // A cursor the screen no longer holds, after it shrank, comes back onto it first.
        if !r.contains(here) {
            self.cursor = (x.min(right), y.min(bottom));
            return None;
        }
        let (screen_width, width) = (width, r.width as usize);
        let index = (y - r.y) as usize * width + (x - r.x) as usize;
        let at = |i: usize| (r.x + (i % width) as u16, r.y + (i / width) as u16);
        let same_row = |a: usize, b: usize| a / width == b / width;
        let last = width * r.height as usize - 1;
        let row = (y - r.y) as usize * width;
        // Cells of the region in reading order.
        let class = |screen: &Buffer, i: usize| {
            class(screen, (r.y as usize + i / width) * screen_width + r.x as usize + i % width)
        };
        match motion {
            Motion::Left => self.cursor.0 = x.saturating_sub(1),
            Motion::Right => self.cursor.0 = (x + 1).min(right),
            Motion::Up if in_pane && y == pane_top => return Some(Scroll::By(-1)),
            Motion::Up => self.cursor.1 = y.saturating_sub(1),
            Motion::Down if in_pane && y == pane_bottom => return Some(Scroll::By(1)),
            Motion::Down => self.cursor.1 = (y + 1).min(bottom),
            Motion::LineStart => self.cursor.0 = r.x,
            Motion::FirstNonBlank => {
                let first = (0..width).find(|c| class(screen, row + c) != Class::Blank);
                self.cursor.0 = r.x + first.unwrap_or(0) as u16;
            }
            Motion::LineEnd => {
                let end = (0..width).rev().find(|c| class(screen, row + c) != Class::Blank);
                self.cursor.0 = r.x + end.unwrap_or(0) as u16;
            }
            Motion::WordForward => {
                let mut j = index;
                let start = class(screen, j);
                while start != Class::Blank && j < last && same_row(j, j + 1) && class(screen, j + 1) == start {
                    j += 1;
                }
                j += 1;
                while j <= last && class(screen, j) == Class::Blank {
                    j += 1;
                }
                if j <= last {
                    self.cursor = at(j);
                }
            }
            Motion::WordBack => {
                let mut j = index;
                while j > 0 {
                    j -= 1;
                    if class(screen, j) != Class::Blank {
                        break;
                    }
                }
                let found = class(screen, j);
                if found != Class::Blank {
                    while j > 0 && same_row(j - 1, j) && class(screen, j - 1) == found {
                        j -= 1;
                    }
                    self.cursor = at(j);
                }
            }
            Motion::WordEnd => {
                let mut j = index + 1;
                while j <= last && class(screen, j) == Class::Blank {
                    j += 1;
                }
                if j <= last {
                    let found = class(screen, j);
                    while j < last && same_row(j, j + 1) && class(screen, j + 1) == found {
                        j += 1;
                    }
                    self.cursor = at(j);
                }
            }
            Motion::ScreenTop => self.cursor.1 = pane_top,
            Motion::ScreenMiddle => self.cursor.1 = pane_top + pane.height / 2,
            Motion::ScreenBottom => self.cursor.1 = pane_bottom,
            Motion::Top => {
                self.cursor = (pane.x, pane_top);
                return Some(Scroll::Top);
            }
            Motion::Bottom => {
                self.cursor.1 = pane_bottom;
                return Some(Scroll::Bottom);
            }
            Motion::HalfPageUp => return Some(Scroll::By(-((pane.height / 2).max(1) as i64))),
            Motion::HalfPageDown => return Some(Scroll::By((pane.height / 2).max(1) as i64)),
            Motion::PageUp => return Some(Scroll::By(-(pane.height.max(1) as i64))),
            Motion::PageDown => return Some(Scroll::By(pane.height.max(1) as i64)),
            Motion::LineUp => return Some(Scroll::By(-1)),
            Motion::LineDown => return Some(Scroll::By(1)),
        }
        None
    }

    /// Both ends of the selection in reading order, as `(column, screen row)`.
    fn ends(&self) -> Option<((u16, i64), (u16, i64))> {
        let anchor = self.anchor?;
        let cursor = (self.cursor.0, self.cursor.1 as i64);
        Some(if (anchor.1, anchor.0) <= (cursor.1, cursor.0) { (anchor, cursor) } else { (cursor, anchor) })
    }

    /// The selected columns of row `y`, inclusive. Rows count like screen
    /// rows and go past the bounds for text that scrolled out.
    pub fn selected_columns(&self, y: i64) -> Option<(u16, u16)> {
        let ((x0, y0), (x1, y1)) = self.ends()?;
        if y < y0 || y > y1 || self.bounds.is_empty() {
            return None;
        }
        let (left, right) = (self.bounds.x, self.bounds.right() - 1);
        if self.linewise {
            return Some((left, right));
        }
        let from = if y == y0 { x0.clamp(left, right) } else { left };
        Some((from, if y == y1 { x1.clamp(left, right) } else { right }))
    }

    /// The selected columns of screen row `y`, for drawing.
    pub fn drawn_columns(&self, y: u16) -> Option<(u16, u16)> {
        self.shows(y as i64).then(|| self.selected_columns(y as i64)).flatten()
    }

    /// The selected text, one line per row, trailing spaces removed. Without a
    /// selection, the row under the cursor inside `region`. `offscreen(y)`
    /// gives the text of a row that scrolled out, laid out in screen columns.
    pub fn text(&self, screen: &Buffer, region: Rect, mut offscreen: impl FnMut(i64) -> String) -> String {
        let Some(((_, y0), (_, y1))) = self.ends() else {
            let (from, to) = (region.x, region.right().saturating_sub(1));
            return row_text(screen, self.cursor.1, from, to).trim().to_string();
        };
        let mut lines = Vec::new();
        for y in y0..=y1 {
            let Some((from, to)) = self.selected_columns(y) else { continue };
            let line = match self.kept(y) {
                _ if self.shows(y) => row_text(screen, y as u16, from, to),
                Some(kept) => slice_columns(kept, from, to),
                None if self.on_screen(y) => row_text(screen, y as u16, from, to),
                None => slice_columns(&offscreen(y), from, to),
            };
            lines.push(line.trim_end().to_string());
        }
        lines.join("\n")
    }
}

/// Text of screen row `y` between two columns, inclusive. A wide character
/// counts once, at its first cell.
pub fn row_text(screen: &Buffer, y: u16, from: u16, to: u16) -> String {
    let area = screen.area;
    let mut out = String::new();
    let mut skip = 0usize;
    for x in 0..area.width {
        // A row the screen no longer has, after it shrank, has no text.
        let Some(cell) = screen.cell((area.x + x, area.y.saturating_add(y))) else { break };
        let symbol = cell.symbol();
        if skip > 0 {
            skip -= 1;
            continue;
        }
        skip = symbol.width().saturating_sub(1);
        if x >= from && x <= to {
            out.push_str(if symbol.is_empty() { " " } else { symbol });
        }
    }
    out
}

/// The part of `text` that covers display columns `from..=to`.
fn slice_columns(text: &str, from: u16, to: u16) -> String {
    let mut out = String::new();
    let mut column = 0usize;
    for c in text.chars() {
        let w = unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
        if column >= from as usize && column <= to as usize {
            out.push(c);
        }
        column += w;
    }
    out
}

/// Each character of `text` with the display column it starts at, in lower
/// case unless `exact`.
fn folded(text: &str, exact: bool) -> Vec<(char, u16)> {
    let mut out = Vec::new();
    let mut column = 0u16;
    for c in text.chars() {
        if exact {
            out.push((c, column));
        } else {
            out.extend(c.to_lowercase().map(|lower| (lower, column)));
        }
        column += unicode_width::UnicodeWidthChar::width(c).unwrap_or(0) as u16;
    }
    out
}

/// Finds `needle` in rows `0..total`, starting after the cell `from` as
/// `(row, column)` and going around once. Returns the row and display column
/// of the match. Like Vim's smartcase, case counts only when the needle has
/// an uppercase letter. `row(y)` gives the text of a row.
pub fn search(
    mut row: impl FnMut(i64) -> String,
    total: i64,
    from: (i64, u16),
    needle: &str,
    forward: bool,
) -> Option<(i64, u16)> {
    let exact = needle.chars().any(char::is_uppercase);
    let needle: Vec<char> = folded(needle, exact).into_iter().map(|(c, _)| c).collect();
    if needle.is_empty() || total <= 0 {
        return None;
    }
    let (start, column) = (from.0.clamp(0, total - 1), from.1);
    for step in 0..=total {
        let y = (if forward { start + step } else { start - step }).rem_euclid(total);
        let cells = folded(&row(y), exact);
        let hit = |i: &usize| cells[*i..].iter().map(|(c, _)| c).take(needle.len()).eq(needle.iter());
        let mut columns: Vec<u16> = (0..cells.len()).filter(hit).map(|i| cells[i].1).collect();
        if !forward {
            columns.reverse();
        }
        // The row of the cursor counts twice: its rest first, and what is before the cursor last.
        let ahead = |c: &u16| if forward { *c > column } else { *c < column };
        let found = match step {
            0 => columns.into_iter().find(ahead),
            last if last == total => columns.into_iter().find(|c| !ahead(c)),
            _ => columns.first().copied(),
        };
        if let Some(column) = found {
            return Some((y, column));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_goes_around_and_reads_case_like_vim() {
        let rows = ["foo Bar foo", "", "\u{4e2d} bar", "FOO"];
        let find = |from, needle, forward| search(|y| rows[y as usize].to_string(), 4, from, needle, forward);
        assert_eq!(find((0, 0), "foo", true), Some((0, 8)));
        assert_eq!(find((0, 8), "foo", true), Some((3, 0)));
        assert_eq!(find((3, 0), "foo", true), Some((0, 0)));
        assert_eq!(find((0, 0), "foo", false), Some((3, 0)));
        assert_eq!(find((0, 9), "foo", false), Some((0, 8)));
        // A wide character takes two columns.
        assert_eq!(find((0, 5), "bar", true), Some((2, 3)));
        assert_eq!(find((0, 5), "Bar", true), Some((0, 4)));
        assert_eq!(find((0, 0), "FOO", true), Some((3, 0)));
        assert_eq!(find((0, 0), "nothing", true), None);
        // The only match is under the cursor: it is found again.
        assert_eq!(find((3, 0), "FOO", true), Some((3, 0)));
    }

    fn screen() -> Buffer {
        Buffer::with_lines([
            "let x = foo(bar);   ",
            "  second line       ",
            "                    ",
            "status: ok          ",
        ])
    }

    const PANE: Rect = Rect { x: 0, y: 0, width: 20, height: 3 };

    fn moved(start: (u16, u16), motions: &[Motion]) -> (u16, u16) {
        let mut v = Visual::new(start);
        for m in motions {
            assert_eq!(v.apply(*m, &screen(), PANE, PANE), None, "{m:?}");
        }
        v.cursor
    }

    #[test]
    fn word_motions_stop_at_words_and_punctuation() {
        use Motion::*;
        assert_eq!(moved((0, 0), &[WordForward]), (4, 0));
        assert_eq!(moved((0, 0), &[WordForward, WordForward, WordForward]), (8, 0));
        assert_eq!(moved((8, 0), &[WordForward]), (11, 0));
        assert_eq!(moved((16, 0), &[WordForward]), (2, 1));
        assert_eq!(moved((0, 0), &[WordEnd]), (2, 0));
        assert_eq!(moved((2, 0), &[WordEnd]), (4, 0));
        assert_eq!(moved((2, 1), &[WordBack]), (15, 0));
        assert_eq!(moved((10, 0), &[WordBack]), (8, 0));
        assert_eq!(moved((0, 0), &[WordBack]), (0, 0));
    }

    #[test]
    fn line_motions_find_the_text() {
        use Motion::*;
        assert_eq!(moved((5, 1), &[LineEnd]), (12, 1));
        assert_eq!(moved((5, 1), &[FirstNonBlank]), (2, 1));
        assert_eq!(moved((5, 1), &[LineStart]), (0, 1));
        assert_eq!(moved((5, 2), &[LineEnd]), (0, 2));
        assert_eq!(moved((19, 1), &[Right]), (19, 1));
        assert_eq!(moved((0, 1), &[Left]), (0, 1));
    }

    #[test]
    fn leaving_the_pane_edge_asks_for_a_scroll() {
        let mut v = Visual::new((0, 0));
        assert_eq!(v.apply(Motion::Up, &screen(), PANE, PANE), Some(Scroll::By(-1)));
        v.cursor = (0, 2);
        assert_eq!(v.apply(Motion::Down, &screen(), PANE, PANE), Some(Scroll::By(1)));
        // Outside the pane the cursor just moves: the status line is selectable too.
        v.cursor = (0, 3);
        assert_eq!(v.apply(Motion::Up, &screen(), Rect::default(), Rect::default()), None);
        assert_eq!(v.cursor, (0, 2));
        assert_eq!(v.apply(Motion::HalfPageUp, &screen(), PANE, PANE), Some(Scroll::By(-1)));
        assert_eq!(v.apply(Motion::Top, &screen(), PANE, PANE), Some(Scroll::Top));
        assert_eq!(v.cursor, (0, 0));
    }

    #[test]
    fn a_selection_yanks_what_is_between_its_ends() {
        let mut v = Visual::new((8, 0));
        v.toggle_selection(false, PANE);
        v.cursor = (7, 1);
        assert_eq!(v.text(&screen(), PANE, |_| unreachable!()), "foo(bar);\n  second");
        // The same text with the ends swapped.
        v.swap_ends();
        assert_eq!(v.cursor, (8, 0));
        assert_eq!(v.text(&screen(), PANE, |_| unreachable!()), "foo(bar);\n  second");
        v.toggle_selection(true, PANE);
        assert_eq!(v.text(&screen(), PANE, |_| unreachable!()), "let x = foo(bar);\n  second line");
        v.toggle_selection(true, PANE);
        assert_eq!(v.anchor, None);
        assert_eq!(v.text(&screen(), PANE, |_| unreachable!()), "let x = foo(bar);");
    }

    #[test]
    fn a_selection_stays_inside_the_pane_it_started_in() {
        // Two panes side by side, with a divider column between them.
        let screen = Buffer::with_lines(["left one |right one ", "left two |right two "]);
        let right = Rect::new(10, 0, 10, 2);
        let mut v = Visual::new((16, 0));
        v.toggle_selection(false, right);
        assert_eq!(v.apply(Motion::Down, &screen, right, right), None);
        v.cursor = (14, 1);
        assert_eq!(v.text(&screen, right, |_| unreachable!()), "one\nright");
        // The cursor cannot leave the pane while the selection lasts.
        for _ in 0..9 {
            v.apply(Motion::Left, &screen, right, right);
        }
        assert_eq!(v.cursor, (10, 1));
        assert_eq!(v.drawn_columns(0), Some((16, 19)));
        assert_eq!(v.drawn_columns(1), Some((10, 10)));
        // Line and word motions stay in the pane under the cursor, selection or not.
        let mut v = Visual::new((14, 1));
        v.apply(Motion::LineStart, &screen, right, right);
        assert_eq!(v.cursor, (10, 1));
        v.apply(Motion::WordBack, &screen, right, right);
        assert_eq!(v.cursor, (16, 0));
        v.apply(Motion::LineEnd, &screen, right, right);
        assert_eq!(v.cursor, (18, 0));
        // Without a selection, a yank takes the row of the region under the cursor.
        let v = Visual::new((2, 1));
        assert_eq!(v.text(&screen, Rect::new(0, 0, 9, 2), |_| unreachable!()), "left two");
    }

    #[test]
    fn a_selection_keeps_rows_that_scrolled_away() {
        let mut v = Visual::new((4, 0));
        v.toggle_selection(false, PANE);
        // The pane scrolled up two rows: the start is now above the screen.
        v.scrolled(2);
        v.scrolled(-4);
        assert_eq!(v.anchor, Some((4, -2)));
        v.cursor = (2, 0);
        let text = v.text(&screen(), PANE, |y| format!("row {y} \u{4e2d}\u{6587} end"));
        assert_eq!(text, "-2 \u{4e2d}\u{6587} end\nrow -1 \u{4e2d}\u{6587} end\nlet");
        assert_eq!(v.selected_columns(-2), Some((4, 19)));
        assert_eq!(v.selected_columns(0), Some((0, 2)));
        assert_eq!(v.selected_columns(1), None);
        assert_eq!(v.drawn_columns(0), Some((0, 2)));
    }

    #[test]
    fn a_selection_follows_a_program_that_scrolls_itself() {
        // A pane of five rows beside a sidebar. The program keeps its input box on the last row.
        let pane = Rect::new(2, 0, 8, 5);
        let frame = |rows: [&str; 5]| Buffer::with_lines(rows.map(|row| format!("| {row:<8}")));
        let before = frame(["three", "four", "five", "six", "> input"]);
        let mut v = Visual::new((5, 3));
        v.toggle_selection(false, pane);
        v.cursor = (2, 0);
        // Asked to scroll up: the content moves two rows down, and "five" and "six" leave the screen.
        v.expect_scroll(&before, 1);
        assert!(v.follow.as_ref().unwrap().waiting);
        // A frame that only redraws changes nothing.
        v.followed(&before);
        assert_eq!(v.anchor, Some((5, 3)));
        let after = frame(["one", "two", "three", "four", "> input"]);
        v.followed(&after);
        assert_eq!(v.anchor, Some((5, 5)));
        assert!(!v.follow.as_ref().unwrap().waiting);
        // The yank has the rows that left, and not the input box over them.
        assert_eq!(v.text(&after, pane, |_| unreachable!()), "one\ntwo\nthree\nfour\nfive\nsix");
        assert_eq!((v.drawn_columns(3), v.drawn_columns(4)), (Some((2, 9)), None));
        // Once more, and one row back down.
        v.expect_scroll(&after, 1);
        let top = frame(["zero", "one", "two", "three", "> input"]);
        v.followed(&top);
        assert_eq!(v.text(&top, pane, |_| unreachable!()), "zero\none\ntwo\nthree\nfour\nfive\nsix");
        v.cursor = (4, 1);
        v.expect_scroll(&top, -1);
        v.followed(&after);
        assert_eq!(v.anchor, Some((5, 5)));
        assert_eq!(v.text(&after, pane, |_| unreachable!()), "o\nthree\nfour\nfive\nsix");
        // Dropping the selection forgets the rows.
        v.toggle_selection(false, pane);
        assert_eq!(v.follow, None);
    }

    #[test]
    fn a_shift_needs_rows_that_agree() {
        let rows = |text: &str| text.split(' ').map(String::from).collect::<Vec<_>>();
        assert_eq!(shift(&rows("c d e f box"), &rows("a b c d box"), 1), Some((2, (0, 3))));
        assert_eq!(shift(&rows("a b c d box"), &rows("c d e f box"), -1), Some((-2, (0, 3))));
        // The other way nothing agrees, and neither does a new picture.
        assert_eq!(shift(&rows("c d e f box"), &rows("a b c d box"), -1), None);
        assert_eq!(shift(&rows("a b c d e f g h"), &rows("s t u v w x y z"), 1), None);
        // One row in common in a tall pane is not enough.
        assert_eq!(shift(&rows("a b c d e f g h"), &rows("t u v w x y z a"), 1), None);
    }

    #[test]
    fn wide_characters_are_yanked_once() {
        let screen = Buffer::with_lines(["a\u{4e2d}b   "]);
        let mut v = Visual::new((0, 0));
        v.toggle_selection(false, screen.area);
        v.cursor = (3, 0);
        assert_eq!(v.text(&screen, screen.area, |_| unreachable!()), "a\u{4e2d}b");
    }
}
