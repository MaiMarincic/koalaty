//! Safe wrapper over the libghostty-vt calls koalaty needs: a terminal that
//! parses program output, a render snapshot to read cells from, and the key
//! encoder. FFI signatures follow vendor/ghostty/include/ghostty/vt/*.h.
//! The terminal half is adapted from herdr-core's ghostty-vt crate (Apache-2.0).

use std::ffi::c_void;
use std::ptr;

mod ffi {
    use std::ffi::c_void;

    pub type Handle = *mut c_void;

    pub const SUCCESS: i32 = 0;

    pub const OPT_USERDATA: i32 = 0;
    pub const OPT_CLIPBOARD_WRITE: i32 = 26;
    pub const OPT_SCROLLBACK_MAX_BYTES: i32 = 27;
    pub const OPT_MODE_DEFAULT: i32 = 33;
    pub const DATA_SCROLLBAR: i32 = 9;
    pub const DATA_MODE: i32 = 37;

    pub const SCROLL_BOTTOM: i32 = 1;
    pub const SCROLL_DELTA: i32 = 2;
    pub const SCROLL_ROW: i32 = 3;

    pub const RENDER_DATA_ROW_ITERATOR: i32 = 4;
    pub const RENDER_DATA_CURSOR: i32 = 18;
    pub const ROW_DATA_CELLS: i32 = 3;
    pub const CELLS_DATA_RAW: i32 = 1;
    pub const CELLS_DATA_STYLE: i32 = 2;
    pub const CELLS_DATA_HAS_STYLING: i32 = 8;
    pub const CELLS_DATA_GRAPHEMES_UTF8: i32 = 9;
    pub const CELL_DATA_WIDE: i32 = 3;

    pub const STYLE_COLOR_PALETTE: i32 = 1;
    pub const STYLE_COLOR_RGB: i32 = 2;

    #[repr(C)]
    pub struct Buffer {
        pub ptr: *mut u8,
        pub cap: usize,
        pub len: usize,
    }

    #[repr(C)]
    pub struct Str {
        pub ptr: *const u8,
        pub len: usize,
    }

    #[repr(C)]
    pub struct ClipboardContent {
        pub mime: Str,
        pub data: Str,
    }

    #[repr(C)]
    pub struct ClipboardWriteReply {
        pub size: usize,
        pub result: i32,
        pub remember: bool,
    }

    #[repr(C)]
    pub struct ClipboardWrite {
        pub size: usize,
        pub location: i32,
        pub contents: *const ClipboardContent,
        pub contents_len: usize,
        pub name: Str,
        pub granted: bool,
        pub can_remember: bool,
        pub ctx: *const c_void,
        pub reply: Option<unsafe extern "C" fn(*const ClipboardWrite, *const ClipboardWriteReply)>,
    }

    pub type ClipboardWriteFn = unsafe extern "C" fn(Handle, *mut c_void, *const ClipboardWrite);

    #[repr(C)]
    #[derive(Default)]
    pub struct Scrollbar {
        pub total: u64,
        pub offset: u64,
        pub len: u64,
    }

    #[repr(C)]
    pub struct ModeConfig {
        pub mode: u16,
        pub value: bool,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub union ScrollValue {
        pub delta: isize,
        pub row: usize,
        pub _pad: [u64; 2],
    }

