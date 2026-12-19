// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Align, Animation, AnimationError, Dp, Easing, Modifier, Rect, Size, Tween, Ui,
};
use librehup_screens_controls::{
    compose_centered, compose_icon, compose_line, compose_text, pill, state_layer, whole,
};
use librehup_templated_apps::{Alert, TemplatedAppInteraction, Toast};

use crate::draw::{ActionLook, Draw, IconRole};
use crate::metrics::{ALERT_TIMEOUT, ALERT_WIDTH, CORNERS, STRIP_BUTTON};
use crate::part::Part;

impl Draw<'_> {
    pub(crate) fn notices(&self, ui: &mut Ui, alert: Option<&Alert>, toast: Option<&Toast>) {
        let spacing = self.theme.spacing;
        ui.column(whole().padding(spacing.page), |ui| {
            if let Some(alert) = alert {
                let row = Modifier::new().fill_max_width();
                compose_centered(ui, row, |ui| self.alert(ui, alert));
            }
            ui.space(Modifier::new());
            if let Some(toast) = toast {
                let row = Modifier::new().fill_max_width();
                compose_centered(ui, row, |ui| self.toast(ui, toast));
            }
        });
    }

    fn alert(&self, ui: &mut Ui, alert: &Alert) {
        let (colors, spacing, typography) =
            (self.theme.colors, self.theme.spacing, self.theme.typography);
        let card = (Modifier::new().tag(Part::Alert.tag()))
            .width(ALERT_WIDTH)
            .clip(CORNERS)
            .background(colors.raised)
            .padding(spacing.gap)
            .gap(spacing.gap);
        ui.column(card, |ui| {
            let line = (Modifier::new().fill_max_width())
                .gap(spacing.gap)
                .align_items(Align::Center);
            ui.row(line, |ui| {
                if let Some(icon) = &alert.icon {
                    self.icon(
                        ui,
                        icon,
                        spacing.icon * 1.5,
                        IconRole::Picture,
                        colors.raised,
                        colors.on_surface,
                    );
                }
                ui.column(Modifier::new().weight(1.0), |ui| {
                    let style = typography.title_medium;
                    compose_line(
                        ui,
                        alert.title.clone(),
                        style,
                        colors.on_surface,
                        Modifier::new(),
                    );
                    if let Some(subtitle) = &alert.subtitle {
                        let (style, ink) = (typography.body_medium, colors.on_surface_variant);
                        compose_line(ui, subtitle.clone(), style, ink, Modifier::new());
                    }
                });
                self.dismiss_alert(ui, alert);
            });
            if !alert.actions.is_empty() {
                self.actions(ui, &alert.actions, ActionLook::Body);
            }
            if let Some(duration) = alert.duration {
                self.alert_timeout(ui, alert, duration);
            }
        });
    }

    fn alert_timeout(&self, ui: &mut Ui, alert: &Alert, duration: Duration) {
        let remembered = ui.state((self.scope.app, "alert-timeout", alert.id), || None);
        let left = match remembered.peek() {
            Some(left) => left,
            None => match running_out(ui, duration) {
                Ok(left) => {
                    remembered.set(Some(left.clone()));
                    left
                }
                Err(error) => return ui.fail(error),
            },
        };
        let (ink, track) = (self.theme.colors.primary, self.theme.colors.well);
        let bar = (Modifier::new().tag(Part::AlertTimeout.tag()))
            .fill_max_width()
            .height(ALERT_TIMEOUT)
            .clip(pill(ALERT_TIMEOUT));
        ui.canvas(Size::new(Dp::ZERO, ALERT_TIMEOUT), bar, move |drawing| {
            let whole = Rect::from_size(drawing.size());
            drawing.fill(whole, track);
            let width = whole.width * left.get();
            drawing.fill(Rect { width, ..whole }, ink);
        });
    }

    fn dismiss_alert(&self, ui: &mut Ui, alert: &Alert) {
        let colors = self.theme.colors;
        let button = (Modifier::new().tag(Part::AlertDismiss.tag()))
            .size(STRIP_BUTTON, STRIP_BUTTON)
            .clip(pill(STRIP_BUTTON))
            .accessible_name(self.text.words.dismiss)
            .then(state_layer(colors.on_surface, pill(STRIP_BUTTON)));
        let tap = self
            .taps
            .on(TemplatedAppInteraction::DismissAlert(alert.id));
        ui.button(button, tap, |ui| {
            compose_centered(ui, whole(), |ui| {
                let (glyph, side) = (self.icons.dismiss, self.theme.spacing.icon);
                compose_icon(ui, glyph, side, colors.on_surface_variant, Modifier::new());
            });
        });
    }

    fn toast(&self, ui: &mut Ui, toast: &Toast) {
        let (colors, spacing, typography) =
            (self.theme.colors, self.theme.spacing, self.theme.typography);
        let height = STRIP_BUTTON;
        let pill_box = (Modifier::new().tag(Part::Toast.tag()))
            .min_size(lavashell_core::prelude::Dp::ZERO, height)
            .clip(pill(height))
            .background(colors.on_surface)
            .padding_xy(spacing.gap * 1.5, spacing.gap / 2.0)
            .align_items(Align::Center);
        ui.row(pill_box, |ui| {
            let style = typography.body_large;
            compose_text(
                ui,
                toast.text.clone(),
                style,
                colors.surface,
                Modifier::new(),
            );
        });
    }
}

fn running_out(ui: &Ui, duration: Duration) -> Result<Animation<f64>, AnimationError> {
    let left = ui.motion().animation(1.0)?;
    left.animate_to(0.0, Tween::new(duration).easing(Easing::Linear))?;
    Ok(left)
}
