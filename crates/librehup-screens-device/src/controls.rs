// SPDX-License-Identifier: GPL-3.0-only
use std::hash::Hash;

use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Align, Axis, BoundsMotion, Color, Dp, FinitePoint, Icon, IconStyle, Insets, Keyframes,
    Modifier, Point, Radians, Role, ScaleFactor, Semantics, SemanticsMode, State, Transition, Ui,
    constant,
};
use librehup_screens_controls::motion::{CROSSFADE, PIECE_SLIDE, PRESENCE, crossfading, gone_by};
use librehup_screens_controls::{
    Taps, compose_centered, compose_icon, compose_tagged_text, compose_text, icon_options, pill,
    state_layer, whole,
};
use librehup_screens_theme::DeviceTheme;

use crate::action::DeviceAction;
use crate::copy;
use crate::icons::Icons;
use crate::metrics::{
    BUTTON_HORIZONTAL, BUTTON_ICON_GAP, BUTTON_VERTICAL, DIALOG_CORNERS, DIALOG_GAP, DIALOG_MARGIN,
    DIALOG_PADDING, LARGE_BUTTON, OUTLINE, ROW_LINES_GAP, SMALL_BUTTON, TEXT_BUTTON_HORIZONTAL,
};
use crate::part::Part;
use crate::presentation::Offer;
use crate::words::Words;

