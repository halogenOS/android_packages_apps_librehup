// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;
use std::rc::Rc;

use icu_locale_core::LanguageIdentifier;
use lavashell_core::prelude::PixelSize;
use librehup_shell_insets::PixelWindowInsets;
use librehup_shell_model::{CardName, PageName};

#[derive(Clone, Debug, PartialEq)]
pub struct ScreenValues {
    pub font_scale: f32,
    pub locale: Option<LanguageIdentifier>,
    pub layout_direction: LayoutDirection,
    pub appearance: Appearance,
    pub accent: Argb,
    pub reduce_motion: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LayoutDirection {
    LeftToRight,
    RightToLeft,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Appearance {
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Argb(pub u32);

#[derive(Clone, Debug, PartialEq)]
pub struct WindowValues {
    pub size: PixelSize,
    pub density_dpi: NonZeroU32,
    pub insets: PixelWindowInsets,
    pub screen: Rc<ScreenValues>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WindowRole {
    Home,
    Card(CardName),
    App(Option<PageName>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindowPlace<K, W> {
    pub key: K,
    pub window: W,
    pub role: WindowRole,
    pub values: WindowValues,
    pub shown: bool,
}
