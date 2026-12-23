//! Every glyph koalaty draws itself, in three sets. `[ui] icons` in the
//! config picks one: `nerd` (the default) needs a Nerd Font, `unicode`
//! uses only characters most fonts have, and `ascii` only what every
//! terminal can show.

use crate::agents::Tint;
use ratatui::symbols::border;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    Nerd,
    Unicode,
    Ascii,
}

impl Set {
    pub const ALL: [Set; 3] = [Set::Nerd, Set::Unicode, Set::Ascii];

    pub fn word(self) -> &'static str {
        match self {
            Set::Nerd => "nerd",
            Set::Unicode => "unicode",
            Set::Ascii => "ascii",
        }
    }

    /// The set a word of the config names.
    pub fn named(word: &str) -> Option<Set> {
        let word = word.trim().to_ascii_lowercase();
        Set::ALL.into_iter().find(|set| set.word() == word)
    }

    pub fn icons(self) -> &'static Icons {
        match self {
            Set::Nerd => &NERD,
            Set::Unicode => &UNICODE,
            Set::Ascii => &ASCII,
        }
    }
}

/// The glyphs of one set. Each is one column wide unless it says otherwise.
#[derive(Debug, PartialEq)]
pub struct Icons {
    pub set: Set,
    /// The mark of an agent's status: working, done.
    pub dot: &'static str,
    /// The mark of an idle agent.
    pub ring: &'static str,
    /// The bar in front of the selected row of a list.
    pub bar: &'static str,
    /// The bar down the left edge of the space and the agent the user is in.
    pub edge: &'static str,
    /// Stands for text that was cut. Any width.
    pub ellipsis: &'static str,
    /// Between two parts of one line. Any width.
    pub separator: &'static str,
    /// The line after a heading of the sidebar.
    pub rule: &'static str,
    /// In front of a worktree listed under its repository.
    pub nested: &'static str,
    /// After a space's count of tabs.
    pub tabs: &'static str,
    /// In front of a tab's count of panes.
    pub panes: &'static str,
    /// In front of a branch name.
    pub branch: &'static str,
    /// Commits ahead and behind.
    pub ahead: &'static str,
    pub behind: &'static str,
    /// Tabs that do not fit, on the left and on the right.
    pub more_left: &'static str,
    pub more_right: &'static str,
    /// A marked row of a list.
    pub check: &'static str,
    /// In front of what is typed into a list's filter.
    pub prompt: &'static str,
    /// Koalaty's own mark, on the bar on top of the sidebar. Any width.
    pub logo: &'static str,
    /// This machine and another one.
    pub laptop: &'static str,
    pub server: &'static str,
    /// An agent, in the sets that have no icon per program.
    pub agent: &'static str,
    /// The frame of a dialog and of a pane that is not focused.
    pub frame: border::Set<'static>,
    /// The frame of the focused pane.
    pub frame_focused: border::Set<'static>,
}

/// What koalaty has always drawn. It needs a Nerd Font for the branch, the koala, the machines and the agents.
pub static NERD: Icons = Icons {
    set: Set::Nerd,
    dot: "\u{25cf}",
    ring: "\u{25cb}",
    bar: "\u{258e}",
    edge: "\u{258c}",
    ellipsis: "\u{2026}",
    separator: "\u{b7}",
    rule: "\u{2500}",
    nested: "\u{2514}",
    tabs: "\u{25ab}",
    panes: "\u{25eb}",
    branch: "\u{e0a0}",
    ahead: "\u{2191}",
    behind: "\u{2193}",
    more_left: "\u{2039}",
    more_right: "\u{203a}",
    check: "\u{2713}",
    prompt: "\u{276f}",
    logo: "\u{f173f}",
    laptop: "\u{f109}",
    server: "\u{f233}",
    agent: "\u{f06a9}",
    frame: border::ROUNDED,
    frame_focused: border::THICK,
};

/// The same without the private glyphs of a Nerd Font, and without the few signs some fonts lack.
pub static UNICODE: Icons = Icons {
    set: Set::Unicode,
    panes: "\u{25a1}",
    branch: "\u{28f}",
    check: "\u{221a}",
    prompt: ">",
    logo: "koalaty",
    laptop: "\u{2302}",
    server: "\u{2261}",
    agent: "\u{25c6}",
    ..copy(&NERD)
};

