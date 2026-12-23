//! Getting around: the places visited, in order, and fuzzy matching for the finder.

use crate::state::Location;

/// Places kept in the history.
const KEPT: usize = 100;

/// The places visited this session, oldest first, like Vim's jump list.
#[derive(Debug, Default)]
pub struct History {
    entries: Vec<Location>,
    at: usize,
}

fn same_place(a: &Location, b: &Location) -> bool {
    a.space == b.space && a.tab == b.tab
}

impl History {
    /// Notes where the user is now. Moving between panes of one tab
    /// updates the current entry; a new space or tab adds one and drops
    /// whatever `back` had left ahead.
    pub fn visit(&mut self, here: Location) {
        match self.entries.get_mut(self.at) {
            Some(current) if same_place(current, &here) => current.pane = here.pane,
            Some(_) => {
                self.entries.truncate(self.at + 1);
                self.entries.retain(|e| !same_place(e, &here));
                self.entries.push(here);
                if self.entries.len() > KEPT {
                    self.entries.remove(0);
                }
                self.at = self.entries.len() - 1;
            }
            None => {
                self.entries = vec![here];
                self.at = 0;
            }
        }
    }

    pub fn back(&mut self) -> Option<Location> {
        self.at = self.at.checked_sub(1)?;
        self.entries.get(self.at).cloned()
    }

    pub fn forward(&mut self) -> Option<Location> {
        let next = self.entries.get(self.at + 1)?.clone();
        self.at += 1;
        Some(next)
    }

    /// Back to the nearest earlier place that is `wanted`, over the ones between.
    pub fn back_to(&mut self, wanted: impl Fn(&Location) -> bool) -> Option<Location> {
        let at = (0..self.at).rev().find(|at| wanted(&self.entries[*at]))?;
        self.at = at;
        self.entries.get(at).cloned()
    }

    /// Forward to the nearest later place that is `wanted`.
    pub fn forward_to(&mut self, wanted: impl Fn(&Location) -> bool) -> Option<Location> {
        let at = (self.at + 1..self.entries.len()).find(|at| wanted(&self.entries[*at]))?;
        self.at = at;
        self.entries.get(at).cloned()
    }

    /// The place before this one. It trades places with the current entry,
    /// so calling it twice comes back.
    pub fn alternate(&mut self) -> Option<Location> {
        let previous = self.at.checked_sub(1)?;
        self.entries.swap(previous, self.at);
        self.entries.get(self.at).cloned()
    }

    /// The place before this one, without going there.
    pub fn peek_previous(&self) -> Option<Location> {
        self.entries.get(self.at.checked_sub(1)?).cloned()
    }

    /// Forgets a place that no longer exists.
    pub fn forget(&mut self, gone: impl Fn(&Location) -> bool) {
        let current = self.entries.get(self.at).cloned();
        self.entries.retain(|e| !gone(e));
        let kept = current.and_then(|c| self.entries.iter().position(|e| *e == c));
        self.at = kept.unwrap_or(self.entries.len().saturating_sub(1));
    }
}

/// How well `text` matches one word of a query: its letters in order,
/// anywhere. Higher is better. Letters next to each other and letters at the
/// start of a word count more, so `kf` finds `koalaty / feat` before `backoff`.
/// Adds the matched positions to `hits`.
fn word_score(word: &str, text: &[char], hits: &mut Vec<usize>) -> Option<i64> {
    let (mut score, mut from, mut last) = (0i64, 0usize, None::<usize>);
    for wanted in word.chars() {
        let found = (from..text.len()).find(|i| text[*i] == wanted)?;
        // Prefer a later hit at a word start over the first hit mid-word.
        let starts = |i: usize| i == 0 || !text[i - 1].is_alphanumeric();
        let at = (found..text.len()).find(|i| text[*i] == wanted && starts(*i)).filter(|_| !starts(found));
        let at = match last {
            Some(l) if found == l + 1 => found,
            _ => at.unwrap_or(found),
        };
        score += 10;
        if starts(at) {
            score += 15;
        }
        if last.is_some_and(|l| at == l + 1) {
            score += 20;
        }
        score -= (at - from).min(10) as i64;
        hits.push(at);
        last = Some(at);
        from = at + 1;
    }
    Some(score)
}

/// Scores `text` against a query of words split by spaces. Every word has
/// to match. None when one does not.
#[cfg(test)]
pub fn fuzzy(query: &str, text: &str) -> Option<i64> {
    fuzzy_hits(query, text).map(|(score, _)| score)
}

