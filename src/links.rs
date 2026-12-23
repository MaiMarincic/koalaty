//! Links in screen text: URLs, and words that may name a file. The app
//! checks which of the files exist.

use unicode_width::UnicodeWidthChar;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Url(String),
    /// A word that looks like a path, with the line of `path:12` or `path:12:3`.
    Path {
        path: String,
        line: Option<u32>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub target: Target,
    /// Display columns the link covers in its row, the end excluded.
    pub columns: (u16, u16),
}

/// Characters that end a sentence or close a bracket after a link.
const TRAILING: &str = ".,;:!?)]}>'\"`";

/// The links of one row of text, left to right.
pub fn scan(text: &str) -> Vec<Link> {
    let mut links = Vec::new();
    let mut column = 0usize;
    let mut word: Vec<(char, usize)> = Vec::new();
    for c in text.chars().chain([' ']) {
        if c.is_whitespace() {
            links.extend(link_in(&word));
            word.clear();
        } else {
            word.push((c, column));
        }
        column += c.width().unwrap_or(0);
    }
    links
}

fn link_in(word: &[(char, usize)]) -> Option<Link> {
    let text: String = word.iter().map(|(c, _)| *c).collect();
    let span = |from: usize, to: usize| {
        let end = word[to - 1].1 + word[to - 1].0.width().unwrap_or(0);
        (word[from].1 as u16, end as u16)
    };
    // Indexes count characters, as `word` does.
    let chars: Vec<char> = text.chars().collect();
    let scheme = ["https://", "http://"].iter().find_map(|s| text.find(s).map(|at| text[..at].chars().count()));
    if let Some(from) = scheme {
        let mut to = chars.len();
        while to > from && (TRAILING.contains(chars[to - 1]) || !chars[to - 1].is_ascii()) {
            to -= 1;
        }
        let url: String = chars[from..to].iter().collect();
        return (url.split_once("://").is_some_and(|(_, rest)| !rest.is_empty()))
            .then(|| Link { target: Target::Url(url), columns: span(from, to) });
    }
    // A path starts and ends at a letter, a digit or one of the signs a path has at its ends.
    let starts = |c: char| c.is_alphanumeric() || "/~._".contains(c);
    let ends = |c: char| c.is_alphanumeric() || "/_-".contains(c);
    let from = chars.iter().position(|c| starts(*c))?;
    let to = chars.iter().rposition(|c| ends(*c))? + 1;
    if to <= from {
        return None;
    }
    let found: String = chars[from..to].iter().collect();
    let mut parts = found.split(':');
    let path = parts.next()?.to_string();
    let line = parts.next().and_then(|n| n.parse().ok());
    let named = path.chars().any(char::is_alphanumeric) && (path.contains('/') || path.contains('.'));
    named.then(|| Link { target: Target::Path { path, line }, columns: span(from, to) })
}

/// `path` as Neovim's command line takes it.
pub fn vim_escape(path: &str) -> String {
    let mut out = String::new();
    for c in path.chars() {
        if " \t*?[{`$\\%#'\"|!<".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets(text: &str) -> Vec<Target> {
        scan(text).into_iter().map(|l| l.target).collect()
    }

    fn path(path: &str, line: Option<u32>) -> Target {
        Target::Path { path: path.to_string(), line }
    }

    #[test]
    fn urls_lose_the_punctuation_around_them() {
        let found = targets("see (https://example.com/a?b=1#c), or <http://x.io/y_z/>.");
        assert_eq!(found, [Target::Url("https://example.com/a?b=1#c".into()), Target::Url("http://x.io/y_z/".into())]);
        assert_eq!(targets("https:// only"), []);
    }

    #[test]
    fn paths_keep_their_line() {
        let found = targets("--> src/app.rs:12:5 and `./run.sh`, ~/notes/a.md: README.md. and/or 1.5 --");
        assert_eq!(
            found,
            [
                path("src/app.rs", Some(12)),
                path("./run.sh", None),
                path("~/notes/a.md", None),
                path("README.md", None),
                path("and/or", None),
                path("1.5", None),
            ]
        );
    }

    #[test]
    fn columns_count_wide_characters() {
        let found = scan("\u{4e2d} \u{2502}src/a.rs\u{2502}");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].columns, (4, 12));
    }

    #[test]
    fn vim_gets_spaces_escaped() {
        assert_eq!(vim_escape("my file#1.txt"), "my\\ file\\#1.txt");
    }
}
