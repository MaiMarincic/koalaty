//! Coding agents koalaty knows by name: what each calls itself in its status
//! report (OSC 7501 `app`), the name and icon it gets, and the skill text in
//! the formats agents read.
//!
//! The keys and the other names are the Herdr app's (`defaults/programs.json`,
//! v0.1.21), so both clients call an agent the same thing.

use anyhow::{Result, bail};

/// The colour of an agent's icon. The UI turns it into a colour of its palette.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tint {
    Peach,
    Text,
    Blue,
    Violet,
    Green,
    Teal,
    Yellow,
    Muted,
}

/// A coding agent.
pub struct Known {
    /// The Herdr app's key for it.
    pub key: &'static str,
    /// What the Herdr app calls it, and koalaty with it.
    pub name: &'static str,
    /// Other names: what it reports as `app`, or what its process is called.
    pub also: &'static [&'static str],
    /// A Nerd Font glyph.
    pub icon: &'static str,
    pub tint: Tint,
}

/// The robot every other agent gets.
const ROBOT: &str = "\u{f06a9}";

const fn known(
    key: &'static str,
    name: &'static str,
    also: &'static [&'static str],
    icon: &'static str,
    tint: Tint,
) -> Known {
    Known { key, name, also, icon, tint }
}

/// The agents of the Herdr app's table, in its order, with its keys, names and other names.
pub const KNOWN: &[Known] = &[
    known("claude", "Claude Code", &["claude-code"], "\u{ec82}", Tint::Peach),
    known("codex", "Codex", &[], "\u{ec81}", Tint::Text),
    known("pi", "Pi", &[], "\u{f03ff}", Tint::Teal),
    known("pig", "PiG", &[], "\u{f03ff}", Tint::Teal),
    known("opencode", "OpenCode", &[], "\u{ea85}", Tint::Text),
    // `agent` is what Cursor's process is called.
    known("cursor", "Cursor", &["agent", "cursor-agent"], "\u{ec5c}", Tint::Text),
    known("copilot", "Copilot", &["github-copilot"], "\u{ec1e}", Tint::Violet),
    known("amp", "Amp", &[], "\u{f140b}", Tint::Yellow),
    known("grok", "Grok", &["grok-build"], ROBOT, Tint::Text),
    known("dsh-tui", "DeepSeek Harness", &[], ROBOT, Tint::Blue),
    known("goose", "goose", &[], ROBOT, Tint::Text),
    known("antigravity", "Antigravity", &["agy"], ROBOT, Tint::Blue),
    known("kimi", "Kimi", &["kimi-code", "kimicodecli"], ROBOT, Tint::Text),
    known("kiro", "Kiro", &["kiro-cli"], ROBOT, Tint::Violet),
    known("hermes", "Hermes", &[], ROBOT, Tint::Yellow),
    known("mastracode", "Mastra Code", &[], ROBOT, Tint::Text),
    known("qoder", "Qoder", &["qodercli"], ROBOT, Tint::Green),
    known("muse", "Muse", &[], ROBOT, Tint::Violet),
    known("crush", "Crush", &[], "\u{ec04}", Tint::Violet),
    known("command-code", "Command Code", &[], ROBOT, Tint::Text),
    known("prime-agent", "Prime", &[], ROBOT, Tint::Text),
    known("gemini", "Gemini", &[], "\u{ec21}", Tint::Blue),
    known("ollama", "Ollama", &[], ROBOT, Tint::Text),
    known("omp", "oh-my-pi", &["oh-my-pi"], "\u{f03ff}", Tint::Violet),
];

/// The agent a name stands for, as the Herdr app finds it: by key, else by
/// one of its other names, whatever the case.
pub fn find(name: &str) -> Option<&'static Known> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let by_key = KNOWN.iter().find(|k| k.key.eq_ignore_ascii_case(name));
    by_key.or_else(|| KNOWN.iter().find(|k| k.also.iter().any(|a| a.eq_ignore_ascii_case(name))))
}

/// What to call an agent that reported `app`, as the Herdr app does:
/// `Claude Code` for `claude-code`, and its own word for one the table does not have.
pub fn name(app: &str) -> &str {
    find(app).map_or(app, |k| k.name)
}

