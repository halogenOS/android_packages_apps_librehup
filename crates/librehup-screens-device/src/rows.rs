// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::{LazyItems, LazyLayout, LazyList, UiExt};
use lavashell_core::prelude::{Align, Color, Dp, Icon, Insets, Modifier, NodeRef, Sp, Ui};
use librehup_screens_controls::{compose_icon, compose_text, state_layer};
use librehup_wireless_transport::PairedVehicle;
use librehup_wireless_wait::LiveStatus;

use crate::action::DeviceAction;
use crate::controls::{Device, disc};
use crate::copy;
use crate::live_status::{StatusTone, format_live_status};
use crate::metrics::{
    LIST_GAP, LIST_TOP, ROW_CONTENT_GAP, ROW_CORNERS, ROW_DETAIL_TRACKING, ROW_END, ROW_LINES_GAP,
    ROW_MINIMUM, ROW_START, ROW_VERTICAL,
};
use crate::part::Part;
use crate::presentation::{NearbyRow, Row, VehicleRow};
use crate::state::VehicleCertificate;

impl Device<'_> {
    pub(crate) fn compose_rows(&self, ui: &mut Ui, rows: &[Row<'_>], min_overview: Dp) {
        let list = NodeRef::new();
        ui.spacer(Dp::ZERO, Dp::ZERO, Modifier::new().height(list.height()));
        let room = Modifier::new()
            .out_of_flow()
            .fill_max_width()
            .fill_max_height()
            .insets(Insets {
                top: min_overview + LIST_TOP,
                ..Insets::default()
            });
        ui.column(room, |ui| {
            ui.space(Modifier::new());
            let scrolling = Modifier::new().node_ref(&list).fill_max_width();
            let scroll = ui.state("rows", LazyList::new).get();
            let layout = LazyLayout::measured().gap(LIST_GAP);
            let items = LazyItems::rows(rows.len(), |place| row_key(place, rows.get(place)));
            ui.lazy_list(&scroll, layout, items, scrolling, |ui, item| {
                if let Some(row) = rows.get(item.index) {
                    self.compose_row(ui, *row);
                }
            });
        });
    }

    pub(crate) fn compose_inline_rows(&self, ui: &mut Ui, rows: &[Row<'_>], modifier: Modifier) {
        let container = modifier.fill_max_width().gap(LIST_GAP.get());
        ui.column(container, |ui| {
            for row in rows {
                self.compose_row(ui, *row);
            }
        });
    }

    fn compose_row(&self, ui: &mut Ui, row: Row<'_>) {
        let colors = self.theme.colors;
        let icons = self.icons;
        let words = self.words;
        let plain = Card {
            mark: icons.bluetooth,
            title: "",
            detail: None,
            trailing: None,
            container: colors.surface_container_highest,
            title_color: colors.on_surface,
            detail_color: colors.on_surface_variant,
            disc: colors.secondary_container,
            on_disc: colors.on_secondary_container,
        };
        match row {
            Row::LiveStatus(status) => self.compose_live_status_row(ui, status, plain),
            Row::Vehicle(vehicle, shown) => self.compose_vehicle_row(ui, vehicle, shown, plain),
            Row::Usb => self.compose_usb_card(ui, words.usb_cable, None, plain),
            Row::UsbVehicle(approval) => self.compose_usb_card(
                ui,
                words.usb_vehicle,
                Some(copy::usb_vehicle_state(words, approval)),
                plain,
            ),
            Row::UsbVehicleLabel(label) => {
                self.compose_usb_card(ui, label, Some(words.usb_vehicle), plain);
            }
            Row::AutomaticStartBlocked => {
                let card = Card {
                    mark: icons.alert,
                    title: words.automatic_start_blocked,
                    detail: Some(words.nearby_row_title),
                    trailing: Some(icons.chevron),
                    ..plain
                };
                self.compose_tappable_card(ui, card, DeviceAction::OpenAppSettings, None);
            }
            Row::Forwarded => {
                let card = Card {
                    mark: icons.forwarded,
                    title: words.forwarded,
                    ..plain
                };
                self.compose_card(ui, card, card.surface());
            }
            Row::Blocked(blocker) => {
                let card = Card {
                    mark: icons.blocker(blocker),
                    title: copy::blocker_title(words, blocker),
                    detail: None,
                    ..self.refused(plain)
                };
                self.compose_card(ui, card, card.surface());
            }
            Row::NearbyDevices(shown) => {
                let asked = Card {
                    title: words.nearby_row_title,
                    detail: Some(words.nearby_row_subtitle),
                    ..plain
                };
                let card = match shown {
                    NearbyRow::Asked => asked,
                    NearbyRow::Refused => self.refused(asked),
                };
                self.compose_card(ui, card, card.surface());
            }
            Row::VehicleCertificate(certificate) => {
                self.compose_vehicle_certificate_row(ui, certificate, plain);
            }
            Row::VehicleCertificateFailed(cause) => {
                let (failure, next) = copy::certificate_failure_texts(words, cause);
                let card = Card {
                    title: &failure,
                    detail: Some(next),
                    ..self.refused(plain)
                };
                self.compose_card(ui, card, card.surface());
            }
            Row::VehicleCertificateRejected => {
                let card = Card {
                    title: words.vehicle_cert_rejected_note,
                    ..self.refused(plain)
                };
                self.compose_card(ui, card, card.surface());
            }
        }
    }

    fn compose_usb_card<'a>(
        &self,
        ui: &mut Ui,
        title: &'a str,
        detail: Option<&'a str>,
        plain: Card<'a>,
    ) {
        let card = Card {
            mark: self.icons.usb,
            title,
            detail,
            ..plain
        };
        self.compose_card(ui, card, card.surface());
    }

    fn compose_live_status_row(&self, ui: &mut Ui, status: &LiveStatus, plain: Card<'_>) {
        let colors = self.theme.colors;
        let display = format_live_status(self.words, status);
        let mark = self.icons.live_status(status.reason);
        let card = match display.tone {
            StatusTone::Neutral => Card { mark, ..plain },
            StatusTone::Active => Card {
                mark,
                container: colors.primary_container,
                title_color: colors.on_primary_container,
                detail_color: colors.on_primary_container,
                disc: colors.primary,
                on_disc: colors.on_primary,
                ..plain
            },
            StatusTone::Alert => Card {
                mark,
                ..self.refused(plain)
            },
        };
        let card = Card {
            title: display.title.as_ref(),
            detail: display.summary.as_deref(),
            ..card
        };
        self.compose_card(ui, card, card.surface().tag(Part::LiveStatus.tag()));
    }

    fn compose_vehicle_row(
        &self,
        ui: &mut Ui,
        vehicle: &PairedVehicle,
        shown: VehicleRow,
        plain: Card<'_>,
    ) {
        let (title, detail) = copy::vehicle_row_texts(vehicle);
        let card = Card {
            title,
            detail,
            trailing: matches!(shown, VehicleRow::Choosable | VehicleRow::Changeable)
                .then_some(self.icons.chevron),
            ..plain
        };
        match shown {
            VehicleRow::Choosable => {
                let choose = DeviceAction::ChooseVehicle(vehicle.address.clone());
                self.compose_tappable_card(
                    ui,
                    card,
                    choose,
                    Some(self.words.action_choose_vehicle),
                );
            }
            VehicleRow::Changeable => {
                self.compose_tappable_card(
                    ui,
                    card,
                    DeviceAction::ChooseAnotherVehicle,
                    Some(self.words.action_choose_another_vehicle),
                );
            }
            VehicleRow::Shown => self.compose_card(ui, card, card.surface()),
        }
    }

    fn compose_vehicle_certificate_row(
        &self,
        ui: &mut Ui,
        certificate: &VehicleCertificate,
        plain: Card<'_>,
    ) {
        let (title, detail) = copy::vehicle_certificate_row_texts(self.words, certificate);
        let card = Card {
            mark: self.icons.vehicle_certificate(certificate),
            title,
            detail: Some(&detail),
            trailing: Some(self.icons.chevron),
            ..plain
        };
        let refused = certificate.rejected_by_vehicle()
            || matches!(certificate, VehicleCertificate::Failed { .. });
        let card = if refused { self.refused(card) } else { card };
        self.compose_tappable_card(ui, card, DeviceAction::OpenVehicleCertificate, None);
    }

    fn refused<'a>(&self, card: Card<'a>) -> Card<'a> {
        let colors = self.theme.colors;
        Card {
            mark: self.icons.alert,
            container: colors.error_container,
            title_color: colors.on_error_container,
            detail_color: colors.on_error_container,
            disc: colors.error,
            on_disc: colors.on_error,
            ..card
        }
    }

    fn compose_tappable_card(
        &self,
        ui: &mut Ui,
        card: Card<'_>,
        action: DeviceAction,
        accessible_name: Option<&str>,
    ) {
        let button = Modifier::new()
            .tag(Part::Control(action.clone()).tag())
            .fill_max_width()
            .then(card.surface())
            .then(state_layer(card.title_color, ROW_CORNERS));
        let button = match accessible_name {
            Some(name) => button.accessible_name(name),
            None => button,
        };
        ui.button(button, self.taps.on(action), |ui| {
            self.compose_card(ui, card, Modifier::new());
        });
    }

    fn compose_card(&self, ui: &mut Ui, card: Card<'_>, surface: Modifier) {
        let (icon, touch) = (self.theme.spacing.icon, self.theme.spacing.touch);
        let row = surface
            .fill_max_width()
            .min_size(Dp::ZERO, ROW_MINIMUM)
            .insets(Insets {
                top: ROW_VERTICAL,
                right: ROW_END,
                bottom: ROW_VERTICAL,
                left: ROW_START,
            })
            .align_items(Align::Center)
            .gap(ROW_CONTENT_GAP);
        ui.row(row, |ui| {
            let mark = disc(icon, touch, card.disc);
            compose_icon(ui, card.mark, icon, card.on_disc, mark);
            let lines = Modifier::new().weight(1.0).gap(ROW_LINES_GAP);
            ui.column(lines, |ui| {
                let typography = self.theme.typography;
                let title = typography.title_medium;
                compose_text(ui, card.title, title, card.title_color, Modifier::new());
                if let Some(detail) = card.detail {
                    let style = typography
                        .label_medium
                        .with_tracking(Sp::new(ROW_DETAIL_TRACKING));
                    compose_text(ui, detail, style, card.detail_color, Modifier::new());
                }
            });
            if let Some(trailing) = card.trailing {
                let color = self.theme.colors.on_surface_variant;
                compose_icon(ui, trailing, icon, color, Modifier::new());
            }
        });
    }
}

#[derive(Clone, Copy)]
struct Card<'a> {
    mark: &'static Icon,
    title: &'a str,
    detail: Option<&'a str>,
    trailing: Option<&'static Icon>,
    container: Color,
    title_color: Color,
    detail_color: Color,
    disc: Color,
    on_disc: Color,
}

impl Card<'_> {
    fn surface(&self) -> Modifier {
        Modifier::new().clip(ROW_CORNERS).background(self.container)
    }
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
enum RowKey {
    LiveStatus,
    Slot(usize),
}

const fn row_key(place: usize, row: Option<&Row<'_>>) -> RowKey {
    match row {
        Some(Row::LiveStatus(_)) => RowKey::LiveStatus,
        _ => RowKey::Slot(place),
    }
}
