// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use jni::objects::IntoAuto;
use jni::sys::jint;
use jni::{Env, bind_java_type};
use librehup_media_core::Picture;
use librehup_ndk_image::LARGEST_PICTURE_SIDE;

use crate::aosp::catching;

const PNG_QUALITY: jint = 100;

bind_java_type! {
    CompressFormat => "android.graphics.Bitmap$CompressFormat",
    fields {
        static png {
            sig = "android.graphics.Bitmap$CompressFormat",
            name = "PNG",
            non_null = true,
            get = png,
        },
    },
}

bind_java_type! {
    OutputStream => java.io.OutputStream,
}

bind_java_type! {
    ByteArrayOutputStream => java.io.ByteArrayOutputStream,
    constructors {
        fn new(),
    },
    methods {
        fn to_byte_array() -> jbyte[],
    },
}

bind_java_type! {
    pub(crate) Bitmap => android.graphics.Bitmap,
    type_map = {
        CompressFormat => "android.graphics.Bitmap$CompressFormat",
        OutputStream => java.io.OutputStream,
    },
    methods {
        fn get_width() -> jint,
        fn get_height() -> jint,
        fn compress(format: CompressFormat, quality: jint, stream: OutputStream) -> jboolean,
        static non_null fn create_scaled_bitmap(
            source: android.graphics.Bitmap,
            width: jint,
            height: jint,
            filter: jboolean,
        ) -> android.graphics.Bitmap,
    },
}

pub(crate) fn read_picture(
    env: &mut Env<'_>,
    bitmap: &Bitmap<'_>,
) -> jni::errors::Result<Option<Picture>> {
    catching(env, |env| {
        let (Some(width), Some(height)) =
            (side(bitmap.get_width(env)?), side(bitmap.get_height(env)?))
        else {
            return Ok(None);
        };
        let Some((fitted_width, fitted_height)) = fitted(width, height) else {
            return Ok(None);
        };
        let scaled;
        let encoded_bitmap = if (fitted_width, fitted_height) == (width, height) {
            bitmap
        } else {
            let (Ok(scaled_width), Ok(scaled_height)) = (
                jint::try_from(fitted_width.get()),
                jint::try_from(fitted_height.get()),
            ) else {
                return Ok(None);
            };
            scaled = Bitmap::create_scaled_bitmap(env, bitmap, scaled_width, scaled_height, true)?
                .auto();
            &*scaled
        };
        let stream = ByteArrayOutputStream::new(env)?.auto();
        let format = CompressFormat::png(env)?.auto();
        let written = encoded_bitmap.compress(
            env,
            &format,
            PNG_QUALITY,
            &env.as_cast::<OutputStream>(&stream)?,
        )?;
        if !written {
            return Ok(None);
        }
        let encoded = stream.to_byte_array(env)?.auto();
        let encoded = env.convert_byte_array(&encoded)?;
        Ok(Some(Picture::new(encoded, fitted_width, fitted_height)))
    })
}

fn side(pixels: jint) -> Option<NonZeroU32> {
    u32::try_from(pixels).ok().and_then(NonZeroU32::new)
}

fn fitted(width: NonZeroU32, height: NonZeroU32) -> Option<(NonZeroU32, NonZeroU32)> {
    let longer = width.max(height);
    if longer <= LARGEST_PICTURE_SIDE {
        return Some((width, height));
    }
    let within = |side: NonZeroU32| {
        let fitted =
            u64::from(side.get()) * u64::from(LARGEST_PICTURE_SIDE.get()) / u64::from(longer.get());
        u32::try_from(fitted.max(1)).ok().and_then(NonZeroU32::new)
    };
    Some((within(width)?, within(height)?))
}
