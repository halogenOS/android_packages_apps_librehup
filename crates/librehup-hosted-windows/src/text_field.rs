// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::fmt::{self, Display, Formatter};

use lavashell_core::prelude::{FieldPresses, FieldText, Key, TextAction, TextCommand, TextHints};

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct FieldId(i64);

impl FieldId {
    #[must_use]
    pub const fn new(token: i64) -> Self {
        Self(token)
    }

    #[must_use]
    pub const fn get(self) -> i64 {
        self.0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShownField {
    pub id: FieldId,
    pub presses: FieldPresses,
    pub hints: TextHints,
    pub multiline: bool,
    pub text: FieldText,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FieldRequest {
    Edit(TextCommand),
    Hide,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FieldEdit {
    Commit(String),
    Key(Key),
    Action(TextAction),
    Hide,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnhostedEdit {
    DeleteSurrounding,
    Selection,
    Preedit,
    Key,
}

impl FieldEdit {
    /// # Errors
    /// Returns the kind of an edit that counts the text of the field in UTF-8 bytes, which the
    /// editor of a hosted window counts in UTF-16 code units instead, or that composes text.
    pub fn of(request: FieldRequest) -> Result<Self, UnhostedEdit> {
        let command = match request {
            FieldRequest::Hide => return Ok(Self::Hide),
            FieldRequest::Edit(command) => command,
        };
        match command {
            TextCommand::Commit(text) => Ok(Self::Commit(text)),
            TextCommand::DeleteBackward => Ok(Self::Key(Key::Backspace)),
            TextCommand::Key(Key::Character(character)) => Ok(Self::Commit(character.into())),
            TextCommand::Key(key) => Ok(Self::Key(key)),
            TextCommand::Action(action) => Ok(Self::Action(action)),
            TextCommand::DeleteSurrounding { .. } => Err(UnhostedEdit::DeleteSurrounding),
            TextCommand::SetSelection { .. } => Err(UnhostedEdit::Selection),
            TextCommand::SetPreedit(_) => Err(UnhostedEdit::Preedit),
        }
    }
}

impl Display for UnhostedEdit {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str("hosted text fields do not support this keyboard edit")
    }
}
