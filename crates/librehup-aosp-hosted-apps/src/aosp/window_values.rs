// SPDX-License-Identifier: GPL-3.0-only
use std::num::TryFromIntError;

use icu_locale_core::LanguageIdentifier;
use jni::objects::JList;
use jni::refs::Reference;
use jni::{Env, bind_java_type};
use librehup_aosp_host::load_app_class;
use librehup_hosted_windows::{Appearance, LayoutDirection, WindowValues};
use librehup_shell_insets::{PixelCutout, PixelInsets};

use crate::aosp::constants;

bind_java_type! {
    pub(crate) WindowValuesParcel => org.halogenos.librehup.projected.contract.WindowValuesParcel,
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &WindowValuesParcel::class_name())
        },
    },
    constructors {
        fn new(),
    },
    fields {
        width: jint,
        height: jint,
        density_dpi: jint,
        inset_left: jint,
        inset_top: jint,
        inset_right: jint,
        inset_bottom: jint,
        stable_inset_left: jint,
        stable_inset_top: jint,
        stable_inset_right: jint,
        stable_inset_bottom: jint,
        cutouts: JList,
        stable_cutouts: JList,
        font_scale: jfloat,
        locale: JString,
        layout_direction: jbyte,
        night: jboolean,
        accent: jint,
        reduce_motion: jboolean,
        input_kind: jbyte,
        driving: jbyte,
    },
}

bind_java_type! {
    RectParcel => org.halogenos.librehup.projected.contract.RectParcel,
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &RectParcel::class_name())
        },
    },
    constructors {
        fn new(),
    },
    fields {
        left: jint,
        top: jint,
        right: jint,
        bottom: jint,
    },
}

bind_java_type! {
    RectList => java.util.ArrayList,
    constructors {
        fn new(),
    },
}

#[derive(Clone, Copy, Debug)]
struct EdgeCodes {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl TryFrom<PixelInsets> for EdgeCodes {
    type Error = TryFromIntError;

    fn try_from(insets: PixelInsets) -> Result<Self, Self::Error> {
        Ok(Self {
            left: i32::try_from(insets.left)?,
            top: i32::try_from(insets.top)?,
            right: i32::try_from(insets.right)?,
            bottom: i32::try_from(insets.bottom)?,
        })
    }
}

impl TryFrom<PixelCutout> for EdgeCodes {
    type Error = TryFromIntError;

    fn try_from(cutout: PixelCutout) -> Result<Self, Self::Error> {
        Ok(Self {
            left: i32::try_from(cutout.left)?,
            top: i32::try_from(cutout.top)?,
            right: i32::try_from(cutout.right)?,
            bottom: i32::try_from(cutout.bottom)?,
        })
    }
}

impl EdgeCodes {
    fn to_rect<'local>(self, env: &mut Env<'local>) -> jni::errors::Result<RectParcel<'local>> {
        let rect = RectParcel::new(env)?;
        rect.set_left(env, self.left)?;
        rect.set_top(env, self.top)?;
        rect.set_right(env, self.right)?;
        rect.set_bottom(env, self.bottom)?;
        Ok(rect)
    }
}

fn cutout_codes(cutouts: &[PixelCutout]) -> Result<Vec<EdgeCodes>, TryFromIntError> {
    cutouts
        .iter()
        .map(|cutout| EdgeCodes::try_from(*cutout))
        .collect()
}

fn rect_list<'local>(
    env: &mut Env<'local>,
    rects: &[EdgeCodes],
) -> jni::errors::Result<JList<'local>> {
    let list = RectList::new(env)?;
    let list = env.cast_local::<JList>(list)?;
    for rect in rects {
        let rect = rect.to_rect(env)?;
        let _lists_always_take_an_element = list.add(env, &rect)?;
    }
    Ok(list)
}

#[derive(Debug)]
pub(crate) struct ValueCodes {
    width: i32,
    height: i32,
    density_dpi: i32,
    insets: EdgeCodes,
    stable_insets: EdgeCodes,
    cutouts: Vec<EdgeCodes>,
    stable_cutouts: Vec<EdgeCodes>,
    font_scale: f32,
    locale: String,
    layout_direction: i8,
    night: bool,
    accent: i32,
    reduce_motion: bool,
}

impl TryFrom<&WindowValues> for ValueCodes {
    type Error = TryFromIntError;

    fn try_from(values: &WindowValues) -> Result<Self, Self::Error> {
        let screen = &values.screen;
        Ok(Self {
            width: i32::try_from(values.size.width)?,
            height: i32::try_from(values.size.height)?,
            density_dpi: i32::try_from(values.density_dpi.get())?,
            insets: EdgeCodes::try_from(values.insets.visible)?,
            stable_insets: EdgeCodes::try_from(values.insets.stable)?,
            cutouts: cutout_codes(&values.insets.cutouts)?,
            stable_cutouts: cutout_codes(&values.insets.stable_cutouts)?,
            font_scale: screen.font_scale,
            locale: (screen.locale.as_ref())
                .unwrap_or(&LanguageIdentifier::UNKNOWN)
                .to_string(),
            layout_direction: match screen.layout_direction {
                LayoutDirection::LeftToRight => constants::DIRECTION_LEFT_TO_RIGHT,
                LayoutDirection::RightToLeft => constants::DIRECTION_RIGHT_TO_LEFT,
            },
            night: screen.appearance == Appearance::Dark,
            accent: screen.accent.0.cast_signed(),
            reduce_motion: screen.reduce_motion,
        })
    }
}

impl ValueCodes {
    pub(crate) fn to_parcel<'local>(
        &self,
        env: &mut Env<'local>,
    ) -> jni::errors::Result<WindowValuesParcel<'local>> {
        let locale = env.new_string(&self.locale)?;
        let parcel = WindowValuesParcel::new(env)?;
        parcel.set_width(env, self.width)?;
        parcel.set_height(env, self.height)?;
        parcel.set_density_dpi(env, self.density_dpi)?;
        parcel.set_inset_left(env, self.insets.left)?;
        parcel.set_inset_top(env, self.insets.top)?;
        parcel.set_inset_right(env, self.insets.right)?;
        parcel.set_inset_bottom(env, self.insets.bottom)?;
        parcel.set_stable_inset_left(env, self.stable_insets.left)?;
        parcel.set_stable_inset_top(env, self.stable_insets.top)?;
        parcel.set_stable_inset_right(env, self.stable_insets.right)?;
        parcel.set_stable_inset_bottom(env, self.stable_insets.bottom)?;
        let cutouts = rect_list(env, &self.cutouts)?;
        parcel.set_cutouts(env, &cutouts)?;
        let stable_cutouts = rect_list(env, &self.stable_cutouts)?;
        parcel.set_stable_cutouts(env, &stable_cutouts)?;
        parcel.set_font_scale(env, self.font_scale)?;
        parcel.set_locale(env, &locale)?;
        parcel.set_layout_direction(env, self.layout_direction)?;
        parcel.set_night(env, self.night)?;
        parcel.set_accent(env, self.accent)?;
        parcel.set_reduce_motion(env, self.reduce_motion)?;
        parcel.set_input_kind(env, constants::INPUT_TOUCH)?;
        parcel.set_driving(env, constants::DRIVING_UNKNOWN)?;
        Ok(parcel)
    }
}
