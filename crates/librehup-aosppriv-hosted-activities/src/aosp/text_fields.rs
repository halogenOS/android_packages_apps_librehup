// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::sync::Arc;

use jni::objects::JObject;
use jni::refs::Reference;
use jni::sys::jint;
use jni::{Env, EnvUnowned, bind_java_type};
use lavashell_core::prelude::{FieldPresses, FieldText};
use librehup_aosp_editor::{
    ActionCodes, EditorCodes, EditorHints, ImeOptionCodes, InputTypeCodes, surrounding_text,
};
use librehup_aosp_host::{
    AlreadyRegistered, EntryError, NotRegistered, Observer, boundary, load_app_class,
};
use librehup_hosted_windows::{FieldId, ShownField};

use crate::constants;

#[derive(Clone, Debug, PartialEq)]
pub struct FieldReport {
    pub(crate) display: jint,
    pub(crate) field: Option<ShownField>,
}

impl FieldReport {
    #[must_use]
    pub const fn display(&self) -> jint {
        self.display
    }

    #[must_use]
    pub const fn shows_field(&self) -> bool {
        self.field.is_some()
    }
}

static FIELDS: Observer<FieldReport> =
    Observer::new("the text fields that hosted activities show to the keyboard of the vehicle");

/// # Errors
/// Returns an error when an observer is already registered.
pub fn observe_fields(
    post: impl Fn(FieldReport) + Send + Sync + 'static,
) -> Result<(), AlreadyRegistered> {
    FIELDS.register(post)
}

bind_java_type! {
    EditorField => org.halogenos.librehup.EditorField,
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &EditorField::class_name())
        },
    },
    fields {
        token { sig = jlong, get = token },
        input_type { sig = jint, get = input_type },
        ime_options { sig = jint, get = ime_options },
        protected { sig = jboolean, get = protected },
        text { sig = JString, get = text },
        selection_start { sig = jint, get = selection_start },
        selection_end { sig = jint, get = selection_end },
    },
}

// SAFETY: The JVM binds `external fun fieldShown(display: Int, field: EditorField)` of
// HostedInputMethod.kt only to an exported symbol with this JNI name, so the entry has no safe
// form. Its (JNIEnv, jobject, int, EditorField) -> void parameters were compared with that
// declaration by hand, and the safe JNI wrappers keep that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_HostedInputMethodNative_fieldShown")]
pub extern "system" fn field_shown(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    display: jint,
    field: JObject<'_>,
) {
    boundary(&mut env, |env| {
        let field = env.as_cast::<EditorField>(&field)?;
        let id = FieldId::new(field.token(env)?);
        let editor = EditorHints::of(
            &EDITOR_CODES,
            field.input_type(env)?,
            field.ime_options(env)?,
        );
        let text = if field.protected(env)? {
            FieldText::Protected
        } else {
            text_around_selection(env, &field)?
        };
        let field = ShownField {
            id,
            presses: FieldPresses::default(),
            hints: editor.hints,
            multiline: editor.multiline,
            text,
        };
        notify(FieldReport {
            display,
            field: Some(field),
        })
    });
}

// SAFETY: The JVM binds `external fun fieldHidden(display: Int)` of HostedInputMethod.kt only to
// an exported symbol with this JNI name, so the entry has no safe form. Its (JNIEnv, jobject,
// int) -> void parameters were compared with that declaration by hand, and the safe JNI wrappers
// keep that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_HostedInputMethodNative_fieldHidden")]
pub extern "system" fn field_hidden(mut env: EnvUnowned<'_>, _: JObject<'_>, display: jint) {
    boundary(&mut env, |_env| {
        notify(FieldReport {
            display,
            field: None,
        })
    });
}

fn notify(report: FieldReport) -> Result<(), EntryError<NotRegistered>> {
    FIELDS.notify(report).map_err(EntryError::Process)
}

fn text_around_selection(
    env: &mut Env<'_>,
    field: &EditorField<'_>,
) -> jni::errors::Result<FieldText> {
    let (selection_start, selection_end) = (field.selection_start(env)?, field.selection_end(env)?);
    let text = field.text(env)?;
    let text: Option<Arc<str>> = if text.is_null() {
        None
    } else {
        Some(text.try_to_string(env)?.into())
    };
    Ok(surrounding_text(text, selection_start, selection_end))
}

pub(crate) const EDITOR_CODES: EditorCodes = EditorCodes {
    input_type: InputTypeCodes {
        class_mask: constants::TYPE_MASK_CLASS,
        variation_mask: constants::TYPE_MASK_VARIATION,
        class_text: constants::TYPE_CLASS_TEXT,
        class_number: constants::TYPE_CLASS_NUMBER,
        class_phone: constants::TYPE_CLASS_PHONE,
        class_datetime: constants::TYPE_CLASS_DATETIME,
        text_email_address: constants::TYPE_TEXT_VARIATION_EMAIL_ADDRESS,
        text_web_email_address: constants::TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS,
        text_uri: constants::TYPE_TEXT_VARIATION_URI,
        text_cap_characters: constants::TYPE_TEXT_FLAG_CAP_CHARACTERS,
        text_cap_words: constants::TYPE_TEXT_FLAG_CAP_WORDS,
        text_cap_sentences: constants::TYPE_TEXT_FLAG_CAP_SENTENCES,
        text_multi_line: constants::TYPE_TEXT_FLAG_MULTI_LINE,
    },
    ime_options: ImeOptionCodes {
        action_mask: constants::IME_MASK_ACTION,
        no_enter_action: constants::IME_FLAG_NO_ENTER_ACTION,
        actions: ActionCodes {
            search: constants::IME_ACTION_SEARCH,
            done: constants::IME_ACTION_DONE,
            next: constants::IME_ACTION_NEXT,
            go: constants::IME_ACTION_GO,
            send: constants::IME_ACTION_SEND,
        },
    },
};
