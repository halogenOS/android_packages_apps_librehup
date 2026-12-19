// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::sync::Arc;

use lavashell_core::prelude::{
    Capitalization, FieldText, SurroundingText, TextAction, TextHints, TextPurpose,
};

use crate::surrounding_text::byte_at;
use crate::{
    ActionCodes, EditorCodes, EditorHints, ImeOptionCodes, InputTypeCodes, editor_action,
    surrounding_text,
};

const AOSP: EditorCodes = EditorCodes {
    input_type: InputTypeCodes {
        class_mask: 0x0f,
        variation_mask: 0xff0,
        class_text: 1,
        class_number: 2,
        class_phone: 3,
        class_datetime: 4,
        text_email_address: 0x20,
        text_web_email_address: 0xd0,
        text_uri: 0x10,
        text_cap_characters: 0x1000,
        text_cap_words: 0x2000,
        text_cap_sentences: 0x4000,
        text_multi_line: 0x2_0000,
    },
    ime_options: ImeOptionCodes {
        action_mask: 0xff,
        no_enter_action: 0x4000_0000,
        actions: ActionCodes {
            search: 3,
            done: 6,
            next: 5,
            go: 2,
            send: 4,
        },
    },
};

const TEXT: i32 = 1;
const NUMBER: i32 = 2;
const IME_ACTION_PREVIOUS: i32 = 7;

fn hints_of(input_type: i32, ime_options: i32) -> EditorHints {
    EditorHints::of(&AOSP, input_type, ime_options)
}

#[test]
fn the_class_and_the_variation_of_the_input_type_decide_the_purpose() {
    let purposes = [
        (TEXT, TextPurpose::Text),
        (NUMBER, TextPurpose::Number),
        (3, TextPurpose::Phone),
        (4, TextPurpose::Number),
        (TEXT | 0x20, TextPurpose::Email),
        (TEXT | 0xd0, TextPurpose::Email),
        (TEXT | 0x10, TextPurpose::Url),
    ];
    for (input_type, purpose) in purposes {
        assert_eq!(
            hints_of(input_type, 0).hints.purpose,
            purpose,
            "{input_type:#x}"
        );
    }
}

#[test]
fn a_variation_of_another_class_with_the_same_bits_keeps_the_purpose_of_its_class() {
    let number_password = NUMBER | 0x10;

    assert_eq!(
        hints_of(number_password, 0).hints.purpose,
        TextPurpose::Number
    );
}

#[test]
fn the_strongest_capitalization_flag_of_a_text_field_wins() {
    let capitalizations = [
        (TEXT, Capitalization::None),
        (TEXT | 0x4000, Capitalization::Sentences),
        (TEXT | 0x4000 | 0x2000, Capitalization::Words),
        (TEXT | 0x4000 | 0x2000 | 0x1000, Capitalization::Characters),
    ];
    for (input_type, capitalization) in capitalizations {
        assert_eq!(
            hints_of(input_type, 0).hints.capitalization,
            capitalization,
            "{input_type:#x}"
        );
    }
}

#[test]
fn flags_of_text_mean_nothing_for_another_class() {
    let flagged = NUMBER | 0x1000 | 0x2_0000;

    assert_eq!(
        hints_of(flagged, 0),
        EditorHints {
            hints: TextHints {
                purpose: TextPurpose::Number,
                ..TextHints::default()
            },
            multiline: false,
        }
    );
    assert!(hints_of(TEXT | 0x2_0000, 0).multiline);
}

#[test]
fn the_ime_options_name_the_action_of_the_enter_key_unless_they_ask_for_none() {
    let codes = &AOSP.ime_options;
    let actions = [
        (TextAction::Search, 3),
        (TextAction::Done, 6),
        (TextAction::Next, 5),
        (TextAction::Go, 2),
        (TextAction::Send, 4),
    ];
    for (action, code) in actions {
        assert_eq!(editor_action(codes, code), Some(action));
        assert_eq!(
            editor_action(codes, code | 0x1000_0000),
            Some(action),
            "other flags stay"
        );
        assert_eq!(editor_action(codes, code | 0x4000_0000), None);
        assert_eq!(codes.actions.code_of(action), code);
    }
    assert_eq!(editor_action(codes, 0), None, "no action is set");
    assert_eq!(
        editor_action(codes, IME_ACTION_PREVIOUS),
        None,
        "the keyboard has no key for it"
    );
    assert_eq!(hints_of(TEXT, 3).hints.action, Some(TextAction::Search));
}

#[test]
fn utf16_units_count_one_for_a_character_of_the_basic_plane_and_two_for_an_astral_one() {
    let text = "aä€😀b";

    let offsets: Vec<Option<usize>> = (0..=7).map(|units| byte_at(text, units)).collect();

    assert_eq!(
        offsets,
        [
            Some(0),
            Some(1),
            Some(3),
            Some(6),
            None,
            Some(10),
            Some(11),
            None
        ],
        "unit 4 is inside the surrogate pair of 😀, unit 7 is past the end"
    );
}

#[test]
fn the_selection_in_utf16_units_becomes_the_surrounding_text_at_its_byte_offsets() {
    let text: Arc<str> = "😀 ok".into();

    let shown = surrounding_text(Some(Arc::clone(&text)), 2, 5);

    let expected = SurroundingText::new(text, 7, 4).map(FieldText::Surrounding);
    assert_eq!(Ok(shown), expected);
}

#[test]
fn a_missing_text_or_a_selection_that_is_negative_past_the_end_or_inside_a_character_is_unknown() {
    let text = || Some(Arc::<str>::from("😀"));

    assert_eq!(surrounding_text(None, 0, 0), FieldText::Unknown);
    assert_eq!(surrounding_text(text(), -1, 0), FieldText::Unknown);
    assert_eq!(surrounding_text(text(), 0, 3), FieldText::Unknown);
    assert_eq!(surrounding_text(text(), 1, 2), FieldText::Unknown);
}