    #[repr(C)]
    pub struct ScrollViewport {
        pub tag: i32,
        pub value: ScrollValue,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub union StyleColorValue {
        pub palette: u8,
        pub rgb: [u8; 3],
        pub _pad: u64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct StyleColor {
        pub tag: i32,
        pub value: StyleColorValue,
    }

    #[repr(C)]
    pub struct Style {
        pub size: usize,
        pub fg: StyleColor,
        pub bg: StyleColor,
        pub underline_color: StyleColor,
        pub bold: bool,
        pub italic: bool,
        pub faint: bool,
        pub blink: bool,
        pub inverse: bool,
        pub invisible: bool,
        pub strikethrough: bool,
        pub overline: bool,
        pub underline: i32,
    }

    #[repr(C)]
    pub struct RenderCursor {
        pub size: usize,
        pub viewport_has_value: bool,
        pub viewport_x: u16,
        pub viewport_y: u16,
        pub wide_tail: bool,
        pub visible: bool,
        pub blinking: bool,
        pub password_input: bool,
        pub visual_style: i32,
    }

    unsafe extern "C" {
        pub fn ghostty_terminal_new(alloc: *const c_void, out: *mut Handle, cols: u16, rows: u16) -> i32;
        pub fn ghostty_terminal_free(t: Handle);
        pub fn ghostty_terminal_set(t: Handle, opt: i32, value: *const c_void) -> i32;
        pub fn ghostty_terminal_get(t: Handle, data: i32, out: *mut c_void) -> i32;
        pub fn ghostty_terminal_vt_write(t: Handle, data: *const u8, len: usize);
        pub fn ghostty_terminal_resize(t: Handle, cols: u16, rows: u16, cw: u32, ch: u32) -> i32;
        pub fn ghostty_terminal_scroll_viewport(t: Handle, behavior: ScrollViewport);

        pub fn ghostty_render_state_new(alloc: *const c_void, out: *mut Handle) -> i32;
        pub fn ghostty_render_state_free(s: Handle);
        pub fn ghostty_render_state_update(s: Handle, t: Handle) -> i32;
        pub fn ghostty_render_state_get(s: Handle, data: i32, out: *mut c_void) -> i32;
        pub fn ghostty_render_state_row_iterator_new(alloc: *const c_void, out: *mut Handle) -> i32;
        pub fn ghostty_render_state_row_iterator_free(i: Handle);
        pub fn ghostty_render_state_row_iterator_next(i: Handle) -> bool;
        pub fn ghostty_render_state_row_get(i: Handle, data: i32, out: *mut c_void) -> i32;
        pub fn ghostty_render_state_row_cells_new(alloc: *const c_void, out: *mut Handle) -> i32;
        pub fn ghostty_render_state_row_cells_free(c: Handle);
        pub fn ghostty_render_state_row_cells_next(c: Handle) -> bool;
        pub fn ghostty_render_state_row_cells_get(c: Handle, data: i32, out: *mut c_void) -> i32;
        pub fn ghostty_cell_get(cell: u64, data: i32, out: *mut c_void) -> i32;

        pub fn ghostty_key_encoder_new(alloc: *const c_void, out: *mut Handle) -> i32;
        pub fn ghostty_key_encoder_free(e: Handle);
        pub fn ghostty_key_encoder_setopt_from_terminal(e: Handle, t: Handle);
        pub fn ghostty_key_encoder_setopt(e: Handle, opt: i32, value: *const c_void);
        pub fn ghostty_key_encoder_encode(e: Handle, ev: Handle, out: *mut u8, cap: usize, len: *mut usize) -> i32;
        pub fn ghostty_key_event_new(alloc: *const c_void, out: *mut Handle) -> i32;
        pub fn ghostty_key_event_free(ev: Handle);
        pub fn ghostty_key_event_set_action(ev: Handle, action: i32);
        pub fn ghostty_key_event_set_key(ev: Handle, key: i32);
        pub fn ghostty_key_event_set_mods(ev: Handle, mods: u16);
        pub fn ghostty_key_event_set_utf8(ev: Handle, utf8: *const u8, len: usize);
        pub fn ghostty_key_event_set_unshifted_codepoint(ev: Handle, cp: u32);
    }
}

/// Cell size in pixels reported on resize. Koalaty draws no pixels, so any sane value works.
const CELL_PX: (u32, u32) = (10, 20);

/// A color as the program set it. Palette indices stay indices so the outer
/// terminal's theme paints them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    Default,
    Palette(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellStyle {
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
    pub italic: bool,
    pub faint: bool,
    pub inverse: bool,
    pub invisible: bool,
    pub strikethrough: bool,
    pub underline: bool,
}

impl Default for CellStyle {
    fn default() -> Self {
        CellStyle {
            fg: Color::Default,
            bg: Color::Default,
            bold: false,
            italic: false,
            faint: false,
            inverse: false,
            invisible: false,
            strikethrough: false,
            underline: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    Narrow,
    Wide,
    /// The second half of a wide character, or padding before one at a row end.
    Spacer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorShape {
    Bar,
    Block,
    Underline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub x: u16,
    pub y: u16,
    pub shape: CursorShape,
    pub blinking: bool,
}

/// One parsed terminal. Owns its libghostty handle.
pub struct Terminal {
    raw: ffi::Handle,
    /// Text the program last put on the clipboard (OSC 52), until it is taken. Boxed: libghostty holds its address.
    copied: Box<Option<String>>,
}

/// Keeps the text of a clipboard write for `Terminal::take_copied`.
unsafe extern "C" fn on_clipboard_write(_: ffi::Handle, userdata: *mut c_void, write: *const ffi::ClipboardWrite) {
    let (Some(copied), Some(write)) =
        (unsafe { userdata.cast::<Option<String>>().as_mut() }, unsafe { write.as_ref() })
    else {
        return;
    };
    if write.contents.is_null() || write.contents_len == 0 {
        return;
    }
    let bytes =
        |s: &ffi::Str| if s.ptr.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(s.ptr, s.len) } };
    let contents = unsafe { std::slice::from_raw_parts(write.contents, write.contents_len) };
    let Some(text) = contents.iter().find(|c| bytes(&c.mime).starts_with(b"text/plain")) else { return };
    *copied = Some(String::from_utf8_lossy(bytes(&text.data)).into_owned());
    if let Some(reply) = write.reply {
        let answer =
            ffi::ClipboardWriteReply { size: size_of::<ffi::ClipboardWriteReply>(), result: 0, remember: false };
        unsafe { reply(write, &raw const answer) };
    }
}

// The handle is only touched through `&mut self` / `&self`; libghostty keeps no thread state.
unsafe impl Send for Terminal {}

impl Terminal {
    pub fn new(cols: u16, rows: u16, scrollback_bytes: usize) -> Terminal {
        let mut raw = ptr::null_mut();
        let rc = unsafe { ffi::ghostty_terminal_new(ptr::null(), &mut raw, cols.max(1), rows.max(1)) };
        assert_eq!(rc, ffi::SUCCESS, "ghostty_terminal_new failed");
        unsafe {
            ffi::ghostty_terminal_set(raw, ffi::OPT_SCROLLBACK_MAX_BYTES, (&raw const scrollback_bytes).cast());
            // On from the start, as in Ghostty and core: grapheme clusters decide width.
            let cluster = ffi::ModeConfig { mode: 2027, value: true };
            ffi::ghostty_terminal_set(raw, ffi::OPT_MODE_DEFAULT, (&raw const cluster).cast());
        }
        let mut copied = Box::new(None);
        unsafe {
            ffi::ghostty_terminal_set(raw, ffi::OPT_USERDATA, (&raw mut *copied).cast::<c_void>());
            ffi::ghostty_terminal_set(
                raw,
                ffi::OPT_CLIPBOARD_WRITE,
                on_clipboard_write as ffi::ClipboardWriteFn as *const c_void,
            );
        }
        Terminal { raw, copied }
    }

    /// Text the program put on the clipboard since the last call.
    pub fn take_copied(&mut self) -> Option<String> {
        self.copied.take()
    }

    pub fn write(&mut self, bytes: &[u8]) {
        unsafe { ffi::ghostty_terminal_vt_write(self.raw, bytes.as_ptr(), bytes.len()) }
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        unsafe { ffi::ghostty_terminal_resize(self.raw, cols.max(1), rows.max(1), CELL_PX.0, CELL_PX.1) };
    }

    /// A DEC private mode, such as 2004 (bracketed paste) or 2026 (synchronized output).
    pub fn dec_mode(&self, mode: u16) -> bool {
        let mut cfg = ffi::ModeConfig { mode: mode & 0x7FFF, value: false };
        unsafe { ffi::ghostty_terminal_get(self.raw, ffi::DATA_MODE, (&raw mut cfg).cast()) };
        cfg.value
    }

    /// `(total rows, first visible row)`. Rows count from the top of the scrollback.
    pub fn scroll_position(&self) -> (u64, u64) {
        let mut bar = ffi::Scrollbar::default();
        unsafe { ffi::ghostty_terminal_get(self.raw, ffi::DATA_SCROLLBAR, (&raw mut bar).cast()) };
        (bar.total, bar.offset)
    }

    /// Moves the viewport by `delta` rows. Up is negative.
    pub fn scroll_by(&mut self, delta: isize) {
        self.scroll(ffi::SCROLL_DELTA, ffi::ScrollValue { delta });
    }

    /// Makes `row` the first visible row, clamped to the scrollback.
    pub fn scroll_to_row(&mut self, row: u64) {
        self.scroll(ffi::SCROLL_ROW, ffi::ScrollValue { row: row as usize });
    }

    pub fn scroll_to_bottom(&mut self) {
        self.scroll(ffi::SCROLL_BOTTOM, ffi::ScrollValue { _pad: [0; 2] });
    }

    fn scroll(&mut self, tag: i32, value: ffi::ScrollValue) {
        unsafe { ffi::ghostty_terminal_scroll_viewport(self.raw, ffi::ScrollViewport { tag, value }) };
    }

    /// The bytes a key press sends, given the modes the program set (cursor
    /// keys, kitty keyboard, modifyOtherKeys). `key` is a `GhosttyKey` value;
    /// `mods` uses GHOSTTY_MODS bits (shift 1, ctrl 2, alt 4, super 8).
    pub fn encode_key(&self, key: i32, mods: u16, text: &str, unshifted: u32) -> Vec<u8> {
        let (mut enc, mut ev) = (ptr::null_mut(), ptr::null_mut());
        unsafe {
            if ffi::ghostty_key_encoder_new(ptr::null(), &mut enc) != ffi::SUCCESS {
                return Vec::new();
            }
            if ffi::ghostty_key_event_new(ptr::null(), &mut ev) != ffi::SUCCESS {
                ffi::ghostty_key_encoder_free(enc);
                return Vec::new();
            }
            ffi::ghostty_key_encoder_setopt_from_terminal(enc, self.raw);
            // The outer terminal already decided what option means: alt here is alt.
            let option_as_alt: i32 = 1;
            ffi::ghostty_key_encoder_setopt(enc, 6, (&raw const option_as_alt).cast());
            ffi::ghostty_key_event_set_action(ev, 1);
            ffi::ghostty_key_event_set_key(ev, key);
            ffi::ghostty_key_event_set_mods(ev, mods);
            ffi::ghostty_key_event_set_utf8(ev, text.as_ptr(), text.len());
            ffi::ghostty_key_event_set_unshifted_codepoint(ev, unshifted);
            let mut buf = [0u8; 128];
            let mut len = 0usize;
            let rc = ffi::ghostty_key_encoder_encode(enc, ev, buf.as_mut_ptr(), buf.len(), &mut len);
            ffi::ghostty_key_event_free(ev);
            ffi::ghostty_key_encoder_free(enc);
            if rc == ffi::SUCCESS { buf.get(..len).map(<[u8]>::to_vec).unwrap_or_default() } else { Vec::new() }
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        unsafe { ffi::ghostty_terminal_free(self.raw) }
    }
}

/// A snapshot of a terminal's viewport. `update` copies the current screen;
/// reads after that see the copy, so a frozen view costs nothing.
pub struct RenderState {
    raw: ffi::Handle,
    rows: ffi::Handle,
    cells: ffi::Handle,
}

unsafe impl Send for RenderState {}

impl RenderState {
    pub fn new() -> RenderState {
        let (mut raw, mut rows, mut cells) = (ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
        unsafe {
            assert_eq!(ffi::ghostty_render_state_new(ptr::null(), &mut raw), ffi::SUCCESS);
            assert_eq!(ffi::ghostty_render_state_row_iterator_new(ptr::null(), &mut rows), ffi::SUCCESS);
            assert_eq!(ffi::ghostty_render_state_row_cells_new(ptr::null(), &mut cells), ffi::SUCCESS);
        }
        RenderState { raw, rows, cells }
    }

    pub fn update(&mut self, terminal: &Terminal) {
        unsafe { ffi::ghostty_render_state_update(self.raw, terminal.raw) };
    }

    /// The cursor, when it is visible inside the viewport.
    pub fn cursor(&self) -> Option<Cursor> {
        let mut c = ffi::RenderCursor {
            size: size_of::<ffi::RenderCursor>(),
            viewport_has_value: false,
            viewport_x: 0,
            viewport_y: 0,
            wide_tail: false,
            visible: false,
            blinking: false,
            password_input: false,
            visual_style: 1,
        };
        let rc = unsafe { ffi::ghostty_render_state_get(self.raw, ffi::RENDER_DATA_CURSOR, (&raw mut c).cast()) };
        (rc == ffi::SUCCESS && c.visible && c.viewport_has_value).then_some(Cursor {
            x: c.viewport_x,
            y: c.viewport_y,
            shape: match c.visual_style {
                0 => CursorShape::Bar,
                2 => CursorShape::Underline,
                _ => CursorShape::Block,
            },
            blinking: c.blinking,
        })
    }

    /// Calls `f(x, y, text, style, wide)` for every cell of the snapshot, top
    /// to bottom and left to right. `text` is empty for a blank cell.
    pub fn for_each_cell(&mut self, mut f: impl FnMut(u16, u16, &str, CellStyle, Width)) {
        let rc = unsafe {
            ffi::ghostty_render_state_get(self.raw, ffi::RENDER_DATA_ROW_ITERATOR, (&raw mut self.rows).cast())
        };
        if rc != ffi::SUCCESS {
            return;
        }
        let mut text = [0u8; 256];
        let mut y = 0u16;
        while unsafe { ffi::ghostty_render_state_row_iterator_next(self.rows) } {
            let rc = unsafe {
                ffi::ghostty_render_state_row_get(self.rows, ffi::ROW_DATA_CELLS, (&raw mut self.cells).cast())
            };
            if rc != ffi::SUCCESS {
                y += 1;
                continue;
            }
            let mut x = 0u16;
            while unsafe { ffi::ghostty_render_state_row_cells_next(self.cells) } {
                let get = |data: i32, out: *mut c_void| unsafe {
                    ffi::ghostty_render_state_row_cells_get(self.cells, data, out)
                };
                let mut buf = ffi::Buffer { ptr: text.as_mut_ptr(), cap: text.len(), len: 0 };
                let len = if get(ffi::CELLS_DATA_GRAPHEMES_UTF8, (&raw mut buf).cast()) == ffi::SUCCESS {
                    buf.len.min(text.len())
                } else {
                    0
                };
                let mut styled = false;
                get(ffi::CELLS_DATA_HAS_STYLING, (&raw mut styled).cast());
                let style = if styled { read_style(&get) } else { CellStyle::default() };
                let mut cell = 0u64;
                let mut wide: i32 = 0;
                if get(ffi::CELLS_DATA_RAW, (&raw mut cell).cast()) == ffi::SUCCESS {
                    unsafe { ffi::ghostty_cell_get(cell, ffi::CELL_DATA_WIDE, (&raw mut wide).cast()) };
                }
                let wide = match wide {
                    1 => Width::Wide,
                    2 | 3 => Width::Spacer,
                    _ => Width::Narrow,
                };
                f(x, y, std::str::from_utf8(&text[..len]).unwrap_or(""), style, wide);
                x += 1;
            }
            y += 1;
        }
    }

    /// The snapshot as plain text rows, trailing spaces trimmed.
    pub fn text_rows(&mut self) -> Vec<String> {
        let mut rows: Vec<String> = Vec::new();
        self.for_each_cell(|_, y, text, _, wide| {
            if rows.len() <= y as usize {
                rows.resize(y as usize + 1, String::new());
            }
            match wide {
                Width::Spacer => {}
                _ if text.is_empty() => rows[y as usize].push(' '),
                _ => rows[y as usize].push_str(text),
            }
        });
        rows.iter().map(|r| r.trim_end().to_string()).collect()
    }
}

fn read_style(get: &impl Fn(i32, *mut c_void) -> i32) -> CellStyle {
    let none = ffi::StyleColor { tag: 0, value: ffi::StyleColorValue { _pad: 0 } };
    let mut s = ffi::Style {
        size: size_of::<ffi::Style>(),
        fg: none,
        bg: none,
        underline_color: none,
        bold: false,
        italic: false,
        faint: false,
        blink: false,
        inverse: false,
        invisible: false,
        strikethrough: false,
        overline: false,
        underline: 0,
    };
    if get(ffi::CELLS_DATA_STYLE, (&raw mut s).cast()) != ffi::SUCCESS {
        return CellStyle::default();
    }
    let color = |c: ffi::StyleColor| match c.tag {
        ffi::STYLE_COLOR_PALETTE => Color::Palette(unsafe { c.value.palette }),
        ffi::STYLE_COLOR_RGB => {
            let [r, g, b] = unsafe { c.value.rgb };
            Color::Rgb(r, g, b)
        }
        _ => Color::Default,
    };
    CellStyle {
        fg: color(s.fg),
        bg: color(s.bg),
        bold: s.bold,
        italic: s.italic,
        faint: s.faint,
        inverse: s.inverse,
        invisible: s.invisible,
        strikethrough: s.strikethrough,
        underline: s.underline != 0,
    }
}

impl Drop for RenderState {
    fn drop(&mut self) {
        unsafe {
            ffi::ghostty_render_state_row_cells_free(self.cells);
            ffi::ghostty_render_state_row_iterator_free(self.rows);
            ffi::ghostty_render_state_free(self.raw);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(bytes: &[u8]) -> (Terminal, RenderState) {
        let mut t = Terminal::new(20, 4, 1 << 20);
        t.write(bytes);
        let mut r = RenderState::new();
        r.update(&t);
        (t, r)
    }

    #[test]
    fn a_program_s_clipboard_write_is_kept_until_taken() {
        let (mut t, _) = screen(b"\x1b]52;c;aGVsbG8gxI0=\x07");
        assert_eq!(t.take_copied().as_deref(), Some("hello \u{10d}"));
        assert_eq!(t.take_copied(), None);
        // A read of the clipboard is not answered and copies nothing.
        t.write(b"\x1b]52;c;?\x1b\\");
        assert_eq!(t.take_copied(), None);
    }

    #[test]
    fn cells_carry_text_style_and_width() {
        let (_t, mut r) = screen("a\x1b[1;31mb\x1b[0m\x1b[48;2;1;2;3m\u{4e2d}".as_bytes());
        let mut seen = Vec::new();
        r.for_each_cell(|x, y, text, style, wide| {
            if y == 0 && x < 4 {
                seen.push((text.to_string(), style, wide));
            }
        });
        assert_eq!(seen[0], ("a".into(), CellStyle::default(), Width::Narrow));
        assert_eq!(seen[1].0, "b");
        assert!(seen[1].1.bold);
        assert_eq!(seen[1].1.fg, Color::Palette(1));
        assert_eq!((seen[2].0.as_str(), seen[2].2), ("\u{4e2d}", Width::Wide));
        assert_eq!(seen[2].1.bg, Color::Rgb(1, 2, 3));
        assert_eq!(seen[3].2, Width::Spacer);
    }

    #[test]
    fn text_rows_trim_and_keep_wide_characters_once() {
        let (_t, mut r) = screen("one  \r\n\u{4e2d}x".as_bytes());
        assert_eq!(r.text_rows()[..2], ["one".to_string(), "\u{4e2d}x".to_string()]);
    }

    #[test]
    fn the_cursor_follows_the_program() {
        let (_t, r) = screen(b"ab\r\ncd\x1b[5 q");
        let c = r.cursor().unwrap();
        assert_eq!((c.x, c.y, c.shape), (2, 1, CursorShape::Bar));
        let (_t, r) = screen(b"\x1b[?25l");
        assert_eq!(r.cursor(), None);
    }

    #[test]
    fn scrolling_moves_the_snapshot_through_history() {
        let (mut t, mut r) = screen(b"1\r\n2\r\n3\r\n4\r\n5\r\n6");
        assert_eq!(r.text_rows(), ["3", "4", "5", "6"]);
        assert_eq!(t.scroll_position(), (6, 2));
        t.scroll_by(-2);
        r.update(&t);
        assert_eq!(r.text_rows(), ["1", "2", "3", "4"]);
        t.scroll_to_row(1);
        r.update(&t);
        assert_eq!(r.text_rows()[0], "2");
        t.scroll_to_bottom();
        r.update(&t);
        assert_eq!(r.text_rows()[3], "6");
    }

    #[test]
    fn keys_encode_for_the_programs_modes() {
        let mut t = Terminal::new(20, 4, 0);
        assert_eq!(t.encode_key(78, 0, "", 0), b"\x1b[A");
        assert_eq!(t.encode_key(22, 2, "", 'c' as u32), b"\x03");
        t.write(b"\x1b[?1h");
        assert_eq!(t.encode_key(78, 0, "", 0), b"\x1bOA");
        t.write(b"\x1b[>1u");
        assert_eq!(t.encode_key(120, 0, "", 0), b"\x1b[27u");
        assert!(t.dec_mode(1));
        assert!(!t.dec_mode(2004));
    }
}
