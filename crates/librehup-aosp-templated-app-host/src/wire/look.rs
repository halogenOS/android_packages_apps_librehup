// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_templated_apps::{
    Action, ActionFlags, ActionId, ActionKind, ActionStrip, Header, IconImage, ImageKey,
    StandardIcon, TemplateColor, TemplateIcon,
};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireColor {
    Default,
    Primary,
    Secondary,
    Red,
    Green,
    Blue,
    Yellow,
    Custom { light: u32, dark: u32 },
}

impl From<WireColor> for TemplateColor {
    fn from(color: WireColor) -> Self {
        match color {
            WireColor::Default => Self::Default,
            WireColor::Primary => Self::Primary,
            WireColor::Secondary => Self::Secondary,
            WireColor::Red => Self::Red,
            WireColor::Green => Self::Green,
            WireColor::Blue => Self::Blue,
            WireColor::Yellow => Self::Yellow,
            WireColor::Custom { light, dark } => Self::Custom { light, dark },
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireStandardIcon {
    Back,
    Alert,
    AppIcon,
    Error,
    Pan,
    ComposeMessage,
    MediaPlayback,
}

impl From<WireStandardIcon> for StandardIcon {
    fn from(icon: WireStandardIcon) -> Self {
        match icon {
            WireStandardIcon::Back => Self::Back,
            WireStandardIcon::Alert => Self::Alert,
            WireStandardIcon::AppIcon => Self::AppIcon,
            WireStandardIcon::Error => Self::Error,
            WireStandardIcon::Pan => Self::Pan,
            WireStandardIcon::ComposeMessage => Self::ComposeMessage,
            WireStandardIcon::MediaPlayback => Self::MediaPlayback,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireIconImage {
    Standard(WireStandardIcon),
    Picture(u64),
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(super) struct WireIcon {
    image: WireIconImage,
    tint: Option<WireColor>,
}

impl From<WireIcon> for TemplateIcon {
    fn from(icon: WireIcon) -> Self {
        Self {
            image: match icon.image {
                WireIconImage::Standard(standard) => IconImage::Standard(standard.into()),
                WireIconImage::Picture(key) => IconImage::Picture(ImageKey::new(key)),
            },
            tint: icon.tint.map(TemplateColor::from),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireActionKind {
    Custom,
    AppIcon,
    Back,
    Pan,
    ComposeMessage,
    MediaPlayback,
}

impl From<WireActionKind> for ActionKind {
    fn from(kind: WireActionKind) -> Self {
        match kind {
            WireActionKind::Custom => Self::Custom,
            WireActionKind::AppIcon => Self::AppIcon,
            WireActionKind::Back => Self::Back,
            WireActionKind::Pan => Self::Pan,
            WireActionKind::ComposeMessage => Self::ComposeMessage,
            WireActionKind::MediaPlayback => Self::MediaPlayback,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireAction {
    id: u64,
    kind: WireActionKind,
    title: Option<String>,
    icon: Option<WireIcon>,
    background: Option<WireColor>,
    enabled: bool,
    flags: WireActionFlags,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(super) struct WireActionFlags {
    primary: bool,
    persistent: bool,
    default: bool,
}

impl From<WireAction> for Action {
    fn from(action: WireAction) -> Self {
        Self {
            id: ActionId::new(action.id),
            kind: action.kind.into(),
            title: action.title,
            icon: action.icon.map(TemplateIcon::from),
            background: action.background.map(TemplateColor::from),
            enabled: action.enabled,
            flags: ActionFlags {
                primary: action.flags.primary,
                persistent: action.flags.persistent,
                default: action.flags.default,
            },
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireActionStrip {
    actions: Vec<WireAction>,
}

impl From<WireActionStrip> for ActionStrip {
    fn from(strip: WireActionStrip) -> Self {
        Self {
            actions: actions(strip.actions),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireHeader {
    title: Option<String>,
    start: Option<WireAction>,
    end: Vec<WireAction>,
}

impl From<WireHeader> for Header {
    fn from(header: WireHeader) -> Self {
        Self {
            title: header.title,
            start: header.start.map(Action::from),
            end: actions(header.end),
        }
    }
}

pub(super) fn actions(actions: Vec<WireAction>) -> Vec<Action> {
    actions.into_iter().map(Action::from).collect()
}

pub(super) fn icon(icon: Option<WireIcon>) -> Option<TemplateIcon> {
    icon.map(TemplateIcon::from)
}

pub(super) fn strip(strip: Option<WireActionStrip>) -> Option<ActionStrip> {
    strip.map(ActionStrip::from)
}
