//! The colours koalaty draws itself with: the sidebar, the rows, the
//! frames and the dialogs. What a program in a pane draws keeps that
//! program's colours.
//!
//! Catppuccin Mocha is the default. `[theme]` in the config picks another
//! built-in theme by `name` and changes single colours by key. With no
//! `[theme]` and `NO_COLOR` set, koalaty draws without colours.

use ratatui::style::Color;
use std::sync::RwLock;

const fn rgb(hex: u32) -> Color {
    Color::Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Declares the theme: every colour koalaty uses is a field, a key of `[theme]` and a row of `colors`.
macro_rules! theme {
    ($($(#[$doc:meta])* $field:ident,)*) => {
        #[derive(Clone, Debug, PartialEq)]
        pub struct Theme {
            /// The built-in theme it is, or started from.
            pub name: &'static str,
            $($(#[$doc])* pub $field: Color,)*
        }

        /// The keys of `[theme]` that set one colour each, in the order of the docs.
        pub const KEYS: &[&str] = &[$(stringify!($field),)*];

        impl Theme {
            /// The colour a key of `[theme]` sets.
            fn slot(&mut self, key: &str) -> Option<&mut Color> {
                match key {
                    $(stringify!($field) => Some(&mut self.$field),)*
                    _ => None,
                }
            }

            /// Every colour with its key.
            pub fn colors(&self) -> Vec<(&'static str, Color)> {
                vec![$((stringify!($field), self.$field),)*]
            }

            /// The theme with every colour the same.
            const fn all(name: &'static str, color: Color) -> Theme {
                Theme { name, $($field: color,)* }
            }
        }
    };
}

theme! {
    /// Names, values and most of what is read.
    text,
    /// Text on the highlight of the tab and the space the user is in.
    bright,
    /// Text that matters less: details, labels, what an agent is doing.
    muted,
    /// Text that matters least: hints, counts, idle agents.
    faint,
    /// The focused pane's frame, the dialogs' frames, normal mode, what is selected or matched.
    accent,
    /// Visual mode and the branch in the top row.
    violet,
    /// Done and connected, input mode, lines added.
    green,
    /// Working and connecting, pending keys, the keys in the help.
    yellow,
    /// Blocked and offline, lines deleted, conflicts.
    red,
    /// Machines that are up, commits ahead and behind.
    teal,
    /// The icon of some agents.
    peach,
    /// Text on a mode badge and on the bar on top of the sidebar.
    on_accent,
    /// The count on the bar on top of the sidebar.
    on_accent_muted,
    /// The sidebar.
    sidebar_bg,
    /// The top row, the bottom row and the dialogs.
    bar_bg,
    /// The space and the agent the user is in, in the sidebar. A field of a form.
    panel_bg,
    /// The selected row of a list. The field of a form that is typed in.
    select_bg,
    /// The tab the user is in, in the bottom row.
    here_bg,
    /// The bar on top of the sidebar.
    title_bg,
    /// The frame of a pane that is not focused.
    frame,
    /// The lines after the headings of the sidebar.
    rule,
}

/// Catppuccin Mocha: what koalaty looks like with no config.
pub const MOCHA: Theme = Theme {
    name: "catppuccin-mocha",
    text: rgb(0xcdd6f4),
    bright: rgb(0xcdd6f4),
    muted: rgb(0xa6adc8),
    faint: rgb(0x6c7086),
    accent: rgb(0x89b4fa),
    violet: rgb(0xcba6f7),
    green: rgb(0xa6e3a1),
    yellow: rgb(0xf9e2af),
    red: rgb(0xf38ba8),
    teal: rgb(0x94e2d5),
    peach: rgb(0xfab387),
    on_accent: rgb(0x11111b),
    on_accent_muted: rgb(0x313244),
    sidebar_bg: rgb(0x181825),
    bar_bg: rgb(0x181825),
    panel_bg: rgb(0x313244),
    select_bg: rgb(0x45475a),
    // Blue, mixed halfway into the base.
    here_bg: rgb(0x4e618a),
    title_bg: rgb(0x89b4fa),
    frame: rgb(0x45475a),
    rule: rgb(0x45475a),
};

/// Catppuccin Latte, for a terminal with a light background.
pub const LATTE: Theme = Theme {
    name: "catppuccin-latte",
    text: rgb(0x4c4f69),
    bright: rgb(0x4c4f69),
    muted: rgb(0x6c6f85),
    faint: rgb(0x9ca0b0),
    accent: rgb(0x1e66f5),
    violet: rgb(0x8839ef),
    green: rgb(0x40a02b),
    yellow: rgb(0xdf8e1d),
    red: rgb(0xd20f39),
    teal: rgb(0x179299),
    peach: rgb(0xfe640b),
    on_accent: rgb(0xeff1f5),
    on_accent_muted: rgb(0xccd0da),
    sidebar_bg: rgb(0xe6e9ef),
    bar_bg: rgb(0xe6e9ef),
    panel_bg: rgb(0xccd0da),
    select_bg: rgb(0xbcc0cc),
    // Blue, mixed halfway into the base.
    here_bg: rgb(0x87acf5),
    title_bg: rgb(0x1e66f5),
    frame: rgb(0xbcc0cc),
    rule: rgb(0xbcc0cc),
};

/// The terminal's own 16 colours, so koalaty follows whatever palette the
/// terminal has, light or dark. Backgrounds are the terminal's: what is
/// selected shows by its bar and its weight.
pub const TERMINAL: Theme = Theme {
    name: "terminal",
    text: Color::Reset,
    bright: Color::Reset,
    muted: Color::Reset,
    faint: Color::DarkGray,
    accent: Color::Blue,
    violet: Color::Magenta,
    green: Color::Green,
    yellow: Color::Yellow,
    red: Color::Red,
    teal: Color::Cyan,
    peach: Color::LightRed,
    on_accent: Color::Black,
    on_accent_muted: Color::Black,
    sidebar_bg: Color::Reset,
    bar_bg: Color::Reset,
    panel_bg: Color::Reset,
    select_bg: Color::Reset,
    here_bg: Color::Reset,
    title_bg: Color::Blue,
    frame: Color::DarkGray,
    rule: Color::DarkGray,
};

/// No colours at all: what `NO_COLOR` asks for.
pub const PLAIN: Theme = Theme::all("none", Color::Reset);

/// The themes `name` can pick.
pub const BUILT_IN: [&Theme; 4] = [&MOCHA, &LATTE, &TERMINAL, &PLAIN];

/// The names of the 16 colours of a terminal, as `[theme]` writes them.
const NAMED: [(&str, Color); 16] = [
    ("black", Color::Black),
    ("red", Color::Red),
    ("green", Color::Green),
    ("yellow", Color::Yellow),
    ("blue", Color::Blue),
    ("magenta", Color::Magenta),
    ("cyan", Color::Cyan),
    ("white", Color::Gray),
    ("bright-black", Color::DarkGray),
    ("bright-red", Color::LightRed),
    ("bright-green", Color::LightGreen),
    ("bright-yellow", Color::LightYellow),
    ("bright-blue", Color::LightBlue),
    ("bright-magenta", Color::LightMagenta),
    ("bright-cyan", Color::LightCyan),
    ("bright-white", Color::White),
];

/// A colour as the config writes it: `#rrggbb`, one of the terminal's 16
/// by name (`blue`, `bright-black`), one of its 256 by number, or `default`
/// for the terminal's own text or background colour.
pub fn parse_color(text: &str) -> Option<Color> {
    let text = text.trim().to_ascii_lowercase().replace('_', "-");
    if let Some(hex) = text.strip_prefix('#') {
        let whole = hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit());
        return whole.then(|| u32::from_str_radix(hex, 16).ok()).flatten().map(rgb);
    }
    match text.as_str() {
        "default" | "reset" | "none" => Some(Color::Reset),
        "gray" | "grey" => Some(Color::DarkGray),
        other => NAMED
            .iter()
            .find(|(name, _)| *name == other)
            .map(|(_, color)| *color)
            .or_else(|| other.parse::<u8>().ok().map(Color::Indexed)),
    }
}

/// A colour as `parse_color` reads it.
pub fn color_name(color: Color) -> String {
    match color {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        Color::Indexed(index) => index.to_string(),
        Color::Reset => "default".to_string(),
        other => NAMED.iter().find(|(_, known)| *known == other).map_or("default", |(name, _)| name).to_string(),
    }
}

impl Theme {
    /// The built-in theme called `name`.
    pub fn named(name: &str) -> Option<Theme> {
        let name = name.trim().to_ascii_lowercase().replace('_', "-");
        let found = BUILT_IN.iter().find(|theme| theme.name == name).map(|theme| (*theme).clone());
        // The short names, and `mocha` as most would guess it.
        found.or(match name.as_str() {
            "mocha" | "default" => Some(MOCHA),
            "latte" | "light" => Some(LATTE),
            "ansi" | "16" => Some(TERMINAL),
            "plain" | "no-color" => Some(PLAIN),
            _ => None,
        })
    }

    /// The theme a `[theme]` table gives: the one `name` picks, else the
    /// default, with every colour the table sets. What it could not use is
    /// returned with the reason, by key.
    pub fn from_table(table: &toml::Table) -> (Theme, Vec<(String, String)>) {
        let mut flaws = Vec::new();
        let names = || BUILT_IN.iter().map(|theme| theme.name).collect::<Vec<_>>().join(", ");
        let mut theme = match table.get("name") {
            None => MOCHA,
            Some(toml::Value::String(name)) => Theme::named(name).unwrap_or_else(|| {
                flaws.push(("theme.name".to_string(), format!("no theme {name:?}. There are {}", names())));
                MOCHA
            }),
            Some(_) => {
                flaws.push(("theme.name".to_string(), format!("is not text. There are {}", names())));
                MOCHA
            }
        };
        for (key, value) in table.iter().filter(|(key, _)| *key != "name") {
            let Some(slot) = theme.slot(key) else {
                flaws.push((format!("theme.{key}"), format!("unknown colour. The colours are {}", KEYS.join(", "))));
                continue;
            };
            let color = match value {
                toml::Value::String(text) => parse_color(text),
                toml::Value::Integer(index) => u8::try_from(*index).ok().map(Color::Indexed),
                _ => None,
            };
            match color {
                Some(color) => *slot = color,
                None => {
                    let how = "use \"#rrggbb\", a name such as \"blue\" or \"bright-black\", a number from 0 to 255, or \"default\"";
                    flaws.push((format!("theme.{key}"), format!("{value} is not a colour: {how}")));
                }
            }
        }
        (theme, flaws)
    }

    /// The theme to draw with: the config's when it has a `[theme]`. Without
    /// one, no colours when `NO_COLOR` is set and not empty, else the default.
    /// What a person wrote in their config counts for more than the variable.
    pub fn choose(configured: Option<&Theme>, no_color: bool) -> Theme {
        match (configured, no_color) {
            (Some(theme), _) => theme.clone(),
            (None, true) => PLAIN,
            (None, false) => MOCHA,
        }
    }
}

/// Whether the environment asks for no colours: <https://no-color.org>
pub fn no_color() -> bool {
    std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty())
}

/// The theme koalaty draws with. Tests never set it, so every test draws with the default.
static CURRENT: RwLock<Option<&'static Theme>> = RwLock::new(None);

#[cfg(test)]
thread_local! {
    /// The theme one test draws with, on its own thread.
    static IN_TEST: std::cell::Cell<Option<&'static Theme>> = const { std::cell::Cell::new(None) };
}

/// Draws with `theme` on this thread until it is given None.
#[cfg(test)]
pub fn set_in_test(theme: Option<&'static Theme>) {
    IN_TEST.set(theme);
}

/// The theme to draw with.
pub fn get() -> &'static Theme {
    #[cfg(test)]
    if let Some(theme) = IN_TEST.get() {
        return theme;
    }
    let current = CURRENT.read().map(|current| *current).unwrap_or(None);
    current.unwrap_or(&MOCHA)
}

/// Makes `theme` the one to draw with, at the start and when the config is read again.
pub fn set(theme: Theme) {
    if *get() == theme {
        return;
    }
    // A theme lives as long as koalaty runs: a frame may still hold the last one.
    let kept: &'static Theme = Box::leak(Box::new(theme));
    if let Ok(mut current) = CURRENT.write() {
        *current = Some(kept);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(text: &str) -> toml::Table {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn the_default_is_catppuccin_mocha_as_it_always_was() {
        // The values koalaty drew with before it had themes.
        let was = [
            ("text", 0xcdd6f4),
            ("bright", 0xcdd6f4),
            ("muted", 0xa6adc8),
            ("faint", 0x6c7086),
            ("accent", 0x89b4fa),
            ("violet", 0xcba6f7),
            ("green", 0xa6e3a1),
            ("yellow", 0xf9e2af),
            ("red", 0xf38ba8),
            ("teal", 0x94e2d5),
            ("peach", 0xfab387),
            ("on_accent", 0x11111b),
            ("on_accent_muted", 0x313244),
            ("sidebar_bg", 0x181825),
            ("bar_bg", 0x181825),
            ("panel_bg", 0x313244),
            ("select_bg", 0x45475a),
            ("here_bg", 0x4e618a),
            ("title_bg", 0x89b4fa),
            ("frame", 0x45475a),
            ("rule", 0x45475a),
        ];
        let expected: Vec<(&str, Color)> = was.iter().map(|(key, hex)| (*key, rgb(*hex))).collect();
        assert_eq!(MOCHA.colors(), expected);
        assert_eq!((get(), Theme::from_table(&table("")).0, Theme::choose(None, false)), (&MOCHA, MOCHA, MOCHA));
        assert_eq!(KEYS.len(), expected.len());
    }

    #[test]
    fn colours_are_read_as_the_config_writes_them() {
        assert_eq!(parse_color("#89B4fa"), Some(rgb(0x89b4fa)));
        assert_eq!(
            (parse_color("blue"), parse_color("Bright_Black"), parse_color("grey")),
            (Some(Color::Blue), Some(Color::DarkGray), Some(Color::DarkGray))
        );
        assert_eq!(
            (parse_color("default"), parse_color("208"), parse_color(" 0 ")),
            (Some(Color::Reset), Some(Color::Indexed(208)), Some(Color::Indexed(0)))
        );
        for wrong in ["", "#fff", "#12345g", "256", "-1", "blueish", "#1234567"] {
            assert_eq!(parse_color(wrong), None, "{wrong}");
        }
        // Every colour has a name that reads back as itself.
        for theme in BUILT_IN {
            for (key, color) in theme.colors() {
                assert_eq!(parse_color(&color_name(color)), Some(color), "{} {key}", theme.name);
            }
        }
        assert_eq!(color_name(Color::Indexed(7)), "7");
    }

    #[test]
    fn a_table_picks_a_theme_and_changes_single_colours() {
        let (theme, flaws) = Theme::from_table(&table(
            "name = \"catppuccin-latte\"\naccent = \"#ff0000\"\nfaint = 244\nsidebar_bg = \"default\"",
        ));
        assert!(flaws.is_empty(), "{flaws:?}");
        let expected = Theme { accent: rgb(0xff0000), faint: Color::Indexed(244), sidebar_bg: Color::Reset, ..LATTE };
        assert_eq!(theme, expected);
        assert_eq!(
            (Theme::named("Terminal"), Theme::named("latte"), Theme::named("solarized")),
            (Some(TERMINAL), Some(LATTE), None)
        );
    }

    #[test]
    fn what_a_table_gets_wrong_is_named_and_the_rest_counts() {
        let (theme, flaws) = Theme::from_table(&table(
            "name = \"dracula\"\naccent = \"bluish\"\ncolour = \"red\"\nred = 300\ngreen = true\nteal = \"cyan\"",
        ));
        assert_eq!(theme, Theme { teal: Color::Cyan, ..MOCHA });
        let said = |key: &str| flaws.iter().find(|(known, _)| known == key).map(|(_, why)| why.as_str()).unwrap();
        assert_eq!(
            said("theme.name"),
            "no theme \"dracula\". There are catppuccin-mocha, catppuccin-latte, terminal, none"
        );
        assert!(said("theme.accent").starts_with("\"bluish\" is not a colour: use \"#rrggbb\""));
        assert!(said("theme.colour").starts_with("unknown colour. The colours are text, bright, muted,"));
        assert!(
            said("theme.red").starts_with("300 is not a colour")
                && said("theme.green").starts_with("true is not a colour")
        );
        assert_eq!(flaws.len(), 5);
    }

    #[test]
    fn no_color_is_followed_unless_the_config_has_a_theme() {
        assert_eq!(Theme::choose(None, true), PLAIN);
        assert!(PLAIN.colors().iter().all(|(_, color)| *color == Color::Reset));
        assert_eq!(Theme::choose(Some(&LATTE), true), LATTE);
        assert_eq!(Theme::choose(Some(&TERMINAL), false), TERMINAL);
    }

    #[test]
    fn the_terminal_theme_uses_the_terminals_own_colours_only() {
        let own = |color: &Color| !matches!(color, Color::Rgb(..) | Color::Indexed(_));
        assert!(TERMINAL.colors().iter().all(|(_, color)| own(color)));
    }
}
