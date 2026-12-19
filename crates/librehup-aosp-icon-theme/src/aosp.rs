// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use jni::objects::{IntoAuto, JObject};
use jni::{Env, JValue, jni_sig, jni_str};
use librehup_settings_core::ThemedIconsReport;

const ANSWER_COLUMN: &str = "boolean_value";

/// # Errors
/// Returns the failed query or read of its answer, after which the earlier report still holds.
pub fn read_launcher_themed_icons(
    env: &mut Env<'_>,
    context: &JObject<'_>,
    provider: &JObject<'_>,
) -> Result<ThemedIconsReport, ThemedIconsError> {
    if provider.is_null() {
        return Ok(ThemedIconsReport::NoAnswer);
    }
    let resolver = env
        .call_method(
            context,
            jni_str!("getContentResolver"),
            jni_sig!("()Landroid/content/ContentResolver;"),
            &[],
        )
        .and_then(jni::JValueOwned::l)
        .map_err(|error| ThemedIconsError::Resolver(caught(env, error)))?
        .auto();
    let queried = env.call_method(
        &resolver,
        jni_str!("query"),
        jni_sig!(
            "(Landroid/net/Uri;[Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;Ljava/lang/String;)Landroid/database/Cursor;"
        ),
        &[
            JValue::Object(provider),
            JValue::Object(&JObject::null()),
            JValue::Object(&JObject::null()),
            JValue::Object(&JObject::null()),
            JValue::Object(&JObject::null()),
        ],
    );
    let cursor = match queried.and_then(jni::JValueOwned::l) {
        Ok(cursor) => cursor.auto(),
        Err(error) => return refusal_as_no_answer(env, error),
    };
    if cursor.is_null() {
        return Ok(ThemedIconsReport::NoAnswer);
    }
    let answer = read_answer(env, &cursor);
    let closed = env
        .call_method(&cursor, jni_str!("close"), jni_sig!("()V"), &[])
        .and_then(jni::JValueOwned::v)
        .map_err(|error| ThemedIconsError::Close(caught(env, error)));
    let themed = answer?;
    closed?;
    Ok(ThemedIconsReport::Launcher { themed })
}

fn refusal_as_no_answer(
    env: &mut Env<'_>,
    error: jni::errors::Error,
) -> Result<ThemedIconsReport, ThemedIconsError> {
    let caught = caught(env, error);
    if let jni::errors::Error::CaughtJavaException { exception, .. } = &caught {
        let refused = env
            .is_instance_of(exception.as_obj(), jni_str!("java/lang/SecurityException"))
            .map_err(ThemedIconsError::ClassifyQueryFailure)?;
        if refused {
            return Ok(ThemedIconsReport::NoAnswer);
        }
    }
    Err(ThemedIconsError::Query(caught))
}

fn read_answer(env: &mut Env<'_>, cursor: &JObject<'_>) -> Result<bool, ThemedIconsError> {
    let has_row = env
        .call_method(cursor, jni_str!("moveToFirst"), jni_sig!("()Z"), &[])
        .and_then(jni::JValueOwned::z)
        .map_err(|error| ThemedIconsError::ReadAnswer(caught(env, error)))?;
    if !has_row {
        return Err(ThemedIconsError::EmptyAnswer);
    }
    let column_name = JObject::from(
        env.new_string(ANSWER_COLUMN)
            .map_err(ThemedIconsError::ReadAnswer)?,
    )
    .auto();
    let column = env
        .call_method(
            cursor,
            jni_str!("getColumnIndexOrThrow"),
            jni_sig!("(Ljava/lang/String;)I"),
            &[JValue::Object(&column_name)],
        )
        .and_then(jni::JValueOwned::i)
        .map_err(|error| ThemedIconsError::ReadAnswer(caught(env, error)))?;
    let value = env
        .call_method(
            cursor,
            jni_str!("getInt"),
            jni_sig!("(I)I"),
            &[JValue::Int(column)],
        )
        .and_then(jni::JValueOwned::i)
        .map_err(|error| ThemedIconsError::ReadAnswer(caught(env, error)))?;
    Ok(value == 1)
}

fn caught(env: &Env<'_>, error: jni::errors::Error) -> jni::errors::Error {
    match error {
        jni::errors::Error::JavaException => env.exception_catch().err().unwrap_or(error),
        error => error,
    }
}

#[derive(Debug)]
pub enum ThemedIconsError {
    Resolver(jni::errors::Error),
    Query(jni::errors::Error),
    ClassifyQueryFailure(jni::errors::Error),
    EmptyAnswer,
    ReadAnswer(jni::errors::Error),
    Close(jni::errors::Error),
}

impl Display for ThemedIconsError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Resolver(_) => "cannot reach the content providers of the system",
            Self::Query(_) => "the home app failed to tell whether it themes app icons",
            Self::ClassifyQueryFailure(_) => {
                "cannot tell whether the home app refused to say if it themes app icons"
            }
            Self::EmptyAnswer => {
                "the home app answered without telling whether it themes app icons"
            }
            Self::ReadAnswer(_) => "cannot read whether the home app themes app icons",
            Self::Close(_) => "cannot close the answer of the home app about themed app icons",
        })
    }
}

impl StdError for ThemedIconsError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Resolver(error)
            | Self::Query(error)
            | Self::ClassifyQueryFailure(error)
            | Self::ReadAnswer(error)
            | Self::Close(error) => Some(error),
            Self::EmptyAnswer => None,
        }
    }
}
