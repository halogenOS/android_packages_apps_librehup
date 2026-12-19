// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use jni::objects::{IntoAuto, JObject};
use jni::{Env, bind_java_type};
use librehup_media_core::{Cover, CoverId, CoverImage};
use librehup_media_sessions::SessionMetadata;

use crate::aosp::picture::{Bitmap, read_picture};
use crate::aosp::{catching, constants};

static LAST_COVER: AtomicI64 = AtomicI64::new(0);

bind_java_type! {
    MediaMetadata => android.media.MediaMetadata,
    type_map = {
        Bitmap => android.graphics.Bitmap,
    },
    methods {
        fn get_string(key: JString) -> JString,
        fn get_long(key: JString) -> jlong,
        fn get_bitmap(key: JString) -> Bitmap,
    },
}

pub(crate) fn read_metadata(
    env: &mut Env<'_>,
    metadata: &JObject<'_>,
) -> jni::errors::Result<Option<SessionMetadata>> {
    if metadata.is_null() {
        return Ok(None);
    }
    let metadata = env.as_cast::<MediaMetadata>(metadata)?;
    let title = match text(env, &metadata, constants::METADATA_KEY_DISPLAY_TITLE)? {
        Some(title) => Some(title),
        None => text(env, &metadata, constants::METADATA_KEY_TITLE)?,
    };
    Ok(Some(SessionMetadata {
        title,
        artist: text(env, &metadata, constants::METADATA_KEY_ARTIST)?,
        album: text(env, &metadata, constants::METADATA_KEY_ALBUM)?,
        cover: cover(env, &metadata)?,
        duration: duration(env, &metadata)?,
    }))
}

fn text(
    env: &mut Env<'_>,
    metadata: &MediaMetadata<'_>,
    key: &str,
) -> jni::errors::Result<Option<String>> {
    let key = env.new_string(key)?.auto();
    let value = catching(env, |env| metadata.get_string(env, &key))?.auto();
    if value.is_null() {
        return Ok(None);
    }
    let value = value.try_to_string(env)?;
    Ok(Some(value).filter(|value| !value.is_empty()))
}

fn duration(
    env: &mut Env<'_>,
    metadata: &MediaMetadata<'_>,
) -> jni::errors::Result<Option<Duration>> {
    let key = env.new_string(constants::METADATA_KEY_DURATION)?.auto();
    let millis = catching(env, |env| metadata.get_long(env, &key))?;
    Ok(u64::try_from(millis)
        .ok()
        .filter(|millis| *millis > 0)
        .map(Duration::from_millis))
}

fn cover(env: &mut Env<'_>, metadata: &MediaMetadata<'_>) -> jni::errors::Result<Option<Cover>> {
    for key in [
        constants::METADATA_KEY_ALBUM_ART,
        constants::METADATA_KEY_ART,
        constants::METADATA_KEY_DISPLAY_ICON,
    ] {
        let key = env.new_string(key)?.auto();
        let bitmap = catching(env, |env| metadata.get_bitmap(env, &key))?.auto();
        if !bitmap.is_null() {
            return Ok(read_picture(env, &bitmap)?.map(|picture| Cover {
                id: CoverId::new(LAST_COVER.fetch_add(1, Ordering::Relaxed)),
                image: CoverImage::Picture(picture),
            }));
        }
    }
    Ok(None)
}