/// Like `fuzzy`, with the character positions that matched, for highlighting.
pub fn fuzzy_hits(query: &str, text: &str) -> Option<(i64, Vec<usize>)> {
    let text: Vec<char> = text.to_lowercase().chars().collect();
    let mut hits = Vec::new();
    let mut total = 0;
    for word in query.split_whitespace() {
        total += word_score(&word.to_lowercase(), &text, &mut hits)?;
    }
    Some((total, hits))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(space: &str, tab: &str, pane: &str) -> Location {
        Location { space: space.into(), tab: tab.into(), pane: pane.into() }
    }

    #[test]
    fn the_history_walks_back_and_forward() {
        let mut h = History::default();
        assert_eq!(h.back(), None);
        h.visit(at("s1", "t1", "p1"));
        h.visit(at("s1", "t1", "p2"));
        h.visit(at("s2", "t3", "p3"));
        h.visit(at("s3", "t4", "p4"));
        assert_eq!(h.back(), Some(at("s2", "t3", "p3")));
        // Pane moves inside a tab update the entry instead of adding one.
        assert_eq!(h.back(), Some(at("s1", "t1", "p2")));
        assert_eq!(h.back(), None);
        assert_eq!(h.forward(), Some(at("s2", "t3", "p3")));
        // A new place drops what was ahead.
        h.visit(at("s9", "t9", "p9"));
        assert_eq!(h.forward(), None);
        assert_eq!(h.back(), Some(at("s2", "t3", "p3")));
    }

    #[test]
    fn the_history_can_stop_at_some_places_only() {
        let mut h = History::default();
        for (space, tab) in [("s1", "agent1"), ("s2", "shell"), ("s3", "agent2"), ("s4", "docs")] {
            h.visit(at(space, tab, "p"));
        }
        let agent = |place: &Location| place.tab.starts_with("agent");
        assert_eq!(h.back_to(agent), Some(at("s3", "agent2", "p")));
        assert_eq!(h.back_to(agent), Some(at("s1", "agent1", "p")));
        // Nothing further: the place stays.
        assert_eq!(h.back_to(agent), None);
        assert_eq!(h.forward(), Some(at("s2", "shell", "p")));
        assert_eq!(h.forward_to(agent), Some(at("s3", "agent2", "p")));
        assert_eq!(h.forward_to(agent), None);
        assert_eq!(h.forward(), Some(at("s4", "docs", "p")));
    }

    #[test]
    fn alternate_flips_between_the_last_two_places() {
        let mut h = History::default();
        h.visit(at("s1", "t1", "p1"));
        assert_eq!(h.alternate(), None);
        h.visit(at("s2", "t2", "p2"));
        h.visit(at("s3", "t3", "p3"));
        assert_eq!(h.alternate(), Some(at("s2", "t2", "p2")));
        h.visit(at("s2", "t2", "p2"));
        assert_eq!(h.alternate(), Some(at("s3", "t3", "p3")));
        h.visit(at("s3", "t3", "p3"));
        assert_eq!(h.alternate(), Some(at("s2", "t2", "p2")));
        // Going back to a place moves it to the end instead of listing it twice.
        h.visit(at("s2", "t2", "p2"));
        h.visit(at("s1", "t1", "p1"));
        assert_eq!(h.alternate(), Some(at("s2", "t2", "p2")));
    }

    #[test]
    fn closed_places_leave_the_history() {
        let mut h = History::default();
        for (s, t) in [("s1", "t1"), ("s2", "t2"), ("s3", "t3")] {
            h.visit(at(s, t, "p"));
        }
        h.forget(|l| l.space == "s2");
        assert_eq!(h.back(), Some(at("s1", "t1", "p")));
    }

    #[test]
    fn fuzzy_matching_prefers_word_starts_and_runs() {
        assert_eq!(fuzzy("xyz", "koalaty / main"), None);
        assert!(fuzzy("", "anything").is_some());
        let score = |q, t| fuzzy(q, t).unwrap();
        assert!(score("kf", "koalaty / feat-login") > score("kf", "backoff / main"));
        assert!(score("main", "demo / main") > score("main", "demo / my-admin"));
        assert!(score("bt back", "beta-backend / main") > 0);
        // Words match in any order, and case does not matter.
        assert!(fuzzy("Login KOALA", "koalaty / feat-login").is_some());
        assert_eq!(fuzzy("login zzz", "koalaty / feat-login"), None);
        assert_eq!(fuzzy_hits("kf", "koalaty / feat").unwrap().1, [0, 10]);
    }
}
