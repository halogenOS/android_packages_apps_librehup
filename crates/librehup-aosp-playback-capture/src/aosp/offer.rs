// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use jni::strings::JNIStr;
use jni::{JValue, jni_sig, jni_str};
use librehup_aosp_host::{ApplicationError, load_app_class, with_application};
use librehup_aosp_permissions::{AskOnError, NoLongerAskedStore, Permission};

const OFFER_CLASS: &JNIStr = jni_str!("org.halogenos.librehup.CaptureOffer");

const CHANNEL_NAME: &str = "Sound in the vehicle";
const TITLE: &str = "The vehicle can play sound from other apps";
const CONSENT_TEXT: &str = "Tap to start playing sound in the vehicle. The phone asks 'Share your screen with librehup?' but sends only the sound.";
const APP_SETTINGS_TEXT: &str = "Tap to open the app settings for librehup. Allow microphone access there, because the phone no longer asks.";

/// # Errors
/// Returns a failed read of whether the device still asks for the microphone, an unavailable
/// application or a failed Java call.
pub fn post_offer<S: NoLongerAskedStore>(
    no_longer_asked: &mut S,
) -> Result<(), OfferError<S::Error>> {
    let microphone = BTreeSet::from([Permission::RecordAudio]);
    let refused_for_good = librehup_aosp_permissions::no_longer_asked(&microphone, no_longer_asked)
        .map_err(OfferError::Microphone)?;
    let text = if refused_for_good.is_empty() {
        CONSENT_TEXT
    } else {
        APP_SETTINGS_TEXT
    };
    with_application(|env, context| {
        let class = load_app_class(env, OFFER_CLASS)?;
        let channel_name = env.new_string(CHANNEL_NAME)?;
        let title = env.new_string(TITLE)?;
        let text = env.new_string(text)?;
        let _void = env.call_static_method(
            &class,
            jni_str!("post"),
            jni_sig!(
                "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V"
            ),
            &[
                JValue::Object(context),
                JValue::Object(&channel_name),
                JValue::Object(&title),
                JValue::Object(&text),
            ],
        )?;
        Ok(())
    })
    .map_err(OfferError::Post)
}

/// # Errors
/// Returns an unavailable application or a failed Java call.
pub fn remove_offer() -> Result<(), ApplicationError<jni::errors::Error>> {
    with_application(|env, context| {
        let class = load_app_class(env, OFFER_CLASS)?;
        let _void = env.call_static_method(
            &class,
            jni_str!("remove"),
            jni_sig!("(Landroid/content/Context;)V"),
            &[JValue::Object(context)],
        )?;
        Ok(())
    })
}

#[derive(Debug)]
pub enum OfferError<E> {
    Microphone(AskOnError<E>),
    Post(ApplicationError<jni::errors::Error>),
}

impl<E> Display for OfferError<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Microphone(_) => "cannot read whether the device still asks for the microphone",
            Self::Post(_) => "cannot show the offer to play sound in the vehicle",
        })
    }
}

impl<E: StdError + 'static> StdError for OfferError<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Microphone(error) => Some(error),
            Self::Post(error) => Some(error),
        }
    }
}
