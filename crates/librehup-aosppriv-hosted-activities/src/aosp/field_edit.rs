// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use jni::refs::Reference;
use jni::sys::{jint, jlong};
use jni::{Env, bind_java_type};
use lavashell_core::prelude::Key;
use librehup_aosp_host::load_app_class;
use librehup_hosted_windows::{FieldEdit, UnhostedEdit};

use crate::aosp::text_fields::EDITOR_CODES;
use crate::constants;

bind_java_type! {
    HostedInputMethod => org.halogenos.librehup.HostedInputMethod,
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &HostedInputMethod::class_name())
        },
    },
    methods {
        static fn commit_text(display: jint, field: jlong, text: JString),
        static fn press_key(display: jint, field: jlong, key_code: jint),
        static fn perform_editor_action(display: jint, field: jlong, action: jint),
        static fn hide(display: jint, field: jlong),
    },
}

pub(crate) enum EditorEdit {
    Commit(String),
    Key(jint),
    Action(jint),
    Hide,
}

impl EditorEdit {
    pub(crate) fn of(edit: FieldEdit) -> Result<Self, UnhostedEdit> {
        match edit {
            FieldEdit::Commit(text) => Ok(Self::Commit(text)),
            FieldEdit::Key(key) => key_code(key).map(Self::Key).ok_or(UnhostedEdit::Key),
            FieldEdit::Action(action) => Ok(Self::Action(
                EDITOR_CODES.ime_options.actions.code_of(action),
            )),
            FieldEdit::Hide => Ok(Self::Hide),
        }
    }

    pub(crate) fn send(
        self,
        env: &mut Env<'_>,
        display: jint,
        field: jlong,
    ) -> jni::errors::Result<()> {
        match self {
            Self::Commit(text) => {
                let text = env.new_string(text)?;
                HostedInputMethod::commit_text(env, display, field, &text)
            }
            Self::Key(code) => HostedInputMethod::press_key(env, display, field, code),
            Self::Action(action) => {
                HostedInputMethod::perform_editor_action(env, display, field, action)
            }
            Self::Hide => HostedInputMethod::hide(env, display, field),
        }
    }
}

const fn key_code(key: Key) -> Option<jint> {
    Some(match key {
        Key::Tab => constants::KEYCODE_TAB,
        Key::Enter => constants::KEYCODE_ENTER,
        Key::Space => constants::KEYCODE_SPACE,
        Key::Backspace => constants::KEYCODE_DEL,
        Key::Insert => constants::KEYCODE_INSERT,
        Key::Delete => constants::KEYCODE_FORWARD_DEL,
        Key::Escape => constants::KEYCODE_ESCAPE,
        Key::Menu => constants::KEYCODE_MENU,
        Key::Left => constants::KEYCODE_DPAD_LEFT,
        Key::Right => constants::KEYCODE_DPAD_RIGHT,
        Key::Up => constants::KEYCODE_DPAD_UP,
        Key::Down => constants::KEYCODE_DPAD_DOWN,
        Key::PageUp => constants::KEYCODE_PAGE_UP,
        Key::PageDown => constants::KEYCODE_PAGE_DOWN,
        Key::Home => constants::KEYCODE_MOVE_HOME,
        Key::End => constants::KEYCODE_MOVE_END,
        Key::F1 => constants::KEYCODE_F1,
        Key::F2 => constants::KEYCODE_F2,
        Key::F3 => constants::KEYCODE_F3,
        Key::F4 => constants::KEYCODE_F4,
        Key::F5 => constants::KEYCODE_F5,
        Key::F6 => constants::KEYCODE_F6,
        Key::F7 => constants::KEYCODE_F7,
        Key::F8 => constants::KEYCODE_F8,
        Key::F9 => constants::KEYCODE_F9,
        Key::F10 => constants::KEYCODE_F10,
        Key::F11 => constants::KEYCODE_F11,
        Key::F12 => constants::KEYCODE_F12,
        Key::Character(_) => return None,
    })
}
