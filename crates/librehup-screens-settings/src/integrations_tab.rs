// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::Ui;
use librehup_settings_core::{
    IntegrationsAction, IntegrationsStatus, MediaAccess, VehicleCertificateState,
};

use crate::Page;
use crate::action::SettingsAction;
use crate::part::Part;
use crate::rows::{Item, RowList, Trailing};

impl Page<'_> {
    pub(crate) fn compose_integrations(&self, ui: &mut Ui, status: IntegrationsStatus) {
        let mut rows = RowList::new(self);
        rows.row(ui, |page, ui| {
            let access = status.media_access;
            let trailing = (access == Some(MediaAccess::NotGranted)).then(|| Trailing::Text {
                label: page.words.notify_device,
                tag: Part::NotifyDevice.tag(),
                action: SettingsAction::Integrations(
                    IntegrationsAction::NotifyDeviceForMediaAccess,
                ),
            });
            page.compose_item_row(
                ui,
                Item {
                    mark: None,
                    leading: None,
                    label: page.words.notifications,
                    status: access.map(|access| page.words.media_access(access)),
                    tag: Part::Notifications.tag(),
                    tap: None,
                    selected: false,
                    trailing,
                },
            );
        });
        rows.row(ui, |page, ui| {
            let certificate = status.vehicle_certificate;
            page.compose_item_row(
                ui,
                Item {
                    mark: None,
                    leading: None,
                    label: page.words.vehicle_certificate,
                    status: certificate.map(|state| page.words.vehicle_certificate_state(state)),
                    tag: Part::VehicleCertificate.tag(),
                    tap: None,
                    selected: false,
                    trailing: certificate.and_then(|state| page.certificate_button(state)),
                },
            );
        });
    }

    fn certificate_button(&self, state: VehicleCertificateState) -> Option<Trailing> {
        if state.can_check_for_update() {
            Some(Trailing::Text {
                label: self.words.check_for_update,
                tag: Part::CheckVehicleCertificate.tag(),
                action: SettingsAction::Integrations(IntegrationsAction::CheckVehicleCertificate),
            })
        } else if matches!(
            state,
            VehicleCertificateState::Needed
                | VehicleCertificateState::Declined
                | VehicleCertificateState::RejectedByVehicle {
                    updates_allowed: false
                }
        ) {
            Some(Trailing::Hint {
                label: self.words.set_up_on_device,
                tag: Part::SetUpOnDevice.tag(),
            })
        } else {
            None
        }
    }
}