/// Only the characters every terminal and every font has.
pub static ASCII: Icons = Icons {
    set: Set::Ascii,
    dot: "*",
    ring: "o",
    bar: ">",
    edge: "|",
    ellipsis: "...",
    separator: "|",
    rule: "-",
    nested: "`",
    tabs: "t",
    panes: "x",
    branch: "@",
    ahead: "^",
    behind: "v",
    more_left: "<",
    more_right: ">",
    check: "x",
    prompt: ">",
    logo: "koalaty",
    laptop: "~",
    server: "#",
    agent: "*",
    frame: border::Set {
        top_left: "+",
        top_right: "+",
        bottom_left: "+",
        bottom_right: "+",
        vertical_left: "|",
        vertical_right: "|",
        horizontal_top: "-",
        horizontal_bottom: "-",
    },
    // Without a heavier line to draw, the focused pane's frame is doubled along the top and the bottom.
    frame_focused: border::Set {
        top_left: "#",
        top_right: "#",
        bottom_left: "#",
        bottom_right: "#",
        vertical_left: "|",
        vertical_right: "|",
        horizontal_top: "=",
        horizontal_bottom: "=",
    },
};

/// A set to start another one from.
const fn copy(of: &Icons) -> Icons {
    Icons {
        set: of.set,
        dot: of.dot,
        ring: of.ring,
        bar: of.bar,
        edge: of.edge,
        ellipsis: of.ellipsis,
        separator: of.separator,
        rule: of.rule,
        nested: of.nested,
        tabs: of.tabs,
        panes: of.panes,
        branch: of.branch,
        ahead: of.ahead,
        behind: of.behind,
        more_left: of.more_left,
        more_right: of.more_right,
        check: of.check,
        prompt: of.prompt,
        logo: of.logo,
        laptop: of.laptop,
        server: of.server,
        agent: of.agent,
        frame: of.frame,
        frame_focused: of.frame_focused,
    }
}

/// The set koalaty draws with. Tests never change it, so every test draws with the default.
static CURRENT: AtomicU8 = AtomicU8::new(0);

#[cfg(test)]
thread_local! {
    /// The set one test draws with, on its own thread.
    static IN_TEST: std::cell::Cell<Option<Set>> = const { std::cell::Cell::new(None) };
}

/// Draws with `set` on this thread until it is given None.
#[cfg(test)]
pub fn set_in_test(set: Option<Set>) {
    IN_TEST.set(set);
}

/// The glyphs to draw with.
pub fn get() -> &'static Icons {
    #[cfg(test)]
    if let Some(set) = IN_TEST.get() {
        return set.icons();
    }
    Set::ALL.get(CURRENT.load(Ordering::Relaxed) as usize).copied().unwrap_or(Set::Nerd).icons()
}

/// Makes `set` the one to draw with, at the start and when the config is read again.
pub fn set(set: Set) {
    let at = Set::ALL.iter().position(|known| *known == set).unwrap_or(0);
    CURRENT.store(at as u8, Ordering::Relaxed);
}

/// The sign between two parts of one line, with two spaces on each side: `a  ·  b`.
pub fn spaced() -> String {
    format!("  {}  ", get().separator)
}

/// Whether a glyph can be drawn in a set: any in `nerd`, none of a Nerd Font's private ones in `unicode`, ASCII only in `ascii`.
pub fn fits(glyph: &str, set: Set) -> bool {
    let private = |c: char| matches!(c as u32, 0xe000..=0xf8ff | 0xf0000..=0x10ffff);
    match set {
        Set::Nerd => true,
        Set::Unicode => !glyph.chars().any(private),
        Set::Ascii => glyph.is_ascii(),
    }
}

/// The icon and the tint of the program an agent is. A Nerd Font has one
/// per program. The other sets have one for all, in the program's tint.
pub fn agent(program: &str, icons: &'static Icons) -> (&'static str, Tint) {
    let (glyph, tint) = crate::agents::icon(program);
    (if icons.set == Set::Nerd { glyph } else { icons.agent }, tint)
}

