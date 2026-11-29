//! Fuzzy matching and ranking for Search Everywhere.

use std::path::PathBuf;

use crate::command::Command;
use crate::settings::SettingsPage;

/// A fuzzy match: higher scores are better; `positions` are the matched char
/// indices in the candidate (for highlighting).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub score: i64,
    pub positions: Vec<usize>,
}

fn is_boundary(prev: Option<char>, c: char) -> bool {
    match prev {
        None => true,
        Some(p) => {
            !p.is_alphanumeric()
                || (p.is_lowercase() && c.is_uppercase())
                || (p.is_alphabetic() && c.is_ascii_digit())
        }
    }
}

/// Match `query` against `candidate`. Spaces in the query separate words that
/// may match anywhere (in order). Case-insensitive; rewards consecutive runs,
/// word starts and an early first match.
pub fn fuzzy_match(query: &str, candidate: &str) -> Option<Match> {
    let q: Vec<char> = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    if q.is_empty() {
        return Some(Match {
            score: 0,
            positions: Vec::new(),
        });
    }
    let chars: Vec<char> = candidate.chars().collect();
    let lower: Vec<char> = chars
        .iter()
        .map(|c| c.to_lowercase().next().unwrap_or(*c))
        .collect();

    // Greedy forward pass, preferring word-boundary hits when they exist
    // ahead of the next plain hit.
    let mut positions = Vec::with_capacity(q.len());
    let mut i = 0;
    for &qc in &q {
        let plain = (i..lower.len()).find(|&j| lower[j] == qc)?;
        let boundary = (plain..lower.len())
            .find(|&j| lower[j] == qc && is_boundary(j.checked_sub(1).map(|k| chars[k]), chars[j]));
        // Stay on a consecutive run if possible; else jump to a word start.
        let pick = match (positions.last(), boundary) {
            (Some(&last), _) if plain == last + 1 => plain,
            (_, Some(b)) => b,
            _ => plain,
        };
        positions.push(pick);
        i = pick + 1;
    }

    let mut score: i64 = 0;
    for (k, &p) in positions.iter().enumerate() {
        score += 10;
        if is_boundary(p.checked_sub(1).map(|j| chars[j]), chars[p]) {
            score += 20;
        }
        if k > 0 && p == positions[k - 1] + 1 {
            score += 15;
        }
        if chars[p]
            == query
                .chars()
                .filter(|c| !c.is_whitespace())
                .nth(k)
                .unwrap_or(' ')
        {
            score += 1; // exact case
        }
    }
    score -= positions[0] as i64; // earlier is better
    score -= (chars.len() as i64 - q.len() as i64).max(0) / 4; // shorter is better
    if lower.iter().collect::<String>() == q.iter().collect::<String>() {
        score += 100;
    }
    Some(Match { score, positions })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    All,
    Classes,
    Files,
    Symbols,
    Actions,
    Settings,
}

impl Category {
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::Classes,
        Self::Files,
        Self::Symbols,
        Self::Actions,
        Self::Settings,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Classes => "Classes",
            Self::Files => "Files",
            Self::Symbols => "Symbols",
            Self::Actions => "Actions",
            Self::Settings => "Settings",
        }
    }
}

/// What activating a result does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    File(PathBuf),
    Location { path: PathBuf, line: usize },
    Command(Command),
    Settings(SettingsPage),
}

impl Target {
    pub fn into_command(self) -> Command {
        match self {
            Self::File(path) => Command::OpenFile(path),
            Self::Location { path, line } => Command::OpenFileAt { path, line },
            Self::Command(c) => c,
            Self::Settings(page) => Command::ShowSettingsPage(page),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub category: Category,
    /// Single-letter badge shown before the label (C, f, F, A, P).
    pub badge: char,
    pub label: String,
    pub detail: String,
    pub target: Target,
}

#[derive(Clone, Debug)]
pub struct Ranked {
    pub candidate: Candidate,
    pub matched: Match,
}

/// Rank candidates in `category` against `query`, best first.
pub fn rank(
    query: &str,
    candidates: &[Candidate],
    category: Category,
    limit: usize,
) -> Vec<Ranked> {
    let mut out: Vec<Ranked> = candidates
        .iter()
        .filter(|c| category == Category::All || c.category == category)
        .filter_map(|c| {
            fuzzy_match(query, &c.label).map(|m| Ranked {
                candidate: c.clone(),
                matched: m,
            })
        })
        .collect();
    // Stable: ties keep source order (classes, symbols, files, actions, settings).
    out.sort_by_key(|a| std::cmp::Reverse(a.matched.score));
    out.truncate(limit);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subsequence_and_case() {
        assert!(fuzzy_match("ts", "ThreadSolver").is_some());
        assert!(fuzzy_match("thread solve", "ThreadSolver").is_some());
        assert!(fuzzy_match("xyz", "ThreadSolver").is_none());
        assert_eq!(
            fuzzy_match("ts", "ThreadSolver").unwrap().positions,
            vec![0, 6]
        );
    }

    #[test]
    fn word_starts_beat_scattered_hits() {
        let a = fuzzy_match("ts", "ThreadSolver.kt").unwrap().score;
        let b = fuzzy_match("ts", "attests.kt").unwrap().score;
        assert!(a > b, "{a} vs {b}");
        let exact = fuzzy_match("main.rs", "main.rs").unwrap().score;
        let longer = fuzzy_match("main.rs", "main_resources.rs").unwrap().score;
        assert!(exact > longer);
    }

    #[test]
    fn consecutive_runs_are_preferred() {
        let m = fuzzy_match("solve", "ThreadSolver").unwrap();
        assert_eq!(m.positions, vec![6, 7, 8, 9, 10]);
    }

    #[test]
    fn rank_filters_by_category_and_orders_by_score() {
        let c = |cat, label: &str| Candidate {
            category: cat,
            badge: 'x',
            label: label.into(),
            detail: String::new(),
            target: Target::Command(Command::Save),
        };
        let all = vec![
            c(Category::Files, "attests.kt"),
            c(Category::Classes, "ThreadSolver"),
            c(Category::Actions, "Settings…"),
        ];
        let r = rank("ts", &all, Category::All, 10);
        assert_eq!(r[0].candidate.label, "ThreadSolver");
        assert_eq!(r.len(), 3);
        let r = rank("ts", &all, Category::Files, 10);
        assert_eq!(r.len(), 1);
        assert_eq!(rank("", &all, Category::All, 2).len(), 2);
    }
}
