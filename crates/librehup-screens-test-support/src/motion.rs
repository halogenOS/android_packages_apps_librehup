// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::Rect;

#[must_use]
pub fn distance(from: Rect, to: Rect) -> f64 {
    let changes = [
        to.x - from.x,
        to.y - from.y,
        to.width - from.width,
        to.height - from.height,
    ];
    (changes.into_iter()).fold(0.0, |largest, change| change.get().abs().max(largest))
}

/// # Panics
/// Panics, naming `case`, when nothing moves, a frame covers half of the way or more, or `path`
/// does not end at `to`.
#[track_caller]
pub fn assert_glides(path: &[Rect], from: Rect, to: Rect, case: &str) {
    let way = distance(from, to);
    assert!(way > 0.0, "{case}: nothing moves");
    let steps = std::iter::once(from).chain(path.iter().copied());
    let largest = (steps.zip(path)).map(|(before, &after)| distance(before, after));
    assert!(largest.fold(0.0, f64::max) < way / 2.0, "{case}: {path:?}");
    assert_eq!(path.last(), Some(&to), "{case}");
}
