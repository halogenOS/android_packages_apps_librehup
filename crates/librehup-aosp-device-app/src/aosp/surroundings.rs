// SPDX-License-Identifier: GPL-3.0-only
use jni::objects::{JObject, JValue};
use jni::{Env, jni_sig, jni_str};
use lavashell_aosp::{HostConfiguration, HostDisplay, configuration_of, display_of};
use lavashell_core::prelude::{Density, Dp, Insets, Px};
use librehup_aosp_screen::{ContextFacts, read_context_facts, read_dark_roles};
use librehup_screens_theme::DarkRoles;

use crate::aosp::java::JavaError;

#[derive(Clone)]
pub(crate) struct Surroundings {
    pub display: HostDisplay,
    pub configuration: HostConfiguration,
    pub screen: ScreenSurroundings,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ScreenSurroundings {
    pub context: ContextFacts,
    pub system_bars: Insets,
    pub ime_bottom: Dp,
    pub dark_roles: DarkRoles,
}

pub(crate) fn read_surroundings(
    env: &mut Env<'_>,
    view: &JObject<'_>,
) -> Result<Surroundings, JavaError> {
    let context = env
        .call_method(
            view,
            jni_str!("getContext"),
            jni_sig!("()Landroid/content/Context;"),
            &[],
        )?
        .l()?;
    let dark_roles = read_dark_roles(env, &context)?;
    let display = display_of(env, &context).map_err(JavaError::ReadDisplay)?;
    let configuration = configuration_of(env, &context).map_err(JavaError::ReadConfiguration)?;
    let (system_bars, ime_bottom) = read_window_insets(env, view, display.density)?;
    let screen = ScreenSurroundings {
        context: read_context_facts(env, &context)?,
        system_bars,
        ime_bottom,
        dark_roles,
    };
    Ok(Surroundings {
        display,
        configuration,
        screen,
    })
}

fn read_window_insets(
    env: &mut Env<'_>,
    view: &JObject<'_>,
    density: Density,
) -> Result<(Insets, Dp), JavaError> {
    let window_insets = env
        .call_method(
            view,
            jni_str!("getRootWindowInsets"),
            jni_sig!("()Landroid/view/WindowInsets;"),
            &[],
        )?
        .l()?;
    if window_insets.is_null() {
        return Ok((Insets::default(), Dp::ZERO));
    }
    let system_bars_type = env
        .call_static_method(
            jni_str!("android/view/WindowInsets$Type"),
            jni_str!("systemBars"),
            jni_sig!("()I"),
            &[],
        )?
        .i()?;
    let bar_insets = env
        .call_method(
            &window_insets,
            jni_str!("getInsets"),
            jni_sig!("(I)Landroid/graphics/Insets;"),
            &[JValue::Int(system_bars_type)],
        )?
        .l()?;
    let system_bars = Insets {
        top: inset_side(env, &bar_insets, jni_str!("top"), density)?,
        right: inset_side(env, &bar_insets, jni_str!("right"), density)?,
        bottom: inset_side(env, &bar_insets, jni_str!("bottom"), density)?,
        left: inset_side(env, &bar_insets, jni_str!("left"), density)?,
    };
    let ime_type = env
        .call_static_method(
            jni_str!("android/view/WindowInsets$Type"),
            jni_str!("ime"),
            jni_sig!("()I"),
            &[],
        )?
        .i()?;
    let ime_insets = env
        .call_method(
            &window_insets,
            jni_str!("getInsets"),
            jni_sig!("(I)Landroid/graphics/Insets;"),
            &[JValue::Int(ime_type)],
        )?
        .l()?;
    let ime_bottom = inset_side(env, &ime_insets, jni_str!("bottom"), density)?;
    Ok((system_bars, ime_bottom))
}

fn inset_side(
    env: &mut Env<'_>,
    insets: &JObject<'_>,
    name: &jni::strings::JNIStr,
    density: Density,
) -> Result<Dp, JavaError> {
    let pixels = env.get_field(insets, name, jni_sig!("I"))?.i()?;
    Ok(density.to_dp(Px::new(f64::from(pixels))))
}
