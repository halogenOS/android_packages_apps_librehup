// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::borrow::Cow;

use crate::search::{MatchRank, SearchQuery, matching, within_damerau_levenshtein_one};

fn chars(text: &str) -> Vec<char> {
    text.chars().collect()
}

fn rank(label: &str, typed: &str) -> Option<MatchRank> {
    SearchQuery::new(typed).and_then(|query| query.rank(label))
}

#[test]
fn eszett_folds_to_double_s_for_exact_and_prefix_matches() {
    assert_eq!(rank("Straße", "strasse"), Some(MatchRank::Exact));
    assert_eq!(rank("Straße", "strass"), Some(MatchRank::Prefix));
}

#[test]
fn damerau_levenshtein_one_verifies_every_edit_kind() {
    for close in ["podcasts", "podcats", "podacsts", "podcassts", "podcastx"] {
        assert!(
            within_damerau_levenshtein_one(&chars(close), &chars("podcasts")),
            "{close}"
        );
    }
    for far in ["pdcsts", "podxastz"] {
        assert!(
            !within_damerau_levenshtein_one(&chars(far), &chars("podcasts")),
            "{far}"
        );
    }
    assert_eq!(rank("Podcasts", "podcats"), Some(MatchRank::Fuzzy));
}

#[test]
fn an_entry_matches_as_well_as_its_best_label_and_ties_keep_their_order() {
    let entries = [
        ("German", "QWERTZ · DE"),
        ("English", "QWERTY · US"),
        ("French", "AZERTY · FR"),
        ("Swiss German", "QWERTZ · CH"),
    ];
    let labels = |(name, status): &(&'static str, &'static str)| {
        vec![Cow::Borrowed(*name), Cow::Borrowed(*status)]
    };
    let found = matching(&entries, "qwertz", labels);
    assert_eq!(
        found.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
        ["German", "Swiss German", "English"],
        "the status of both QWERTZ layouts starts with the query, and QWERTY is one letter off"
    );
    let by_name = matching(&entries, "german", labels);
    assert_eq!(
        by_name.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
        ["German", "Swiss German"]
    );
}

#[test]
fn a_query_of_only_blanks_keeps_every_entry_in_order() {
    let entries = ["b", "a"];
    let labels = |entry: &&'static str| vec![Cow::Borrowed(*entry)];
    assert_eq!(matching(&entries, "  \t ", labels), [&"b", &"a"]);
}
