// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_language::Language;

use crate::words::{SentenceValues, Words};

#[test]
fn a_single_value_named_like_a_local_of_the_generated_code_fills_its_place() {
    let words = Words::of(Language::En);

    assert_eq!(words.word_count.with(3), "3 words");
    assert_eq!(words.value_count.with(4), "4 values");
}

#[test]
fn several_values_named_like_locals_and_parts_of_the_generated_code_fill_their_places() {
    let values = SentenceValues {
        part: &"part",
        text: &"text",
        value: &"value",
    };

    assert_eq!(
        Words::of(Language::En).sentence.with(values),
        "part, text and value"
    );
    assert_eq!(
        Words::of(Language::De).sentence.with(values),
        "value, text und part"
    );
}
