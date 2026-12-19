// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Capitalization, TextAction, TextHints, TextPurpose};

#[derive(Clone, Copy, Debug)]
pub struct EditorCodes {
    pub input_type: InputTypeCodes,
    pub ime_options: ImeOptionCodes,
}

#[derive(Clone, Copy, Debug)]
pub struct InputTypeCodes {
    pub class_mask: i32,
    pub variation_mask: i32,
    pub class_text: i32,
    pub class_number: i32,
    pub class_phone: i32,
    pub class_datetime: i32,
    pub text_email_address: i32,
    pub text_web_email_address: i32,
    pub text_uri: i32,
    pub text_cap_characters: i32,
    pub text_cap_words: i32,
    pub text_cap_sentences: i32,
    pub text_multi_line: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct ImeOptionCodes {
    pub action_mask: i32,
    pub no_enter_action: i32,
    pub actions: ActionCodes,
}

#[derive(Clone, Copy, Debug)]
pub struct ActionCodes {
    pub search: i32,
    pub done: i32,
    pub next: i32,
    pub go: i32,
    pub send: i32,
}

impl ActionCodes {
    #[must_use]
    pub const fn code_of(&self, action: TextAction) -> i32 {
        match action {
            TextAction::Search => self.search,
            TextAction::Done => self.done,
            TextAction::Next => self.next,
            TextAction::Go => self.go,
            TextAction::Send => self.send,
        }
    }

    fn action_of(&self, code: i32) -> Option<TextAction> {
        [
            TextAction::Search,
            TextAction::Done,
            TextAction::Next,
            TextAction::Go,
            TextAction::Send,
        ]
        .into_iter()
        .find(|action| self.code_of(*action) == code)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EditorHints {
    pub hints: TextHints,
    pub multiline: bool,
}

impl EditorHints {
    #[must_use]
    pub fn of(codes: &EditorCodes, input_type: i32, ime_options: i32) -> Self {
        let types = &codes.input_type;
        let class = input_type & types.class_mask;
        let variation = input_type & types.variation_mask;
        let text = class == types.class_text;
        let flagged = |flag: i32| text && input_type & flag != 0;
        let purpose = if [types.class_number, types.class_datetime].contains(&class) {
            TextPurpose::Number
        } else if class == types.class_phone {
            TextPurpose::Phone
        } else if text
            && [types.text_email_address, types.text_web_email_address].contains(&variation)
        {
            TextPurpose::Email
        } else if text && variation == types.text_uri {
            TextPurpose::Url
        } else {
            TextPurpose::Text
        };
        let capitalization = if flagged(types.text_cap_characters) {
            Capitalization::Characters
        } else if flagged(types.text_cap_words) {
            Capitalization::Words
        } else if flagged(types.text_cap_sentences) {
            Capitalization::Sentences
        } else {
            Capitalization::None
        };
        Self {
            hints: TextHints {
                action: editor_action(&codes.ime_options, ime_options),
                purpose,
                capitalization,
            },
            multiline: flagged(types.text_multi_line),
        }
    }
}

#[must_use]
pub fn editor_action(codes: &ImeOptionCodes, ime_options: i32) -> Option<TextAction> {
    if ime_options & codes.no_enter_action != 0 {
        return None;
    }
    codes.actions.action_of(ime_options & codes.action_mask)
}
