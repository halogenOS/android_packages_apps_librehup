// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::TryFromIntError;

use jni::objects::{JObject, JString};
use jni::refs::Reference;
use jni::{Env, bind_java_type};
use lavashell_core::prelude::{
    Capitalization, FieldPresses, FieldText, Key, SurroundingText, TextAction, TextHints,
    TextPurpose,
};
use librehup_aosp_host::{NotRegistered, load_app_class};
use librehup_hosted_windows::{FieldEdit, FieldId, ShownField, UnhostedEdit};

use crate::aosp::constants;

bind_java_type! {
    FieldTextParcel => org.halogenos.librehup.projected.contract.FieldTextParcel,
    fields {
        kind { sig = jbyte, get = kind },
        unsent { sig = jbyte, get = unsent },
        before_cursor { sig = JString, get = before_cursor },
    },
}

bind_java_type! {
    TextFieldParcel => org.halogenos.librehup.projected.contract.TextFieldParcel,
    type_map = {
        FieldTextParcel => org.halogenos.librehup.projected.contract.FieldTextParcel,
    },
    fields {
        session { sig = jlong, get = session },
        presses { sig = jlong, get = presses },
        hidden { sig = jboolean, get = hidden },
        action { sig = jbyte, get = action },
        purpose { sig = jbyte, get = purpose },
        capitalization { sig = jbyte, get = capitalization },
        multiline { sig = jboolean, get = multiline },
        text { sig = FieldTextParcel, get = text },
    },
}

bind_java_type! {
    pub(crate) TextEditParcel => org.halogenos.librehup.projected.contract.TextEditParcel,
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &TextEditParcel::class_name())
        },
    },
    constructors {
        fn new(),
    },
    fields {
        kind: jbyte,
        commit: JString,
        key: jbyte,
        action: jbyte,
    },
}

pub(crate) fn read_text_field(
    env: &mut Env<'_>,
    field: &JObject<'_>,
) -> Result<Option<ShownField>, TextFieldError> {
    if field.is_null() {
        return Ok(None);
    }
    let field = env.as_cast::<TextFieldParcel>(field)?;
    if field.hidden(env)? {
        return Ok(None);
    }
    let presses = u64::try_from(field.presses(env)?).map_err(TextFieldError::Presses)?;
    let text = field.text(env)?;
    Ok(Some(ShownField {
        id: FieldId::new(field.session(env)?),
        presses: FieldPresses(presses),
        hints: TextHints {
            action: text_action(field.action(env)?),
            purpose: text_purpose(field.purpose(env)?),
            capitalization: capitalization(field.capitalization(env)?),
        },
        multiline: field.multiline(env)?,
        text: field_text(env, &text)?,
    }))
}

fn field_text(env: &mut Env<'_>, text: &FieldTextParcel<'_>) -> jni::errors::Result<FieldText> {
    if text.is_null() {
        return Ok(FieldText::Unknown);
    }
    if text.kind(env)? != constants::FIELD_TEXT_BEFORE_CURSOR {
        return Ok(match text.unsent(env)? {
            constants::UNSENT_PROTECTED => FieldText::Protected,
            _ => FieldText::Unknown,
        });
    }
    let before_cursor: JString<'_> = text.before_cursor(env)?;
    if before_cursor.is_null() {
        return Ok(FieldText::Unknown);
    }
    let before_cursor = before_cursor.try_to_string(env)?;
    Ok(FieldText::Surrounding(SurroundingText::at_end(
        &before_cursor,
    )))
}

const fn text_action(code: i8) -> Option<TextAction> {
    match code {
        constants::TEXT_ACTION_SEARCH => Some(TextAction::Search),
        constants::TEXT_ACTION_DONE => Some(TextAction::Done),
        constants::TEXT_ACTION_NEXT => Some(TextAction::Next),
        constants::TEXT_ACTION_GO => Some(TextAction::Go),
        constants::TEXT_ACTION_SEND => Some(TextAction::Send),
        _ => None,
    }
}

const fn text_action_code(action: TextAction) -> i8 {
    match action {
        TextAction::Search => constants::TEXT_ACTION_SEARCH,
        TextAction::Done => constants::TEXT_ACTION_DONE,
        TextAction::Next => constants::TEXT_ACTION_NEXT,
        TextAction::Go => constants::TEXT_ACTION_GO,
        TextAction::Send => constants::TEXT_ACTION_SEND,
    }
}

const fn text_purpose(code: i8) -> TextPurpose {
    match code {
        constants::PURPOSE_NUMBER => TextPurpose::Number,
        constants::PURPOSE_PHONE => TextPurpose::Phone,
        constants::PURPOSE_EMAIL => TextPurpose::Email,
        constants::PURPOSE_URL => TextPurpose::Url,
        _ => TextPurpose::Text,
    }
}

const fn capitalization(code: i8) -> Capitalization {
    match code {
        constants::CAPITALIZE_SENTENCES => Capitalization::Sentences,
        constants::CAPITALIZE_WORDS => Capitalization::Words,
        constants::CAPITALIZE_CHARACTERS => Capitalization::Characters,
        _ => Capitalization::None,
    }
}

pub(crate) enum ContractEdit {
    Commit(String),
    Key(i8),
    Action(i8),
}

impl ContractEdit {
    pub(crate) fn of(edit: FieldEdit) -> Result<Option<Self>, UnhostedEdit> {
        Ok(Some(match edit {
            FieldEdit::Commit(text) => Self::Commit(text),
            FieldEdit::Key(Key::Enter) => Self::Key(constants::TEXT_KEY_ENTER),
            FieldEdit::Key(Key::Backspace) => Self::Key(constants::TEXT_KEY_BACKSPACE),
            FieldEdit::Key(_) => return Err(UnhostedEdit::Key),
            FieldEdit::Action(action) => Self::Action(text_action_code(action)),
            FieldEdit::Hide => return Ok(None),
        }))
    }

    pub(crate) fn to_parcel<'local>(
        &self,
        env: &mut Env<'local>,
    ) -> jni::errors::Result<TextEditParcel<'local>> {
        let parcel = TextEditParcel::new(env)?;
        match self {
            Self::Commit(text) => {
                parcel.set_kind(env, constants::TEXT_EDIT_COMMIT)?;
                let text = env.new_string(text)?;
                parcel.set_commit(env, &text)?;
            }
            Self::Key(key) => {
                parcel.set_kind(env, constants::TEXT_EDIT_KEY)?;
                parcel.set_key(env, *key)?;
            }
            Self::Action(action) => {
                parcel.set_kind(env, constants::TEXT_EDIT_ACTION)?;
                parcel.set_action(env, *action)?;
            }
        }
        Ok(parcel)
    }
}

#[derive(Debug)]
pub(crate) enum TextFieldError {
    Presses(TryFromIntError),
    Java(jni::errors::Error),
    Mailbox(NotRegistered),
}

impl From<jni::errors::Error> for TextFieldError {
    fn from(error: jni::errors::Error) -> Self {
        Self::Java(error)
    }
}

impl Display for TextFieldError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Presses(_) => {
                "a hosted app reported a text field with a negative count of presses"
            }
            Self::Java(_) => "cannot read the text field that a hosted app reported",
            Self::Mailbox(_) => "nothing follows the text fields of the hosted apps",
        })
    }
}

impl StdError for TextFieldError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Presses(error) => Some(error),
            Self::Java(error) => Some(error),
            Self::Mailbox(error) => Some(error),
        }
    }
}
