// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::sync::Arc;

use lavashell_core::prelude::{FieldText, SurroundingText};

#[must_use]
pub fn surrounding_text(
    text: Option<Arc<str>>,
    selection_start: i32,
    selection_end: i32,
) -> FieldText {
    let Some(text) = text else {
        return FieldText::Unknown;
    };
    let offset = |units: i32| {
        usize::try_from(units)
            .ok()
            .and_then(|units| byte_at(&text, units))
    };
    let (Some(anchor), Some(cursor)) = (offset(selection_start), offset(selection_end)) else {
        return FieldText::Unknown;
    };
    SurroundingText::new(text, cursor, anchor).map_or(FieldText::Unknown, FieldText::Surrounding)
}

pub(crate) fn byte_at(text: &str, units: usize) -> Option<usize> {
    let mut counted = 0;
    for (byte, character) in text.char_indices() {
        if counted == units {
            return Some(byte);
        }
        counted += character.len_utf16();
    }
    (counted == units).then_some(text.len())
}
