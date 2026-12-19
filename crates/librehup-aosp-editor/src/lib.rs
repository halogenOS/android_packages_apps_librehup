// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod hints;
mod surrounding_text;
#[cfg(test)]
mod tests;

pub use hints::{
    ActionCodes, EditorCodes, EditorHints, ImeOptionCodes, InputTypeCodes, editor_action,
};
pub use surrounding_text::surrounding_text;
