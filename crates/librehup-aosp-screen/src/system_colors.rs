// SPDX-License-Identifier: GPL-3.0-only
use jni::objects::{JObject, JValue};
use jni::{Env, jni_sig, jni_str};
use lavashell_core::prelude::Color;
use librehup_screens_theme::{DarkRoles, SystemPalette, SystemPalettes};

use crate::constants;

/// # Errors
/// Returns the failed Java call.
pub fn read_dark_roles(env: &mut Env<'_>, context: &JObject<'_>) -> jni::errors::Result<DarkRoles> {
    let mut role = |resource| read_color(env, context, resource);
    Ok(DarkRoles {
        primary: role(constants::SYSTEM_PRIMARY_DARK)?,
        on_primary: role(constants::SYSTEM_ON_PRIMARY_DARK)?,
        primary_container: role(constants::SYSTEM_PRIMARY_CONTAINER_DARK)?,
        on_primary_container: role(constants::SYSTEM_ON_PRIMARY_CONTAINER_DARK)?,
        secondary_container: role(constants::SYSTEM_SECONDARY_CONTAINER_DARK)?,
        on_secondary_container: role(constants::SYSTEM_ON_SECONDARY_CONTAINER_DARK)?,
        surface: role(constants::SYSTEM_SURFACE_DARK)?,
        on_surface: role(constants::SYSTEM_ON_SURFACE_DARK)?,
        on_surface_variant: role(constants::SYSTEM_ON_SURFACE_VARIANT_DARK)?,
        surface_container_lowest: role(constants::SYSTEM_SURFACE_CONTAINER_LOWEST_DARK)?,
        surface_container_low: role(constants::SYSTEM_SURFACE_CONTAINER_LOW_DARK)?,
        surface_container_high: role(constants::SYSTEM_SURFACE_CONTAINER_HIGH_DARK)?,
        surface_container_highest: role(constants::SYSTEM_SURFACE_CONTAINER_HIGHEST_DARK)?,
        outline: role(constants::SYSTEM_OUTLINE_DARK)?,
        outline_variant: role(constants::SYSTEM_OUTLINE_VARIANT_DARK)?,
    })
}

/// # Errors
/// Returns the failed Java call.
pub fn read_system_palettes(
    env: &mut Env<'_>,
    context: &JObject<'_>,
) -> jni::errors::Result<SystemPalettes> {
    SystemPalettes::try_from_fn(|palette| {
        SystemPalette::try_from_fn(|shade| {
            read_color(env, context, constants::shade_resource(palette, shade))
        })
    })
}

fn read_color(
    env: &mut Env<'_>,
    context: &JObject<'_>,
    resource: i32,
) -> jni::errors::Result<Color> {
    let argb = env
        .call_method(
            context,
            jni_str!("getColor"),
            jni_sig!("(I)I"),
            &[JValue::Int(resource)],
        )?
        .i()?;
    let [alpha, red, green, blue] = argb.to_be_bytes();
    Ok(Color::rgba(
        u32::from_be_bytes([0, red, green, blue]),
        alpha,
    ))
}
