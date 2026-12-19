// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_usb_transport::{UsbCable, UsbVehicleIdentity, VehicleApproval};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum UsbAttachDecision {
    OpenAttached(UsbVehicleIdentity),
    PromptUser(UsbVehicleIdentity),
    Ignore,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum UsbCableEffect {
    Unchanged,
    ClearConfirmation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum UsbConfirmDecision {
    OpenAttached,
    NeedsApproval,
    NotAttached,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct PendingUnknown {
    identity: UsbVehicleIdentity,
    prompted: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct UsbGuard {
    cable: UsbCable,
    current_attached: Option<UsbVehicleIdentity>,
    pending_unknown: Option<PendingUnknown>,
}

impl UsbGuard {
    #[must_use]
    pub(crate) const fn new() -> Self {
        Self {
            cable: UsbCable::Detached,
            current_attached: None,
            pending_unknown: None,
        }
    }

    #[must_use]
    pub(crate) const fn cable(&self) -> UsbCable {
        self.cable
    }

    #[must_use]
    pub(crate) const fn has_pending_unknown(&self) -> bool {
        self.pending_unknown.is_some()
    }

    pub(crate) fn on_usb_present(&mut self, identity: UsbVehicleIdentity) {
        self.current_attached = Some(identity);
    }

    pub(crate) fn on_usb_attached(
        &mut self,
        identity: UsbVehicleIdentity,
        approval: VehicleApproval,
        remembered: bool,
        device_locked: bool,
    ) -> UsbAttachDecision {
        let effective_approval = match (approval, self.cable) {
            (VehicleApproval::Needed, UsbCable::Vehicle(VehicleApproval::Refused)) => {
                VehicleApproval::Refused
            }
            _ => approval,
        };
        self.cable = UsbCable::Vehicle(effective_approval);
        self.current_attached = Some(identity.clone());
        if remembered {
            self.pending_unknown = None;
            return match effective_approval {
                VehicleApproval::Granted => UsbAttachDecision::OpenAttached(identity),
                VehicleApproval::Needed | VehicleApproval::Refused => UsbAttachDecision::Ignore,
            };
        }
        if device_locked {
            self.pending_unknown = Some(PendingUnknown {
                identity,
                prompted: false,
            });
            UsbAttachDecision::Ignore
        } else {
            self.pending_unknown = Some(PendingUnknown {
                identity: identity.clone(),
                prompted: true,
            });
            UsbAttachDecision::PromptUser(identity)
        }
    }

    pub(crate) fn on_usb_approved_by_user(
        &mut self,
        identity: &UsbVehicleIdentity,
    ) -> UsbCableEffect {
        self.current_attached = Some(identity.clone());
        let matches_pending = self
            .pending_unknown
            .as_ref()
            .is_some_and(|pending| &pending.identity == identity);
        if !matches_pending {
            return UsbCableEffect::Unchanged;
        }
        let was_prompted = self
            .pending_unknown
            .take()
            .is_some_and(|pending| pending.prompted);
        if was_prompted {
            UsbCableEffect::ClearConfirmation
        } else {
            UsbCableEffect::Unchanged
        }
    }

    pub(crate) fn on_manual_open(&mut self) -> Option<UsbVehicleIdentity> {
        if self.cable != UsbCable::Vehicle(VehicleApproval::Granted) {
            return None;
        }
        let identity = self.current_attached.clone()?;
        if self
            .pending_unknown
            .as_ref()
            .is_some_and(|pending| pending.identity == identity)
        {
            self.pending_unknown = None;
        }
        Some(identity)
    }

    pub(crate) fn on_device_lock_changed(
        &mut self,
        locked: bool,
        is_remembered: impl FnOnce(&UsbVehicleIdentity) -> bool,
    ) -> Option<UsbVehicleIdentity> {
        if locked {
            return None;
        }
        let pending = self.pending_unknown.as_mut()?;
        if pending.prompted {
            return None;
        }
        if is_remembered(&pending.identity) {
            self.pending_unknown = None;
            return None;
        }
        pending.prompted = true;
        Some(pending.identity.clone())
    }

    pub(crate) fn on_usb_cable_changed(&mut self, cable: UsbCable) -> UsbCableEffect {
        self.cable = cable;
        match cable {
            UsbCable::Detached | UsbCable::HostOnly => {
                self.current_attached = None;
                let was_prompted = self
                    .pending_unknown
                    .take()
                    .is_some_and(|pending| pending.prompted);
                if was_prompted {
                    UsbCableEffect::ClearConfirmation
                } else {
                    UsbCableEffect::Unchanged
                }
            }
            UsbCable::Vehicle(_) => UsbCableEffect::Unchanged,
        }
    }

    pub(crate) fn on_confirm(&mut self, identity: &UsbVehicleIdentity) -> UsbConfirmDecision {
        let matches_pending = self
            .pending_unknown
            .as_ref()
            .is_some_and(|pending| &pending.identity == identity);
        if matches_pending {
            self.pending_unknown = None;
        }
        if self.current_attached.as_ref() != Some(identity) {
            return UsbConfirmDecision::NotAttached;
        }
        match self.cable {
            UsbCable::Vehicle(VehicleApproval::Granted) => UsbConfirmDecision::OpenAttached,
            UsbCable::Vehicle(VehicleApproval::Needed | VehicleApproval::Refused) => {
                UsbConfirmDecision::NeedsApproval
            }
            UsbCable::Detached | UsbCable::HostOnly => UsbConfirmDecision::NotAttached,
        }
    }

    pub(crate) fn on_dismiss(&mut self) {
        self.pending_unknown = None;
    }
}

#[cfg(test)]
mod tests {
    use librehup_usb_transport::{UsbCable, UsbVehicleIdentity, VehicleApproval};

    use super::{UsbAttachDecision, UsbCableEffect, UsbConfirmDecision, UsbGuard};

    fn car(serial: &str) -> UsbVehicleIdentity {
        UsbVehicleIdentity::new(
            "MotorWorks",
            "Touring",
            Some(format!("Roadster Unit {serial}")),
            Some("1.0".to_owned()),
            Some(serial.to_owned()),
        )
    }

    #[test]
    fn remembered_granted_vehicle_opens_whether_locked_or_unlocked() {
        let mut guard = UsbGuard::new();
        let identity = car("A");

        assert_eq!(
            guard.on_usb_attached(identity.clone(), VehicleApproval::Granted, true, true),
            UsbAttachDecision::OpenAttached(identity.clone())
        );
        assert_eq!(guard.current_attached.as_ref(), Some(&identity));

        assert_eq!(
            guard.on_usb_attached(identity.clone(), VehicleApproval::Granted, true, false),
            UsbAttachDecision::OpenAttached(identity)
        );
    }

    #[test]
    fn remembered_unapproved_vehicle_is_ignored_without_prompt() {
        let mut guard = UsbGuard::new();
        let identity = car("A");

        assert_eq!(
            guard.on_usb_attached(identity.clone(), VehicleApproval::Needed, true, false),
            UsbAttachDecision::Ignore
        );
        assert_eq!(guard.on_device_lock_changed(false, |_| true), None);

        assert_eq!(
            guard.on_usb_attached(identity, VehicleApproval::Refused, true, false),
            UsbAttachDecision::Ignore
        );
    }

    #[test]
    fn unremembered_vehicle_never_opens_while_locked() {
        let mut guard = UsbGuard::new();
        let identity = car("RENTAL");

        guard.on_usb_present(identity.clone());
        assert_eq!(
            guard.on_usb_cable_changed(UsbCable::Vehicle(VehicleApproval::Granted)),
            UsbCableEffect::Unchanged
        );
        for approval in [
            VehicleApproval::Granted,
            VehicleApproval::Needed,
            VehicleApproval::Refused,
        ] {
            assert_eq!(
                guard.on_usb_attached(identity.clone(), approval, false, true),
                UsbAttachDecision::Ignore
            );
            assert!(guard.has_pending_unknown());
            assert_eq!(guard.on_device_lock_changed(true, |_| false), None);
        }
    }

    #[test]
    fn unknown_vehicle_while_locked_is_ignored_then_prompts_once_unlocked() {
        let mut guard = UsbGuard::new();
        let identity = car("RENTAL");

        assert_eq!(
            guard.on_usb_attached(identity.clone(), VehicleApproval::Granted, false, true),
            UsbAttachDecision::Ignore
        );
        assert!(guard.has_pending_unknown());
        assert_eq!(guard.current_attached.as_ref(), Some(&identity));

        assert_eq!(guard.on_device_lock_changed(true, |_| false), None);
        assert_eq!(
            guard.on_device_lock_changed(false, |_| false),
            Some(identity)
        );
        assert_eq!(guard.on_device_lock_changed(true, |_| false), None);
        assert_eq!(guard.on_device_lock_changed(false, |_| false), None);
    }

    #[test]
    fn unknown_vehicle_while_unlocked_prompts_immediately_without_opening() {
        let mut guard = UsbGuard::new();
        let identity = car("PASSENGER");

        assert_eq!(
            guard.on_usb_attached(identity.clone(), VehicleApproval::Granted, false, false),
            UsbAttachDecision::PromptUser(identity)
        );
        assert_eq!(guard.on_device_lock_changed(false, |_| false), None);
    }

    #[test]
    fn detach_while_locked_cancels_deferred_prompt_without_clearing_unshown_ui() {
        let mut guard = UsbGuard::new();
        let identity = car("LOCKED");

        assert_eq!(
            guard.on_usb_attached(identity, VehicleApproval::Granted, false, true),
            UsbAttachDecision::Ignore
        );
        assert_eq!(
            guard.on_usb_cable_changed(UsbCable::Detached),
            UsbCableEffect::Unchanged
        );
        assert!(!guard.has_pending_unknown());
        assert_eq!(guard.current_attached, None);
        assert_eq!(guard.on_device_lock_changed(false, |_| false), None);
    }

    #[test]
    fn detach_or_host_only_while_prompted_clears_confirmation_and_attached_identity() {
        let mut guard = UsbGuard::new();
        let identity = car("PROMPTED");

        assert_eq!(
            guard.on_usb_attached(identity.clone(), VehicleApproval::Granted, false, false),
            UsbAttachDecision::PromptUser(identity.clone())
        );
        assert_eq!(
            guard.on_usb_cable_changed(UsbCable::Detached),
            UsbCableEffect::ClearConfirmation
        );
        assert_eq!(guard.current_attached, None);

        assert_eq!(
            guard.on_usb_attached(identity.clone(), VehicleApproval::Needed, false, false),
            UsbAttachDecision::PromptUser(identity)
        );
        assert_eq!(
            guard.on_usb_cable_changed(UsbCable::HostOnly),
            UsbCableEffect::ClearConfirmation
        );
        assert_eq!(guard.current_attached, None);
    }

    #[test]
    fn confirm_opens_when_granted_or_requests_approval_when_needed() {
        let mut guard = UsbGuard::new();
        let granted = car("GRANTED");

        assert_eq!(
            guard.on_usb_attached(granted.clone(), VehicleApproval::Granted, false, false),
            UsbAttachDecision::PromptUser(granted.clone())
        );
        assert_eq!(guard.on_confirm(&granted), UsbConfirmDecision::OpenAttached);
        assert_eq!(guard.on_device_lock_changed(false, |_| false), None);

        let needed = car("NEEDED");
        assert_eq!(
            guard.on_usb_attached(needed.clone(), VehicleApproval::Needed, false, false),
            UsbAttachDecision::PromptUser(needed.clone())
        );
        assert_eq!(guard.on_confirm(&needed), UsbConfirmDecision::NeedsApproval);
        assert_eq!(guard.cable(), UsbCable::Vehicle(VehicleApproval::Needed));
    }

    #[test]
    fn confirm_for_stale_or_detached_vehicle_does_not_open_current_vehicle() {
        let mut guard = UsbGuard::new();
        let first = car("FIRST");
        let second = car("SECOND");

        assert_eq!(
            guard.on_usb_attached(first.clone(), VehicleApproval::Granted, false, false),
            UsbAttachDecision::PromptUser(first.clone())
        );
        assert_eq!(
            guard.on_usb_cable_changed(UsbCable::Detached),
            UsbCableEffect::ClearConfirmation
        );
        assert_eq!(guard.on_confirm(&first), UsbConfirmDecision::NotAttached);

        assert_eq!(
            guard.on_usb_attached(second.clone(), VehicleApproval::Granted, false, false),
            UsbAttachDecision::PromptUser(second.clone())
        );
        assert_eq!(guard.on_confirm(&first), UsbConfirmDecision::NotAttached);
        assert_eq!(guard.on_confirm(&second), UsbConfirmDecision::OpenAttached);
    }

    #[test]
    fn dismiss_keeps_attached_identity_for_manual_connect_and_suppresses_reprompt() {
        let mut guard = UsbGuard::new();
        let identity = car("CHARGING");

        assert_eq!(
            guard.on_usb_attached(identity.clone(), VehicleApproval::Granted, false, false),
            UsbAttachDecision::PromptUser(identity.clone())
        );
        guard.on_dismiss();
        assert_eq!(guard.current_attached.as_ref(), Some(&identity));
        assert_eq!(guard.on_manual_open(), Some(identity.clone()));
        assert_eq!(guard.on_device_lock_changed(true, |_| false), None);
        assert_eq!(guard.on_device_lock_changed(false, |_| false), None);
        assert_eq!(
            guard.on_usb_cable_changed(UsbCable::Detached),
            UsbCableEffect::Unchanged
        );

        assert_eq!(
            guard.on_usb_attached(identity.clone(), VehicleApproval::Granted, false, false),
            UsbAttachDecision::PromptUser(identity)
        );
    }

    #[test]
    fn manual_open_requires_granted_cable_and_present_identity() {
        let mut guard = UsbGuard::new();
        let identity = car("STARTUP");

        assert_eq!(guard.on_manual_open(), None);
        guard.on_usb_present(identity.clone());
        assert_eq!(guard.on_manual_open(), None);
        assert_eq!(
            guard.on_usb_cable_changed(UsbCable::Vehicle(VehicleApproval::Needed)),
            UsbCableEffect::Unchanged
        );
        assert_eq!(guard.on_manual_open(), None);
        assert_eq!(
            guard.on_usb_cable_changed(UsbCable::Vehicle(VehicleApproval::Granted)),
            UsbCableEffect::Unchanged
        );
        assert_eq!(guard.on_manual_open(), Some(identity));
    }

    #[test]
    fn approval_by_user_clears_matching_prompt() {
        let mut guard = UsbGuard::new();
        let identity = car("APPROVED");

        assert_eq!(
            guard.on_usb_attached(identity.clone(), VehicleApproval::Needed, false, false),
            UsbAttachDecision::PromptUser(identity.clone())
        );
        assert_eq!(
            guard.on_usb_approved_by_user(&identity),
            UsbCableEffect::ClearConfirmation
        );
        assert!(!guard.has_pending_unknown());
        assert_eq!(
            guard.on_usb_approved_by_user(&identity),
            UsbCableEffect::Unchanged
        );
    }

    #[test]
    fn unlock_does_not_prompt_if_pending_vehicle_was_remembered_before_unlock() {
        let mut guard = UsbGuard::new();
        let identity = car("REMEMBERED_LATER");

        assert_eq!(
            guard.on_usb_attached(identity, VehicleApproval::Granted, false, true),
            UsbAttachDecision::Ignore
        );
        assert_eq!(guard.on_device_lock_changed(false, |_| true), None);
    }
}
