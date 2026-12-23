//! Suggestions for what is being typed into a form field: folders for a
//! path. Tab takes them.

use crate::ops::expand;

/// What a field completes.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Complete {
    #[default]
    None,
    /// A folder on this machine.
    Dir,
}

/// The candidates for the word that ends at the cursor.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Completion {
    /// Byte offset in the field where that word starts.
    pub start: usize,
    /// Whole words to put in its place, best first.
    pub candidates: Vec<String>,
}

impl Completion {
    /// What tab types: the one candidate, or as far as all candidates agree.
    pub fn common(&self) -> Option<String> {
        let first = self.candidates.first()?;
        let mut end = first.len();
        for other in &self.candidates[1..] {
            let same = first.char_indices().zip(other.chars()).take_while(|((_, a), b)| a == b).last();
            end = end.min(same.map_or(0, |((at, c), _)| at + c.len_utf8()));
        }
        Some(first[..end].to_string())
    }
}

/// Most candidates worth showing.
const MOST: usize = 40;

/// Names in the folder a typed path points into that start with its last part.
/// `base` is where a relative path starts. Empty when there is nowhere to look.
fn entries(typed: &str, base: &str, home: &str, dirs_only: bool) -> Vec<String> {
    if typed == "~" {
        return vec!["~/".to_string()];
    }
    let (head, prefix) =
        typed.rsplit_once('/').map_or(("", typed), |(head, prefix)| (&typed[..head.len() + 1], prefix));
    let absolute = typed.starts_with('/') || typed.starts_with('~');
    let folder = match (absolute, base.is_empty()) {
        (true, _) => expand(head, home),
        (false, true) => return Vec::new(),
        (false, false) => format!("{}/{head}", expand(base, home)),
    };
    let Ok(listing) = std::fs::read_dir(&folder) else { return Vec::new() };
    let mut found: Vec<String> = listing
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            // Hidden names show once a dot is typed.
            let wanted =
                name.starts_with(prefix) && (prefix.starts_with('.') || !name.starts_with('.')) && name != ".git";
            let is_dir = entry.path().is_dir();
            (wanted && (is_dir || !dirs_only)).then(|| format!("{head}{name}{}", if is_dir { "/" } else { "" }))
        })
        .collect();
    found.sort();
    found.truncate(MOST);
    found
}

/// Completes a field. `text` is the field up to its cursor, `base` the folder
/// a relative file is in, `home` the home folder.
pub fn complete(kind: &Complete, text: &str, base: &str, home: &str) -> Completion {
    match kind {
        Complete::None => Completion::default(),
        Complete::Dir => Completion {
            start: text.len() - text.trim_start().len(),
            candidates: entries(text.trim_start(), base, home, true),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> String {
        let root = std::env::temp_dir().join(format!("koalaty-complete-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for folder in
            ["Projects/alpha/src", "Projects/atlas", "Projects/beta-backend", "Projects/.hidden", "Projects/alpha/.git"]
        {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        for file in [
            "Projects/alpha/.env",
            "Projects/alpha/.envrc",
            "Projects/alpha/.env.local",
            "Projects/alpha/Cargo.toml",
            "Projects/notes.txt",
        ] {
            std::fs::write(root.join(file), "").unwrap();
        }
        root.to_string_lossy().into_owned()
    }

    #[test]
    fn folders_are_suggested() {
        let home = tree();
        let dirs = |text: &str| complete(&Complete::Dir, text, "", &home).candidates;
        assert_eq!(dirs("~"), ["~/"]);
        assert_eq!(dirs("~/Projects/a"), ["~/Projects/alpha/", "~/Projects/atlas/"]);
        // Files are no folders, and hidden names wait for a dot.
        assert_eq!(dirs("~/Projects/"), ["~/Projects/alpha/", "~/Projects/atlas/", "~/Projects/beta-backend/"]);
        assert_eq!(dirs("~/Projects/."), ["~/Projects/.hidden/"]);
        assert_eq!(dirs(&format!("{home}/Projects/b")), [format!("{home}/Projects/beta-backend/")]);
        assert!(dirs("~/nowhere/x").is_empty());
        // Tab types as far as the candidates agree.
        let both = complete(&Complete::Dir, "~/Projects/a", "", &home);
        assert_eq!(both.common().as_deref(), Some("~/Projects/a"));
        let one = complete(&Complete::Dir, "~/Projects/be", "", &home);
        assert_eq!((one.start, one.common().as_deref()), (0, Some("~/Projects/beta-backend/")));

        assert!(complete(&Complete::None, "x", "", &home).candidates.is_empty());
        let _ = std::fs::remove_dir_all(&home);
    }
}
