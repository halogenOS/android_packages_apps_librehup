// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::input_method::PreeditError;
use lavashell_core::prelude::{Key, Preedit, TextAction, TextCommand};

use crate::{FieldEdit, FieldRequest, UnhostedEdit};

fn edit_of(command: TextCommand) -> Result<FieldEdit, UnhostedEdit> {
    FieldEdit::of(FieldRequest::Edit(command))
}

#[test]
fn typed_text_and_characters_reach_the_field_as_text() {
    assert_eq!(
        edit_of(TextCommand::Commit("ä😀".to_owned())),
        Ok(FieldEdit::Commit("ä😀".to_owned()))
    );
    assert_eq!(
        edit_of(TextCommand::Key(Key::Character('ß'))),
        Ok(FieldEdit::Commit("ß".to_owned()))
    );
}

#[test]
fn a_deletion_reaches_the_field_as_the_key_that_deletes_and_other_keys_stay_keys() {
    assert_eq!(
        edit_of(TextCommand::DeleteBackward),
        Ok(FieldEdit::Key(Key::Backspace))
    );
    for key in [Key::Enter, Key::Tab, Key::Left, Key::F12] {
        assert_eq!(edit_of(TextCommand::Key(key)), Ok(FieldEdit::Key(key)));
    }
}

#[test]
fn an_action_and_hiding_reach_the_field_unchanged() {
    assert_eq!(
        edit_of(TextCommand::Action(TextAction::Search)),
        Ok(FieldEdit::Action(TextAction::Search))
    );
    assert_eq!(FieldEdit::of(FieldRequest::Hide), Ok(FieldEdit::Hide));
}

#[test]
fn edits_that_count_utf8_bytes_or_compose_text_are_refused_by_their_kind()
-> Result<(), PreeditError> {
    assert_eq!(
        edit_of(TextCommand::DeleteSurrounding {
            before: 1,
            after: 2
        }),
        Err(UnhostedEdit::DeleteSurrounding)
    );
    let composing = Preedit::new("word".to_owned(), None)?;
    assert_eq!(
        edit_of(TextCommand::SetPreedit(Some(composing))),
        Err(UnhostedEdit::Preedit)
    );
    Ok(())
}