/// The icon of a program and its colour, from what it reported as `app` or
/// what its process is called. A program the table does not have by name
/// gets the icon of the agent its name contains, else a robot.
pub fn icon(program: &str) -> (&'static str, Tint) {
    let lower = program.to_lowercase();
    let known = find(program).or_else(|| KNOWN.iter().find(|k| k.key.len() > 3 && lower.contains(k.key)));
    match known {
        Some(k) => (k.icon, k.tint),
        None if lower.contains("openai") => ("\u{ec81}", Tint::Text),
        None => (ROBOT, Tint::Muted),
    }
}

/// Whether a terminal runs `agent`, the word of an action's `agent = "..."`.
/// It matches when the `app` the terminal reported, its foreground program
/// or its title contains the word, as it always did: `agent = "claude"` and
/// `agent = "claude-code"` are both true for Claude Code. It also matches
/// when the word and the reported `app`, or the program, are names of one
/// agent: `agent = "cursor"` is true for the process `cursor-agent`.
pub fn runs(agent: &str, app: &str, foreground: &str, title: &str) -> bool {
    let word = agent.trim().to_lowercase();
    if word.is_empty() {
        return false;
    }
    if [app, foreground, title].iter().any(|s| s.to_lowercase().contains(&word)) {
        return true;
    }
    let by_name = || KNOWN.iter().find(|k| k.name.to_lowercase() == word);
    let Some(wanted) = find(&word).or_else(by_name) else { return false };
    // A reported `app` settles which agent it is. Without one the process name does.
    let told = if app.is_empty() { foreground } else { app };
    find(told).is_some_and(|k| k.key == wanted.key)
}

/// The skill as the repo ships it, for agents that read `SKILL.md`.
const SKILL: &str = include_str!("../skill/koalaty/SKILL.md");

/// The formats `koalaty --skill` prints.
pub const SKILL_FORMATS: &str =
    "skill (SKILL.md, the default) or agents (a section for AGENTS.md, GEMINI.md and the like)";

/// When the section applies: what the skill's description tells an agent that picks skills.
const SCOPE: &str = "\nThis section applies only when the user asks about koalaty or its settings, or when the environment variable \
                     `KOALATY_SPACE` is set and the user asks to open, split, rename, pin or close a tab or pane, make a worktree, start another agent, or inspect \
                     or message another pane. Otherwise skip it.\n";

/// A skill file's text after its front matter.
fn body(skill: &str) -> &str {
    let Some(rest) = skill.strip_prefix("---\n") else { return skill };
    rest.split_once("\n---\n").map_or(skill, |(_, body)| body.trim_start_matches('\n'))
}

