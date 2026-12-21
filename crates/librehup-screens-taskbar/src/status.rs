// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Align, Axis, Dp, Insets, Modifier, NodeRef, Semantics, SemanticsMode, Ui,
};
use librehup_screens_controls::motion::crossfading;
use librehup_screens_controls::{compose_icon, compose_line};
use librehup_settings_core::{
    BatteryPower, BatteryReading, Clock, DeviceStatus, MobileNetwork, SignalBars,
};

use crate::copy;
use crate::island::{Island, padding_along};
use crate::metrics::{
    BATTERY, BATTERY_GAP, BATTERY_RAIL, BATTERY_RAIL_GAP, CLOCK, MARGIN, SIGNAL,
    SIGNAL_NOTCH_RIGHT, SIGNAL_NOTCH_RIGHT_RAIL, SIGNAL_RAIL, SIGNAL_TAG_TOP, STATUS_GAP,
};
use crate::part::Part;

impl<A> Island<'_, A> {
    pub(crate) fn compose_status(
        &self,
        ui: &mut Ui,
        axis: Axis,
        clock: Option<Clock>,
        device: DeviceStatus,
    ) {
        if clock.is_none() && device.signal.is_none() && device.battery.is_none() {
            return;
        }
        let colors = self.theme.colors;
        let status = padding_along(axis, MARGIN)
            .tag(Part::Status.tag())
            .gap(STATUS_GAP)
            .align_items(Align::Center);
        ui.layout(axis, status, |ui| {
            if let Some(clock) = clock {
                let face = Modifier::new().min_size(CLOCK, Dp::ZERO);
                let style = self.theme.typography.clock;
                let time = clock.to_string();
                let changing = Modifier::new().transition(crossfading());
                ui.key(&time, changing, |ui| {
                    compose_line(ui, time.clone(), style, colors.on_surface, face);
                });
            }
            if let Some(signal) = device.signal {
                self.compose_signal(ui, axis, signal, device.mobile_network);
            }
            if let Some(reading) = device.battery {
                self.compose_battery(ui, axis, reading);
            }
        });
    }

    fn compose_signal(
        &self,
        ui: &mut Ui,
        axis: Axis,
        signal: SignalBars,
        mobile_network: Option<MobileNetwork>,
    ) {
        let colors = self.theme.colors;
        let glyph = self.icons.signal(signal);
        let (side, notch_right, badge_style) = match axis {
            Axis::Horizontal => (
                SIGNAL,
                SIGNAL_NOTCH_RIGHT,
                self.theme.typography.status_badge,
            ),
            Axis::Vertical => (
                SIGNAL_RAIL,
                SIGNAL_NOTCH_RIGHT_RAIL,
                self.theme.typography.status_badge_compact,
            ),
        };
        let network = mobile_network.filter(|_| signal != SignalBars::NoneOrUnknown);
        let label = copy::signal_label(signal, network);
        if let Some(network) = network {
            let container = Modifier::new()
                .tag(Part::Signal.tag())
                .semantics(Semantics {
                    mode: SemanticsMode::ClearDescendants,
                    name: Some(label),
                    ..Semantics::default()
                });
            let badge = NodeRef::new();
            let overhang = badge
                .width()
                .map(move |width| (width - notch_right).max(Dp::ZERO));
            let badge_x = badge
                .width()
                .map(move |width| (notch_right - width).max(Dp::ZERO));
            let icon_row = Modifier::new().insets(Insets {
                top: SIGNAL_TAG_TOP,
                ..Insets::default()
            });
            ui.stack(container, |ui| {
                ui.row(icon_row, |ui| {
                    ui.spacer(Dp::ZERO, Dp::ZERO, Modifier::new().width(overhang));
                    compose_icon(ui, glyph, side, colors.on_surface_variant, Modifier::new());
                });
                compose_line(
                    ui,
                    network.label(),
                    badge_style,
                    colors.on_surface_variant,
                    Modifier::new()
                        .node_ref(&badge)
                        .tag(Part::MobileNetwork.tag())
                        .offset(badge_x, Dp::ZERO),
                );
            });
        } else {
            let named = Modifier::new()
                .tag(Part::Signal.tag())
                .accessible_name(label);
            compose_icon(ui, glyph, side, colors.on_surface_variant, named);
        }
    }

    fn compose_battery(&self, ui: &mut Ui, axis: Axis, reading: BatteryReading) {
        let colors = self.theme.colors;
        let tint = match reading.power {
            BatteryPower::PluggedIn => colors.status_charging,
            BatteryPower::OnBattery if reading.is_low() => colors.status_low,
            BatteryPower::OnBattery => colors.on_surface_variant,
        };
        let (side, gap, percent_style) = match axis {
            Axis::Horizontal => (BATTERY, BATTERY_GAP, self.theme.typography.status_percent),
            Axis::Vertical => (
                BATTERY_RAIL,
                BATTERY_RAIL_GAP,
                self.theme.typography.status_percent_compact,
            ),
        };
        let container = Modifier::new()
            .tag(Part::Battery.tag())
            .gap(gap)
            .align_items(Align::Center)
            .semantics(Semantics {
                mode: SemanticsMode::ClearDescendants,
                name: Some(copy::battery_label(reading)),
                ..Semantics::default()
            });
        let glyph = self.icons.battery(reading);
        let percent = format!("{}%", reading.level.percent());
        ui.layout(axis, container, |ui| {
            compose_icon(ui, glyph, side, tint, Modifier::new());
            compose_line(
                ui,
                percent,
                percent_style,
                tint,
                Modifier::new().tag(Part::BatteryPercent.tag()),
            );
        });
    }
}
