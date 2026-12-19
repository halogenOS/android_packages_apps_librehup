// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::borrow::Cow;

const MIN_FUZZY_QUERY_CHARS: usize = 4;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum MatchRank {
    Exact,
    Prefix,
    Substring,
    Fuzzy,
}

pub struct SearchQuery {
    folded: String,
    chars: Vec<char>,
}

impl SearchQuery {
    #[must_use]
    pub fn new(typed: &str) -> Option<Self> {
        let trimmed = typed.trim();
        if trimmed.is_empty() {
            return None;
        }
        let folded = fold_for_search(trimmed);
        let chars = folded.chars().collect();
        Some(Self { folded, chars })
    }

    #[must_use]
    pub fn rank(&self, label: &str) -> Option<MatchRank> {
        let label_folded = fold_for_search(label);
        if label_folded == self.folded {
            return Some(MatchRank::Exact);
        }
        if label_folded.starts_with(&self.folded) {
            return Some(MatchRank::Prefix);
        }
        if label_folded.contains(&self.folded) {
            return Some(MatchRank::Substring);
        }
        if self.chars.len() >= MIN_FUZZY_QUERY_CHARS && fuzzy_matches(&self.chars, &label_folded) {
            return Some(MatchRank::Fuzzy);
        }
        None
    }
}

pub fn matching<'a, T>(
    items: impl IntoIterator<Item = &'a T>,
    typed: &str,
    labels: impl Fn(&'a T) -> Vec<Cow<'a, str>>,
) -> Vec<&'a T> {
    let Some(query) = SearchQuery::new(typed) else {
        return items.into_iter().collect();
    };
    let mut matched: Vec<(MatchRank, &'a T)> = (items.into_iter())
        .filter_map(|item| {
            let labels = labels(item);
            let best = labels.iter().filter_map(|label| query.rank(label)).min();
            best.map(|rank| (rank, item))
        })
        .collect();
    matched.sort_by_key(|(rank, _)| *rank);
    matched.into_iter().map(|(_, item)| item).collect()
}

fn fold_for_search(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for character in text.chars() {
        if matches!(character, 'ß' | 'ẞ') {
            folded.push_str("ss");
        } else {
            for lower in character.to_lowercase() {
                folded.push(lower);
            }
        }
    }
    folded
}

fn fuzzy_matches(query: &[char], label_folded: &str) -> bool {
    let mut word_chars = Vec::new();
    for word in label_folded.split(|character: char| !character.is_alphanumeric()) {
        if word.is_empty() {
            continue;
        }
        word_chars.clear();
        word_chars.extend(word.chars());
        if within_damerau_levenshtein_one(query, &word_chars) {
            return true;
        }
    }
    let label_chars: Vec<char> = label_folded.chars().collect();
    let min_window = query.len().saturating_sub(1).max(MIN_FUZZY_QUERY_CHARS);
    let max_window = query.len().saturating_add(1);
    (min_window..=max_window).any(|window_len| {
        label_chars
            .windows(window_len)
            .any(|window| within_damerau_levenshtein_one(query, window))
    })
}

pub(crate) fn within_damerau_levenshtein_one(first: &[char], second: &[char]) -> bool {
    if first.len() == second.len() {
        let Some(diff) = first
            .iter()
            .zip(second)
            .position(|(left, right)| left != right)
        else {
            return true;
        };
        if first[diff + 1..] == second[diff + 1..] {
            return true;
        }
        return diff + 1 < first.len()
            && first[diff] == second[diff + 1]
            && first[diff + 1] == second[diff]
            && first[diff + 2..] == second[diff + 2..];
    }
    if first.len() + 1 == second.len() {
        return is_one_insertion(first, second);
    }
    if second.len() + 1 == first.len() {
        return is_one_insertion(second, first);
    }
    false
}

fn is_one_insertion(shorter: &[char], longer: &[char]) -> bool {
    let diff = shorter
        .iter()
        .zip(longer)
        .position(|(left, right)| left != right)
        .unwrap_or(shorter.len());
    shorter[diff..] == longer[diff + 1..]
}
