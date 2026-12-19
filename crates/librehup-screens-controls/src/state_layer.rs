// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use lavashell_core::constant;
use lavashell_core::prelude::{
    BorderStyle, Color, Dp, InteractionAppearance, InteractionState, Modifier, NonNegativeDp,
    ScaleFactor, StateStyles, Tween,
};

pub const STATE_CHANGE: Duration = Duration::from_millis(150);
const PRESSED_SCALE: ScaleFactor = constant!(ScaleFactor::try_new(0.97));
const FOCUS_RING: NonNegativeDp = constant!(NonNegativeDp::try_new(Dp::new(3.0)));

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Emphasis {
    Resting,
    Hovered,
    Focused,
    Pressed,
}

impl Emphasis {
    fn of(state: InteractionState) -> Self {
        if state.pointer.active {
            Self::Pressed
        } else if state.focus.visible {
            Self::Focused
        } else if state.pointer.is_hovered() {
            Self::Hovered
        } else {
            Self::Resting
        }
    }

    fn layer_opacity(self) -> Option<f64> {
        match self {
            Self::Resting => None,
            Self::Hovered => Some(0.08),
            Self::Focused | Self::Pressed => Some(0.12),
        }
    }

    fn scale(self) -> ScaleFactor {
        match self {
            Self::Pressed => PRESSED_SCALE,
            Self::Resting | Self::Hovered | Self::Focused => ScaleFactor::ONE,
        }
    }
}

pub fn state_layer(ink: Color, corners: Dp) -> Modifier {
    let styles = StateStyles::new(move |state| appearance(ink, corners, state));
    Modifier::new().state_styles(styles.motion(Tween::new(STATE_CHANGE)))
}

fn appearance(ink: Color, corners: Dp, state: InteractionState) -> InteractionAppearance {
    let emphasis = Emphasis::of(state);
    let scaled = InteractionAppearance::default().scale(emphasis.scale());
    let layered = match emphasis.layer_opacity() {
        Some(opacity) => scaled.tint(ink.with_alpha(opacity), corners),
        None => scaled,
    };
    if state.focus.visible {
        layered.outline(BorderStyle {
            brush: ink.into(),
            width: FOCUS_RING,
            radius: corners,
        })
    } else {
        layered
    }
}
