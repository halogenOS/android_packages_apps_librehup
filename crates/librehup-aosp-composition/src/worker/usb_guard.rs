// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_aosp_host::Reply;
use librehup_usb_transport::{UsbCable, UsbVehicleAttach, UsbVehicleIdentity};

use super::Worker;
use crate::remembered_usb_vehicles_file::{RememberedUsbVehiclesFile, RememberedUsbVehiclesStore};
use crate::usb_guard::{UsbAttachDecision, UsbCableEffect, UsbConfirmDecision};
use crate::{CompositionError, Event};

pub(crate) enum UsbGuardMessage {
    Present(UsbVehicleIdentity),
    Attached(UsbVehicleAttach),
    ApprovedByUser(UsbVehicleIdentity),
    Confirm {
        identity: UsbVehicleIdentity,
        reply: Reply<Result<(), CompositionError>>,
    },
    Dismiss,
    OpenCurrent(Reply<Result<(), CompositionError>>),
}

impl Worker {
    pub(super) fn usb_guard_message(&mut self, message: UsbGuardMessage) {
        match message {
            UsbGuardMessage::Present(identity) => {
                self.usb_guard.on_usb_present(identity);
            }
            UsbGuardMessage::Attached(attach) => self.usb_vehicle_attached(attach),
            UsbGuardMessage::ApprovedByUser(identity) => {
                if self.usb_guard.on_usb_approved_by_user(&identity)
                    == UsbCableEffect::ClearConfirmation
                {
                    self.emit(Event::UsbVehicleConfirmationCleared);
                }
                self.remember_usb_vehicle(identity);
            }
            UsbGuardMessage::Confirm { identity, reply } => {
                reply.send(self.confirm_usb_vehicle(&identity));
            }
            UsbGuardMessage::Dismiss => {
                self.usb_guard.on_dismiss();
            }
            UsbGuardMessage::OpenCurrent(reply) => {
                reply.send(self.open_current_usb_vehicle());
            }
        }
    }

    pub(super) fn usb_guard_cable_changed(&mut self, cable: UsbCable) {
        if self.usb_guard.on_usb_cable_changed(cable) == UsbCableEffect::ClearConfirmation {
            self.emit(Event::UsbVehicleConfirmationCleared);
        }
    }

    pub(super) fn usb_guard_device_lock_changed(&mut self, locked: bool) {
        if !locked && self.usb_guard.has_pending_unknown() {
            self.ensure_remembered_usb_vehicles();
        }
        let store = self.remembered_usb_vehicles.as_ref();
        if let Some(identity) = self
            .usb_guard
            .on_device_lock_changed(locked, |id| store.is_some_and(|s| s.contains(id)))
        {
            self.emit(Event::UsbVehicleConfirmationNeeded(identity));
        }
    }

    fn usb_vehicle_attached(&mut self, attach: UsbVehicleAttach) {
        self.sync_live_device_lock();
        let remembered = self.is_usb_vehicle_remembered(&attach.identity);
        let device_locked = self.security.device_locked();
        match self.usb_guard.on_usb_attached(
            attach.identity,
            attach.approval,
            remembered,
            device_locked,
        ) {
            UsbAttachDecision::OpenAttached(identity) => {
                if let Err(error) = librehup_usb_transport::open_attached(&identity) {
                    self.emit(Event::CompositionFailed(CompositionError::OpenUsb(error)));
                }
            }
            UsbAttachDecision::PromptUser(identity) => {
                self.emit(Event::UsbVehicleConfirmationNeeded(identity));
            }
            UsbAttachDecision::Ignore => {}
        }
    }

    fn confirm_usb_vehicle(
        &mut self,
        identity: &UsbVehicleIdentity,
    ) -> Result<(), CompositionError> {
        match self.usb_guard.on_confirm(identity) {
            UsbConfirmDecision::OpenAttached => {
                self.remember_usb_vehicle(identity.clone());
                librehup_usb_transport::open_attached(identity).map_err(CompositionError::OpenUsb)
            }
            UsbConfirmDecision::NeedsApproval => {
                self.emit(Event::UsbCable(self.usb_guard.cable()));
                Ok(())
            }
            UsbConfirmDecision::NotAttached => {
                self.emit(Event::UsbVehicleConfirmationCleared);
                Ok(())
            }
        }
    }

    fn open_current_usb_vehicle(&mut self) -> Result<(), CompositionError> {
        let Some(identity) = self.usb_guard.on_manual_open() else {
            return Ok(());
        };
        self.remember_usb_vehicle(identity.clone());
        librehup_usb_transport::open_attached(&identity).map_err(CompositionError::OpenUsb)
    }

    fn ensure_remembered_usb_vehicles(&mut self) {
        if self.remembered_usb_vehicles.is_none() {
            let file = match RememberedUsbVehiclesFile::locate() {
                Ok(file) => file,
                Err(error) => {
                    self.emit(Event::CompositionFailed(
                        CompositionError::LocateRememberedUsbVehicles(error),
                    ));
                    return;
                }
            };
            let (store, failure) = RememberedUsbVehiclesStore::load(file);
            if let Some(failure) = failure {
                self.emit(Event::RememberedUsbVehiclesFailed(failure));
            }
            self.remembered_usb_vehicles = Some(store);
        }
    }

    fn is_usb_vehicle_remembered(&mut self, identity: &UsbVehicleIdentity) -> bool {
        self.ensure_remembered_usb_vehicles();
        self.remembered_usb_vehicles
            .as_ref()
            .is_some_and(|store| store.contains(identity))
    }

    fn remember_usb_vehicle(&mut self, identity: UsbVehicleIdentity) {
        self.ensure_remembered_usb_vehicles();
        let Some(store) = self.remembered_usb_vehicles.as_mut() else {
            return;
        };
        if let Err(failure) = store.remember(identity) {
            self.emit(Event::RememberedUsbVehiclesFailed(failure));
        }
    }
}