pub(crate) struct Device<'a> {
    pub theme: &'a DeviceTheme,
    pub icons: &'a Icons,
    pub loader_turn: &'a Keyframes<Radians>,
    pub taps: &'a Taps<DeviceAction>,
    pub words: &'static Words,
    pub about: State<bool>,
    pub diagnostics: State<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Emphasis {
    Filled,
    Tonal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ButtonSize {
    Large,
    Small,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ButtonAction {
    Offer(Offer),
    StopConnection,
    RefreshVehicles,
    ShareLogs,
    ConnectInSafeMode,
    ExitSafeMode,
}

impl ButtonAction {
    pub(crate) const fn action(self) -> DeviceAction {
        match self {
            Self::Offer(offer) => offer.action(),
            Self::StopConnection => DeviceAction::StopConnection,
            Self::RefreshVehicles => DeviceAction::RefreshVehicles,
            Self::ShareLogs => DeviceAction::ShareLogs,
            Self::ConnectInSafeMode => DeviceAction::ConnectInSafeMode,
            Self::ExitSafeMode => DeviceAction::ExitSafeMode,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Button {
    pub action: ButtonAction,
    pub emphasis: Emphasis,
    pub size: ButtonSize,
}

impl Device<'_> {
    pub(crate) fn compose_button(&self, ui: &mut Ui, button: Button, modifier: Modifier) {
        let on_tap = self.taps.on(button.action.action());
        self.compose_button_on_tap(ui, button, modifier, on_tap);
    }

    pub(crate) fn compose_button_on_tap(
        &self,
        ui: &mut Ui,
        button: Button,
        modifier: Modifier,
        on_tap: impl FnMut() + 'static,
    ) {
        let colors = self.theme.colors;
        let (container, content) = match button.emphasis {
            Emphasis::Filled => (colors.primary, colors.on_primary),
            Emphasis::Tonal => (colors.secondary_container, colors.on_secondary_container),
        };
        let typography = self.theme.typography;
        let (height, style) = match button.size {
            ButtonSize::Large => (LARGE_BUTTON, typography.title_medium),
            ButtonSize::Small => (SMALL_BUTTON, typography.body_large),
        };
        let device_action = button.action.action();
        let shape = modifier
            .tag(Part::Control(device_action.clone()).tag())
            .fill_max_width()
            .clip(pill(height))
            .background(container)
            .then(state_layer(content, pill(height)));
        let icon = self.icons.button(button.action);
        let label = copy::button_label(self.words, button.action);
        let label_tag = Part::ButtonLabel(device_action).tag();
        ui.button(shape, on_tap, |ui| {
            let content_row = Modifier::new()
                .fill_max_width()
                .min_size(Dp::ZERO, height)
                .padding_xy(BUTTON_HORIZONTAL, BUTTON_VERTICAL);
            compose_centered(ui, content_row, |ui| {
                compose_icon(ui, icon, self.theme.spacing.icon, content, Modifier::new());
                ui.spacer(BUTTON_ICON_GAP, Dp::ZERO, Modifier::new());
                let remaining_width = Modifier::new().weight_up_to(1.0);
                compose_tagged_text(ui, label, style, content, label_tag, remaining_width);
            });
        });
    }

    pub(crate) fn compose_icon_button(&self, ui: &mut Ui, button: IconButton) {
        let IconButton {
            action,
            icon,
            disc: diameter,
            face,
            ink,
        } = button;
        let device_action = action.action();
        let glyph = self.icons.button(action);
        let tag = Part::Control(device_action.clone()).tag();
        let name = copy::button_label(self.words, action);
        compose_disc_button(
            ui,
            DiscButton {
                glyph,
                tag,
                name,
                icon,
                disc: diameter,
                face,
                ink,
            },
            self.taps.on(device_action),
        );
    }

    pub(crate) fn compose_dialog_card(
        &self,
        ui: &mut Ui,
        card: &DialogCard<'_>,
        open: &State<bool>,
        system_bars: Insets,
        extra: impl FnOnce(&mut Ui),
    ) {
        let (colors, typography, words) = (self.theme.colors, self.theme.typography, self.words);
        self.compose_dialog(ui, card.kind, card.title, open, system_bars, |ui| {
            let surface = Modifier::new()
                .tag(card.dialog_part.tag())
                .fill_max_width()
                .clip(DIALOG_CORNERS)
                .background(colors.surface_container_high)
                .on_pointer(|_| {})
                .focusable(false)
                .padding(DIALOG_PADDING)
                .gap(DIALOG_GAP)
                .transition(dialog_card_transition());
            ui.column(surface, |ui| {
                let (title, ink) = (typography.headline_small, colors.on_surface);
                compose_text(ui, card.title, title, ink, Modifier::new());
                let body = Modifier::new().fill_max_width().weight_up_to(1.0);
                ui.scroll(Axis::Vertical, body, |ui| {
                    let (style, ink) = (typography.body_medium, colors.on_surface_variant);
                    let text = Modifier::new().fill_max_width();
                    compose_text(ui, card.body, style, ink, text);
                    if !card.details.is_empty() {
                        let details = Modifier::new()
                            .fill_max_width()
                            .insets(Insets {
                                top: DIALOG_GAP,
                                ..Insets::default()
                            })
                            .gap(ROW_LINES_GAP);
                        ui.column(details, |ui| {
                            for line in card.details {
                                compose_text(
                                    ui,
                                    line,
                                    typography.label_medium,
                                    ink,
                                    Modifier::new().fill_max_width(),
                                );
                            }
                        });
                    }
                });
                extra(ui);
                ui.row(Modifier::new().fill_max_width(), |ui| {
                    ui.space(Modifier::new());
                    let close = open.action(|shown| *shown = false);
                    let label = words.action_close;
                    self.compose_text_button(ui, label, &card.close_part, Modifier::new(), close);
                });
            });
        });
    }

    pub(crate) fn compose_dialog(
        &self,
        ui: &mut Ui,
        key: impl Hash,
        title: &str,
        open: &State<bool>,
        system_bars: Insets,
        content: impl FnOnce(&mut Ui),
    ) {
        let is_open = open.get();
        let layer = if is_open {
            whole().modal().semantics(Semantics {
                role: Some(Role::Dialog),
                name: Some(title.to_owned()),
                ..Semantics::default()
            })
        } else {
            whole()
        };
        ui.key(key, layer, |ui| {
            ui.stack(whole(), |ui| {
                if is_open {
                    let closing = open.clone();
                    let scrim = whole()
                        .background(self.theme.colors.scrim)
                        .on_activate(move |_| closing.set(false))
                        .focusable(false)
                        .semantics(Semantics {
                            mode: SemanticsMode::Hidden,
                            ..Semantics::default()
                        })
                        .transition(crossfading());
                    ui.stack(scrim, |_| {});
                }
            });
            let room = whole()
                .insets(system_bars)
                .padding(DIALOG_MARGIN)
                .align_items(Align::Center);
            ui.row(room, |ui| {
                if is_open {
                    content(ui);
                }
            });
        });
    }

    pub(crate) fn compose_text_button(
        &self,
        ui: &mut Ui,
        label: &str,
        part: &Part,
        modifier: Modifier,
        action: impl FnMut() + 'static,
    ) {
        let colors = self.theme.colors;
        let touch = self.theme.spacing.touch;
        let button = modifier
            .tag(part.tag())
            .then(state_layer(colors.primary, pill(touch)));
        ui.button(button, action, |ui| {
            let content = Modifier::new()
                .min_size(Dp::ZERO, touch)
                .padding_xy(TEXT_BUTTON_HORIZONTAL, Dp::ZERO)
                .align_items(Align::Center);
            ui.row(content, |ui| {
                let style = self.theme.typography.label_large;
                let remaining_width = Modifier::new().weight_up_to(1.0);
                compose_text(ui, label, style, colors.primary, remaining_width);
            });
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum DiscFace {
    Filled(Color),
    Outlined(Color),
    Plain,
}

#[derive(Clone, Copy)]
pub(crate) struct IconButton {
    pub action: ButtonAction,
    pub icon: Dp,
    pub disc: Dp,
    pub face: DiscFace,
    pub ink: Color,
}

pub(crate) struct DiscButton<'a> {
    pub glyph: &'static Icon,
    pub tag: String,
    pub name: &'a str,
    pub icon: Dp,
    pub disc: Dp,
    pub face: DiscFace,
    pub ink: Color,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum DialogKind {
    About,
    Diagnostics,
}

pub(crate) struct DialogCard<'a> {
    pub kind: DialogKind,
    pub title: &'a str,
    pub body: &'a str,
    pub details: &'a [String],
    pub dialog_part: Part,
    pub close_part: Part,
}

pub(crate) fn compose_disc_button(
    ui: &mut Ui,
    button: DiscButton<'_>,
    action: impl FnMut() + 'static,
) {
    let DiscButton {
        glyph,
        tag,
        name,
        icon,
        disc: diameter,
        face,
        ink,
    } = button;
    let surface = match face {
        DiscFace::Filled(fill) => disc(icon, diameter, fill),
        DiscFace::Outlined(ring) => outlined_disc(icon, diameter, ring),
        DiscFace::Plain => plain_disc(icon, diameter),
    };
    let modifier = Modifier::new()
        .tag(tag)
        .accessible_name(name)
        .color(ink)
        .then(surface)
        .then(state_layer(ink, pill(diameter)));
    let options = icon_options(icon, IconStyle::default());
    ui.icon_button(glyph, options, modifier, action);
}

const DIALOG_GONE_SCALE: ScaleFactor = constant!(ScaleFactor::try_new(0.94));
const DIALOG_GONE_SLIDE: FinitePoint =
    constant!(FinitePoint::try_new(Point::new(Dp::ZERO, PIECE_SLIDE)));

fn dialog_card_transition() -> Transition {
    let gone = gone_by(DIALOG_GONE_SLIDE).scale(DIALOG_GONE_SCALE);
    Transition {
        bounds: BoundsMotion::Instant,
        ..Transition::new(PRESENCE)
            .enter(gone)
            .exit_with(gone, CROSSFADE)
    }
}

pub(crate) fn disc(icon: Dp, disc: Dp, fill: Color) -> Modifier {
    Modifier::new()
        .clip(pill(disc))
        .background(fill)
        .padding((disc - icon) / 2.0)
}

pub(crate) fn outlined_disc(icon: Dp, disc: Dp, ring: Color) -> Modifier {
    Modifier::new()
        .border(ring, OUTLINE, pill(disc))
        .padding((disc - icon) / 2.0)
}

fn plain_disc(icon: Dp, disc: Dp) -> Modifier {
    Modifier::new()
        .clip(pill(disc))
        .padding((disc - icon) / 2.0)
}