/// The icon of a machine: the one a person picked for it when the set can
/// draw it, else a laptop for this machine and a server for another.
pub fn machine<'a>(picked: Option<&'a str>, local: bool, icons: &'static Icons) -> &'a str {
    let default = if local { icons.laptop } else { icons.server };
    picked.filter(|glyph| !glyph.is_empty() && fits(glyph, icons.set)).unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;
    use unicode_width::UnicodeWidthStr;

    /// Every glyph of a set with its name. The ones of any width are last.
    fn glyphs(icons: &Icons) -> Vec<(&'static str, &'static str)> {
        let mut all = vec![
            ("dot", icons.dot),
            ("ring", icons.ring),
            ("bar", icons.bar),
            ("edge", icons.edge),
            ("rule", icons.rule),
            ("nested", icons.nested),
            ("tabs", icons.tabs),
            ("panes", icons.panes),
            ("branch", icons.branch),
            ("ahead", icons.ahead),
            ("behind", icons.behind),
            ("more_left", icons.more_left),
            ("more_right", icons.more_right),
            ("check", icons.check),
            ("prompt", icons.prompt),
            ("laptop", icons.laptop),
            ("server", icons.server),
            ("agent", icons.agent),
        ];
        let frames = [icons.frame, icons.frame_focused];
        for frame in frames {
            all.extend(
                [frame.top_left, frame.top_right, frame.bottom_left, frame.bottom_right].map(|glyph| ("corner", glyph)),
            );
            all.extend(
                [frame.vertical_left, frame.vertical_right, frame.horizontal_top, frame.horizontal_bottom]
                    .map(|glyph| ("line", glyph)),
            );
        }
        all.extend([("ellipsis", icons.ellipsis), ("separator", icons.separator), ("logo", icons.logo)]);
        all
    }

    #[test]
    fn the_default_set_is_what_koalaty_always_drew() {
        assert_eq!(get(), &NERD);
        let was = [
            ("dot", "\u{25cf}"),
            ("ring", "\u{25cb}"),
            ("bar", "\u{258e}"),
            ("edge", "\u{258c}"),
            ("rule", "\u{2500}"),
            ("nested", "\u{2514}"),
            ("tabs", "\u{25ab}"),
            ("panes", "\u{25eb}"),
            ("branch", "\u{e0a0}"),
            ("ahead", "\u{2191}"),
            ("behind", "\u{2193}"),
            ("more_left", "\u{2039}"),
            ("more_right", "\u{203a}"),
            ("check", "\u{2713}"),
            ("prompt", "\u{276f}"),
            ("laptop", "\u{f109}"),
            ("server", "\u{f233}"),
            ("agent", "\u{f06a9}"),
        ];
        assert_eq!(glyphs(&NERD)[..was.len()], was);
        assert_eq!((NERD.ellipsis, NERD.separator, NERD.logo), ("\u{2026}", "\u{b7}", "\u{f173f}"));
        assert_eq!((NERD.frame, NERD.frame_focused), (border::ROUNDED, border::THICK));
    }

    #[test]
    fn each_set_keeps_to_the_characters_it_promises() {
        for (_, glyph) in glyphs(&UNICODE) {
            assert!(fits(glyph, Set::Unicode), "{glyph:?} needs a Nerd Font");
        }
        for (name, glyph) in glyphs(&ASCII) {
            assert!(glyph.is_ascii(), "{name} is {glyph:?}");
        }
        // The layout counts on one column for each, the last three aside.
        for set in Set::ALL {
            let all = glyphs(set.icons());
            for (name, glyph) in &all[..all.len() - 3] {
                assert_eq!(glyph.width(), 1, "{name} of {} is {glyph:?}", set.word());
            }
        }
    }

    #[test]
    fn sets_have_names() {
        assert_eq!(
            (Set::named("Unicode"), Set::named(" ascii "), Set::named("nerd"), Set::named("emoji")),
            (Some(Set::Unicode), Some(Set::Ascii), Some(Set::Nerd), None)
        );
        for set in Set::ALL {
            assert_eq!((Set::named(set.word()), set.icons().set), (Some(set), set));
        }
    }

    #[test]
    fn agents_and_machines_have_an_icon_in_every_set() {
        assert_eq!(agent("claude-code", &NERD), ("\u{ec82}", Tint::Peach));
        assert_eq!(
            (agent("claude-code", &UNICODE), agent("codex", &ASCII)),
            (("\u{25c6}", Tint::Peach), ("*", Tint::Text))
        );
        // A picked icon shows where the set can draw it.
        assert_eq!(
            (machine(None, true, &NERD), machine(None, false, &NERD), machine(Some("\u{f303}"), false, &NERD)),
            ("\u{f109}", "\u{f233}", "\u{f303}")
        );
        assert_eq!(
            (machine(Some("\u{f303}"), false, &UNICODE), machine(Some("\u{2605}"), true, &UNICODE)),
            ("\u{2261}", "\u{2605}")
        );
        assert_eq!(
            (
                machine(Some("\u{2605}"), true, &ASCII),
                machine(Some("M"), false, &ASCII),
                machine(Some(""), false, &ASCII)
            ),
            ("~", "M", "#")
        );
    }
}