/// The skill in `format`.
/// - `skill`: the `SKILL.md` file with its front matter. Claude Code and every agent that reads Agent Skills take it.
/// - `agents`: the same guidance without front matter, its headings one level down, to paste into an
///   `AGENTS.md`, `GEMINI.md`, `CONVENTIONS.md` or a rules file. Those files are always in context, so
///   the text says first when it applies.
pub fn skill(format: Option<&str>) -> Result<String> {
    match format.unwrap_or("skill") {
        "skill" | "claude" | "skill.md" => Ok(SKILL.to_string()),
        "agents" | "agents-md" | "agents.md" | "markdown" | "md" => {
            let mut out = String::new();
            let mut fenced = false;
            for line in body(SKILL).lines() {
                fenced ^= line.starts_with("```");
                if !fenced && line.starts_with('#') {
                    out.push('#');
                }
                out.push_str(line);
                out.push('\n');
                // A skill is read when it applies. This text is always read, so it says when it does.
                if line == "# Koalaty" {
                    out.push_str(SCOPE);
                }
            }
            Ok(out)
        }
        other => bail!("unknown skill format {other:?}. It is {SKILL_FORMATS}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_is_found_by_key_or_other_name_as_the_herdr_app_does() {
        assert_eq!(find("claude-code").map(|k| k.key), Some("claude"));
        assert_eq!(find("Claude").map(|k| k.key), Some("claude"));
        assert_eq!(find("github-copilot").map(|k| k.key), Some("copilot"));
        // Cursor's process is called `agent`.
        assert_eq!(find("agent").map(|k| k.key), Some("cursor"));
        assert_eq!(find("cursor-agent").map(|k| k.key), Some("cursor"));
        assert_eq!(find("oh-my-pi").map(|k| k.key), Some("omp"));
        assert!(find("").is_none() && find("node").is_none() && find("claudette").is_none());
        // The name is the Herdr app's, and the agent's own word when the app has none for it.
        assert_eq!((name("claude-code"), name("codex"), name("my-tool")), ("Claude Code", "Codex", "my-tool"));
        assert_eq!((name("github-copilot"), name("omp"), name("qwen-code")), ("Copilot", "oh-my-pi", "qwen-code"));
    }

    #[test]
    fn the_table_is_the_herdr_apps() {
        // defaults/programs.json of the app has these agents, in this order.
        let keys: Vec<&str> = KNOWN.iter().map(|k| k.key).collect();
        let app = "claude codex pi pig opencode cursor copilot amp grok dsh-tui goose antigravity kimi kiro hermes mastracode \
                   qoder muse crush command-code prime-agent gemini ollama omp";
        assert_eq!(keys, app.split_whitespace().collect::<Vec<_>>());
        let mut seen = std::collections::HashSet::new();
        for agent in KNOWN {
            assert!(!agent.name.is_empty());
            for word in std::iter::once(&agent.key).chain(agent.also) {
                assert!(seen.insert(word.to_lowercase()), "{word} is there twice");
                let fits = word.len() <= 32 && word.chars().all(|c| c.is_ascii_alphanumeric() || "_.+-".contains(c));
                assert!(fits, "{word} is no valid app");
            }
        }
    }

    #[test]
    fn icons_fall_back_to_a_robot() {
        assert_eq!(icon("claude-code"), ("\u{ec82}", Tint::Peach));
        assert_eq!(icon("claude"), ("\u{ec82}", Tint::Peach));
        assert_eq!(icon("codex"), ("\u{ec81}", Tint::Text));
        assert_eq!(icon("openai-something"), ("\u{ec81}", Tint::Text));
        assert_eq!(icon("gemini").0, "\u{ec21}");
        assert_eq!(icon("github-copilot").0, "\u{ec1e}");
        // A name that only contains an agent's name still gets its icon.
        assert_eq!(icon("claude-next").0, "\u{ec82}");
        // Short keys such as `pi` and `amp` are in too many words to guess from.
        assert_eq!(icon("pipenv"), (ROBOT, Tint::Muted));
        assert_eq!(icon("node"), (ROBOT, Tint::Muted));
        assert_eq!(icon(""), (ROBOT, Tint::Muted));
    }

    #[test]
    fn an_action_agent_matches_by_word_or_by_being_the_same_agent() {
        // As before: the word is in what the terminal says about itself.
        assert!(runs("claude", "claude-code", "node", ""));
        assert!(runs("claude-code", "claude-code", "node", ""));
        assert!(runs("VIM", "", "nvim", ""));
        assert!(runs("codex", "", "", "codex - fix the test"));
        assert!(!runs("codex", "claude-code", "node", "notes"));
        // The same agent under another of its names, the one on screen included.
        assert!(runs("claude-code", "", "claude", ""));
        assert!(runs("Claude Code", "claude-code", "node", ""));
        assert!(runs("cursor", "", "agent", ""));
        assert!(runs("copilot", "github-copilot", "node", ""));
        assert!(runs("omp", "oh-my-pi", "bun", ""));
        // The report wins over the process: Gemini runs as node.
        assert!(runs("gemini", "gemini", "node", ""));
        assert!(!runs("cursor", "gemini", "agent", ""));
        assert!(!runs("", "claude-code", "claude", "") && !runs("gemini", "", "node", ""));
    }

    #[test]
    fn the_skill_prints_as_a_skill_file_and_as_a_section() {
        let file = skill(None).unwrap();
        assert!(file.starts_with("---\nname: koalaty\n") && file == skill(Some("skill")).unwrap());
        let section = skill(Some("agents")).unwrap();
        assert!(section.starts_with("## Koalaty\n\nThis section applies only when"), "{}", &section[..40]);
        assert!(!section.contains("\n---\n") && !section.contains("description:"));
        assert!(section.contains("\n### Open a tab\n") && section.contains("KOALATY_SPACE"));
        // A comment in a code block is no heading.
        assert!(section.contains("\nkoalaty spaces   # every space"));
        assert!(!section.lines().any(|line| line.starts_with("# ")));
        assert!(skill(Some("yaml")).is_err());
    }
}
