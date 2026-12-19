// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use librehup_aap_identity::CertificateFailure;
use librehup_permissions::{Grant, Refusal};
use librehup_projection_api::{
    PixelAspectRatio, ProjectionMode, SessionId, VehicleDisplay, VehicleScreen,
};
use librehup_screens_device::{
    AppAccessStatus, AutomaticStart, Connecting, Connection, ConnectionStart, DeviceAction,
    IdleSurroundings, ManagedAppsState, NearbyDevicesAsk, SafeModeStatus, SecuritySettingsStatus,
    UsbApproval, VehicleCertificate,
};
use librehup_settings_core::{
    AppAccess, AppAccessKey, AppAccessPolicy, ConnectionSecuritySettings, ManagedApp,
    NotificationAccessStatus, NotificationContentMode, NotificationSettings, TimeOfDay,
};
use librehup_usb_transport::{UsbCable, VehicleApproval};
use librehup_wireless_transport::{
    BluetoothAddress, FailureReason, PairedVehicle, VehicleName, WirelessStage,
};
use librehup_wireless_wait::{WaitEnd, WaitRefusal, WaitShown};

use super::{
    Command, DeviceModel, DeviceNotificationsState, Fact, LocalClock, NotificationSettingsStatus,
    SafeModeConnect, VehicleCertificateCommand,
};

const UNREACHABLE: CertificateFailure = CertificateFailure::NetworkUnreachable;

struct FixedClock(Option<TimeOfDay>);

struct ClockUnreadable;

impl LocalClock for FixedClock {
    type Error = ClockUnreadable;

    fn time_of_day(&self) -> Result<TimeOfDay, Self::Error> {
        self.0.ok_or(ClockUnreadable)
    }
}

const SESSION: SessionId = SessionId::new(3);

const IDLE: IdleSurroundings = IdleSurroundings {
    usb: UsbCable::Detached,
    automatic_start: AutomaticStart::Available,
    vehicle_certificate: VehicleCertificate::Needed {
        updates_allowed: false,
        rejected_by_vehicle: false,
    },
    remembered_vehicle: None,
};

fn idle_with(usb: UsbCable) -> Connection {
    Connection::NotConnected(IdleSurroundings { usb, ..IDLE })
}

fn idle_remembering(vehicle: &PairedVehicle) -> Connection {
    Connection::NotConnected(IdleSurroundings {
        remembered_vehicle: Some(vehicle.clone()),
        ..IDLE
    })
}

fn vehicle(name: Option<&str>, last_octet: &str) -> PairedVehicle {
    match BluetoothAddress::new(["02:00:00:00:00:", last_octet].concat()) {
        Ok(address) => PairedVehicle {
            name: name.and_then(|name| VehicleName::new(name.to_owned())),
            address,
        },
        Err(error) => panic!("invalid test address: {error}"),
    }
}

fn time(hour: u8, minute: u8) -> TimeOfDay {
    TimeOfDay::new(hour, minute).unwrap_or_else(|error| panic!("invalid test time: {error}"))
}

fn model(time: Option<TimeOfDay>) -> DeviceModel<FixedClock> {
    DeviceModel::new(FixedClock(time))
}

fn connecting(vehicle: &PairedVehicle, time: Option<TimeOfDay>) -> DeviceModel<FixedClock> {
    let mut model = model(time);
    assert_eq!(
        model.act(DeviceAction::ConnectWirelessly),
        Some(Command::ListPairedVehicles)
    );
    assert_eq!(
        model.apply(Fact::VehiclesListed(vec![vehicle.clone()])),
        None
    );
    assert_eq!(
        model.act(DeviceAction::ChooseVehicle(vehicle.address.clone())),
        Some(Command::Connect(vehicle.clone()))
    );
    assert_eq!(model.apply(Fact::ConnectStarted(vehicle.clone())), None);
    assert_eq!(model.apply(Fact::RememberedVehicle(vehicle.clone())), None);
    model
}

fn shown(vehicle: &PairedVehicle, shown: WaitShown) -> Fact {
    Fact::WaitShown {
        vehicle: vehicle.clone(),
        shown: Some(shown),
    }
}

fn connected(vehicle: &PairedVehicle) -> Fact {
    Fact::WirelessConnected {
        vehicle: vehicle.clone(),
        session: SESSION,
    }
}

fn screen(width: u32, height: u32) -> Option<VehicleScreen> {
    (NonZeroU32::new(width).zip(NonZeroU32::new(height)))
        .zip(PixelAspectRatio::new(1.0).ok())
        .map(|((width, height), pixel_aspect_ratio)| VehicleScreen {
            width,
            height,
            pixel_aspect_ratio,
        })
}

#[test]
fn a_wireless_connection_runs_from_the_vehicle_list_to_the_vehicle_screen() {
    let wagon = vehicle(Some("Wagon"), "01");
    let since = time(14, 32);
    let mut model = connecting(&wagon, Some(since));
    assert_eq!(
        model.connection(),
        Connection::Connecting(Connecting::wireless(
            wagon.clone(),
            WirelessStage::Bluetooth
        ))
    );

    let _no_command = model.apply(shown(
        &wagon,
        WaitShown::Connecting(WirelessStage::VehicleWifiStart),
    ));
    assert_eq!(
        model.connection(),
        Connection::Connecting(Connecting::wireless(
            wagon.clone(),
            WirelessStage::VehicleWifiStart
        ))
    );

    for fact in [
        shown(&wagon, WaitShown::Projecting),
        connected(&wagon),
        Fact::VehicleReached(SESSION),
        Fact::VehicleDisplayChanged {
            session: SESSION,
            display: VehicleDisplay::OwnScreen,
        },
    ] {
        assert_eq!(model.apply(fact), None);
    }
    let Some(reported) = screen(1280, 720) else {
        panic!("the test screen has no area");
    };
    let _no_command = model.apply(Fact::VehicleScreenReported {
        session: SESSION,
        screen: reported,
    });
    assert_eq!(
        model.connection(),
        Connection::Connected {
            start: ConnectionStart::Wireless(wagon),
            since: Some(since),
            display: VehicleDisplay::OwnScreen,
            screen: Some(reported),
        }
    );
}

#[test]
fn facts_about_another_operation_leave_the_connection_alone() {
    let wagon = vehicle(Some("Wagon"), "01");
    let mut model = connecting(&wagon, None);
    let shown = model.connection();
    let revision = model.revision();

    for fact in [
        Fact::VehicleReached(SESSION),
        Fact::SessionEnded(SESSION),
        Fact::VehicleDisplayChanged {
            session: SESSION,
            display: VehicleDisplay::Device,
        },
    ] {
        assert_eq!(model.apply(fact), None);
    }

    assert_eq!(model.connection(), shown);
    assert_eq!(model.revision(), revision);
}

#[test]
fn a_stop_ends_the_connection_at_once_and_its_late_events_change_nothing() {
    let wagon = vehicle(None, "01");
    let mut model = connecting(&wagon, None);
    for fact in [connected(&wagon), Fact::VehicleReached(SESSION)] {
        assert_eq!(model.apply(fact), None);
    }

    assert_eq!(model.act(DeviceAction::StopConnection), Some(Command::Stop));
    assert_eq!(model.apply(Fact::Stopped), None);
    assert_eq!(model.connection(), idle_remembering(&wagon));

    assert_eq!(model.apply(Fact::SessionFailed(SESSION)), None);
    assert_eq!(model.connection(), idle_remembering(&wagon));
}

#[test]
fn a_connected_vehicle_without_a_readable_clock_shows_no_time() {
    let wagon = vehicle(None, "01");
    let mut model = connecting(&wagon, None);
    for fact in [connected(&wagon), Fact::VehicleReached(SESSION)] {
        assert_eq!(model.apply(fact), None);
    }

    assert_eq!(
        model.connection(),
        Connection::Connected {
            start: ConnectionStart::Wireless(wagon),
            since: None,
            display: VehicleDisplay::Device,
            screen: None,
        }
    );
}

#[test]
fn an_attached_vehicle_gets_consent_and_connects_over_usb() {
    let since = time(8, 5);
    let mut model = model(Some(since));

    assert_eq!(
        model.apply(Fact::StreamAttached {
            session: SESSION,
            connecting: Connecting::usb(),
        }),
        Some(Command::Consent(SESSION))
    );
    assert_eq!(
        model.connection(),
        Connection::Connecting(Connecting::usb())
    );
    assert_eq!(model.apply(Fact::VehicleReached(SESSION)), None);
    assert_eq!(
        model.connection(),
        Connection::Connected {
            start: ConnectionStart::Usb,
            since: Some(since),
            display: VehicleDisplay::Device,
            screen: None,
        }
    );
    assert_eq!(model.apply(Fact::SessionEnded(SESSION)), None);
    assert_eq!(model.connection(), Connection::NotConnected(IDLE));
}

#[test]
fn an_attached_vehicle_waits_while_another_connection_runs() {
    let wagon = vehicle(None, "01");
    let mut model = connecting(&wagon, None);
    let shown = model.connection();

    assert_eq!(
        model.apply(Fact::StreamAttached {
            session: SESSION,
            connecting: Connecting::usb(),
        }),
        None
    );
    assert_eq!(model.connection(), shown);
}

#[test]
fn a_wait_that_needs_a_person_shows_the_reason_at_the_stage_under_way() {
    let wagon = vehicle(None, "01");
    let mut model = connecting(&wagon, None);
    let _no_command = model.apply(shown(
        &wagon,
        WaitShown::Connecting(WirelessStage::WifiJoin),
    ));

    let _no_command = model.apply(Fact::WaitEnded(WaitEnd::NeedsPerson(
        FailureReason::VpnCoversVehicle,
    )));
    assert_eq!(
        model.connection(),
        Connection::Failed {
            reason: FailureReason::VpnCoversVehicle,
            stage: Some(WirelessStage::WifiJoin),
            remembered_vehicle: Some(wagon.clone()),
        }
    );
    assert_eq!(
        model.act(DeviceAction::OpenVpnSettings),
        Some(Command::OpenVpnSettings)
    );
    assert_eq!(
        model.act(DeviceAction::ConnectWirelessly),
        Some(Command::Connect(wagon.clone()))
    );
    assert_eq!(
        model.act(DeviceAction::ChooseAnotherVehicle),
        Some(Command::ListPairedVehicles)
    );
}

#[test]
fn a_wait_that_only_listens_shows_not_connected() {
    let wagon = vehicle(Some("Wagon"), "01");
    let mut model = connecting(&wagon, None);

    assert_eq!(model.apply(shown(&wagon, WaitShown::Listening)), None);

    assert_eq!(model.connection(), idle_remembering(&wagon));
}

#[test]
fn a_wait_the_vehicle_started_by_itself_is_shown_from_the_idle_screen_once_it_connects() {
    let wagon = vehicle(Some("Wagon"), "01");
    let mut model = model(None);
    let _no_command = model.apply(shown(&wagon, WaitShown::Listening));
    assert_eq!(model.connection(), Connection::NotConnected(IDLE));

    let _no_command = model.apply(shown(
        &wagon,
        WaitShown::Connecting(WirelessStage::Bluetooth),
    ));

    assert_eq!(
        model.connection(),
        Connection::Connecting(Connecting::wireless(
            wagon.clone(),
            WirelessStage::Bluetooth
        ))
    );
    assert_eq!(model.act(DeviceAction::StopConnection), Some(Command::Stop));
}

#[test]
fn listening_clears_environmental_blockers_and_keeps_other_failures_on_screen() {
    let wagon = vehicle(None, "01");
    for blocker in [
        FailureReason::BluetoothOff,
        FailureReason::PermissionMissing,
    ] {
        let mut model = connecting(&wagon, None);
        assert_eq!(model.apply(Fact::WaitEnded(WaitEnd::Failed(blocker))), None);

        assert_eq!(model.apply(shown(&wagon, WaitShown::Listening)), None);

        assert_eq!(model.connection(), idle_remembering(&wagon), "{blocker:?}");
    }
    for reason in [
        FailureReason::VpnCoversVehicle,
        FailureReason::VpnRequired,
        FailureReason::VehicleNotPaired,
        FailureReason::CheckDevice,
        FailureReason::SetupUnsupported,
        FailureReason::ConnectionFailed,
        FailureReason::WifiNotJoined,
        FailureReason::VehicleWifiNotStarted,
        FailureReason::VehicleWifiDisabled,
        FailureReason::ProjectionAlreadyStarted,
    ] {
        let mut model = connecting(&wagon, None);
        assert_eq!(model.apply(Fact::WaitEnded(WaitEnd::Failed(reason))), None);
        let failed = model.connection();

        assert_eq!(model.apply(shown(&wagon, WaitShown::Listening)), None);

        assert_eq!(model.connection(), failed, "{reason:?}");
    }
}

#[test]
fn listening_leaves_a_request_failure_on_screen() {
    let wagon = vehicle(None, "01");
    let mut model = model(None);
    assert_eq!(
        model.apply(Fact::RequestFailed(FailureReason::ConnectionFailed)),
        None
    );
    let failed = model.connection();

    assert_eq!(model.apply(shown(&wagon, WaitShown::Listening)), None);

    assert_eq!(model.connection(), failed);
}

#[test]
fn a_wait_does_not_take_over_the_vehicle_list() {
    let wagon = vehicle(Some("Wagon"), "01");
    let mut model = model(None);
    assert_eq!(model.apply(Fact::VehiclesListed(vec![wagon.clone()])), None);
    let shown_list = model.connection();

    assert_eq!(model.apply(shown(&wagon, WaitShown::Listening)), None);

    assert_eq!(model.connection(), shown_list);
}

#[test]
fn a_passive_wait_that_ends_without_a_person_to_act_returns_to_the_idle_screen() {
    let wagon = vehicle(None, "01");
    for end in [
        WaitEnd::VehicleGone,
        WaitEnd::StoppedByUser,
        WaitEnd::Refused(WaitRefusal::AnotherConnectionActive),
        WaitEnd::Refused(WaitRefusal::BackgroundStartNotAllowed),
    ] {
        let mut model = model(None);
        assert_eq!(
            model.apply(shown(
                &wagon,
                WaitShown::Connecting(WirelessStage::Bluetooth),
            )),
            None
        );

        assert_eq!(model.apply(Fact::WaitEnded(end)), None);

        assert_eq!(model.connection(), Connection::NotConnected(IDLE));
    }
}

#[test]
fn a_failed_wait_surfaces_its_reason_at_the_stage_under_way() {
    let wagon = vehicle(Some("Wagon"), "01");
    for reason in [
        FailureReason::VehicleWifiNotStarted,
        FailureReason::WifiNotJoined,
        FailureReason::ConnectionFailed,
    ] {
        let mut model = connecting(&wagon, None);
        assert_eq!(
            model.apply(shown(
                &wagon,
                WaitShown::Connecting(WirelessStage::VehicleWifiStart),
            )),
            None
        );

        assert_eq!(model.apply(Fact::WaitEnded(WaitEnd::Failed(reason))), None);

        assert_eq!(
            model.connection(),
            Connection::Failed {
                reason,
                stage: Some(WirelessStage::VehicleWifiStart),
                remembered_vehicle: Some(wagon.clone()),
            },
            "{reason:?}"
        );
    }

    for quiet_end in [
        WaitEnd::VehicleGone,
        WaitEnd::StoppedByUser,
        WaitEnd::Refused(WaitRefusal::AnotherConnectionActive),
        WaitEnd::Refused(WaitRefusal::BackgroundStartNotAllowed),
    ] {
        let mut model = connecting(&wagon, None);
        assert_eq!(model.apply(Fact::WaitEnded(quiet_end)), None);
        assert_eq!(model.connection(), idle_remembering(&wagon));
    }
}

#[test]
fn a_wait_ended_by_a_fact_of_the_device_names_it() {
    let wagon = vehicle(None, "01");
    for (end, reason) in [
        (WaitEnd::BluetoothOff, FailureReason::BluetoothOff),
        (
            WaitEnd::Refused(WaitRefusal::NearbyDevicesNotAllowed),
            FailureReason::PermissionMissing,
        ),
        (
            WaitEnd::Refused(WaitRefusal::ServiceNotStarted),
            FailureReason::ConnectionFailed,
        ),
    ] {
        let mut model = connecting(&wagon, None);

        let _no_command = model.apply(Fact::WaitEnded(end));

        assert_eq!(
            model.connection(),
            Connection::Failed {
                reason,
                stage: Some(WirelessStage::Bluetooth),
                remembered_vehicle: Some(wagon.clone()),
            }
        );
    }
}

#[test]
fn a_failed_request_shows_its_reason() {
    let mut model = model(None);

    let _no_command = model.apply(Fact::RequestFailed(FailureReason::PermissionMissing));
    assert_eq!(
        model.connection(),
        Connection::Failed {
            reason: FailureReason::PermissionMissing,
            stage: None,
            remembered_vehicle: None,
        }
    );
    assert_eq!(
        model.act(DeviceAction::OpenAppSettings),
        Some(Command::OpenAppSettings)
    );
}

#[test]
fn paired_vehicles_are_listed_by_name_with_unnamed_vehicles_first() {
    let unnamed = vehicle(None, "09");
    let alpha = vehicle(Some("Alpha"), "02");
    let second_alpha = vehicle(Some("Alpha"), "01");
    let beta = vehicle(Some("Beta"), "03");
    let mut model = model(None);

    let _no_command = model.apply(Fact::VehiclesListed(vec![
        beta.clone(),
        alpha.clone(),
        unnamed.clone(),
        second_alpha.clone(),
    ]));
    assert_eq!(
        model.connection(),
        Connection::ChoosingVehicle {
            vehicles: vec![unnamed, second_alpha, alpha, beta],
        }
    );
    assert_eq!(model.act(DeviceAction::GoBack), None);
    assert_eq!(model.connection(), Connection::NotConnected(IDLE));
}

#[test]
fn a_tap_on_a_control_that_is_not_shown_does_nothing() {
    let mut model = model(None);
    let revision = model.revision();

    assert_eq!(model.act(DeviceAction::StopConnection), None);
    assert_eq!(model.act(DeviceAction::GoBack), None);
    assert_eq!(
        model.act(DeviceAction::ChooseVehicle(vehicle(None, "01").address)),
        None
    );
    assert_eq!(model.act(DeviceAction::ConnectOverUsb), None);
    assert_eq!(model.act(DeviceAction::ContinueUsbApproval), None);
    assert_eq!(model.act(DeviceAction::SkipUsbApproval), None);
    assert_eq!(model.revision(), revision);
}

#[test]
fn a_vehicle_on_the_cable_that_needs_approval_is_explained_before_aosp_asks() {
    let mut model = model(None);
    let needed = UsbCable::Vehicle(VehicleApproval::Needed);

    assert_eq!(model.apply(Fact::UsbCable(needed)), None);
    assert_eq!(model.connection(), idle_with(needed));
    assert_eq!(model.act(DeviceAction::ConnectOverUsb), None);
    assert_eq!(
        model.connection(),
        Connection::UsbApproval(UsbApproval::Explained)
    );
    assert_eq!(
        model.act(DeviceAction::ContinueUsbApproval),
        Some(Command::RequestUsbApproval)
    );

    let approved = UsbCable::Vehicle(VehicleApproval::Granted);
    assert_eq!(model.apply(Fact::UsbCable(approved)), None);
    assert_eq!(model.connection(), idle_with(approved));
}

#[test]
fn a_refused_approval_is_shown_until_the_cable_is_pulled_and_can_be_asked_again() {
    let mut model = model(None);
    let refused = UsbCable::Vehicle(VehicleApproval::Refused);

    let _no_command = model.apply(Fact::UsbCable(refused));
    assert_eq!(
        model.connection(),
        Connection::UsbApproval(UsbApproval::Refused)
    );
    assert_eq!(
        model.act(DeviceAction::ConnectOverUsb),
        Some(Command::RequestUsbApproval)
    );
    assert_eq!(
        model.act(DeviceAction::ConnectWirelessly),
        Some(Command::ListPairedVehicles)
    );

    let _no_command = model.apply(Fact::UsbCable(UsbCable::Detached));
    assert_eq!(model.connection(), Connection::NotConnected(IDLE));
}

#[test]
fn a_skipped_approval_returns_to_the_idle_screen() {
    let mut model = model(None);
    let needed = UsbCable::Vehicle(VehicleApproval::Needed);
    let _no_command = model.apply(Fact::UsbCable(needed));
    let _no_command = model.act(DeviceAction::ConnectOverUsb);

    assert_eq!(model.act(DeviceAction::SkipUsbApproval), None);

    assert_eq!(model.connection(), idle_with(needed));
}

#[test]
fn an_approved_vehicle_on_the_cable_opens_at_once() {
    let mut model = model(None);
    let _no_command = model.apply(Fact::UsbCable(UsbCable::Vehicle(VehicleApproval::Granted)));

    assert_eq!(
        model.act(DeviceAction::ConnectOverUsb),
        Some(Command::OpenUsb)
    );
}

#[test]
fn a_charger_or_computer_on_the_cable_is_shown_on_the_idle_screen() {
    let mut model = model(None);
    let revision = model.revision();

    let _no_command = model.apply(Fact::UsbCable(UsbCable::HostOnly));

    assert_eq!(model.connection(), idle_with(UsbCable::HostOnly));
    assert_ne!(model.revision(), revision);
    assert_eq!(model.act(DeviceAction::ConnectOverUsb), None);
}

#[test]
fn missing_nearby_permissions_read_at_the_start_are_shown_on_the_idle_screen() {
    let mut model = model(None);

    assert_eq!(
        model.apply(Fact::LauncherResumed),
        Some(Command::ReadNearbyDevices)
    );
    assert_eq!(model.apply(Fact::NearbyDevicesRead(Grant::Denied)), None);

    assert_eq!(
        model.connection(),
        Connection::NotConnected(IdleSurroundings {
            automatic_start: AutomaticStart::NeedsNearbyDevices,
            ..IDLE
        })
    );
    assert_eq!(model.apply(Fact::NearbyDevicesRead(Grant::Granted)), None);
    assert_eq!(model.connection(), Connection::NotConnected(IDLE));
}

fn asking_for_nearby_devices(read: Refusal) -> DeviceModel<FixedClock> {
    let mut model = model(None);
    assert_eq!(
        model.act(DeviceAction::ConnectWirelessly),
        Some(Command::ListPairedVehicles)
    );
    assert_eq!(
        model.apply(Fact::NearbyDevicesNeeded {
            refusal: read,
            vehicle: None,
        }),
        None
    );
    model
}

#[test]
fn connecting_wirelessly_without_nearby_devices_explains_the_permission_first() {
    let mut model = asking_for_nearby_devices(Refusal::Denied);

    assert_eq!(
        model.connection(),
        Connection::NearbyDevices(NearbyDevicesAsk::Explained)
    );
    assert_eq!(
        model.act(DeviceAction::AskForNearbyDevices),
        Some(Command::AskForNearbyDevices)
    );
}

#[test]
fn a_first_refusal_offers_to_ask_once_more() {
    let mut model = asking_for_nearby_devices(Refusal::Denied);

    assert_eq!(
        model.apply(Fact::NearbyDevicesAnswered(Grant::Denied)),
        None
    );

    assert_eq!(
        model.connection(),
        Connection::NearbyDevices(NearbyDevicesAsk::RefusedOnce)
    );
    assert_eq!(
        model.act(DeviceAction::AskForNearbyDevices),
        Some(Command::AskForNearbyDevices)
    );
}

#[test]
fn a_permission_the_system_no_longer_asks_for_leads_to_the_app_settings() {
    let mut refused = asking_for_nearby_devices(Refusal::Denied);
    assert_eq!(
        refused.apply(Fact::NearbyDevicesAnswered(Grant::DeniedNoLongerAsked)),
        None
    );
    let read = asking_for_nearby_devices(Refusal::NoLongerAsked);

    for mut model in [refused, read] {
        assert_eq!(
            model.connection(),
            Connection::NearbyDevices(NearbyDevicesAsk::NoLongerAsked)
        );
        assert_eq!(model.act(DeviceAction::AskForNearbyDevices), None);
        assert_eq!(
            model.act(DeviceAction::OpenAppSettings),
            Some(Command::OpenAppSettings)
        );
    }
}

#[test]
fn an_allowed_permission_continues_to_the_paired_vehicles() {
    let paired = vehicle(Some("Vehicle"), "01");
    let mut model = asking_for_nearby_devices(Refusal::Denied);

    assert_eq!(
        model.apply(Fact::NearbyDevicesAnswered(Grant::Granted)),
        Some(Command::ListPairedVehicles)
    );
    assert_eq!(
        model.apply(Fact::VehiclesListed(vec![paired.clone()])),
        None
    );

    assert_eq!(
        model.connection(),
        Connection::ChoosingVehicle {
            vehicles: vec![paired]
        }
    );
}

#[test]
fn returning_to_the_app_continues_once_the_permission_is_allowed() {
    let mut model = asking_for_nearby_devices(Refusal::NoLongerAsked);

    assert_eq!(
        model.apply(Fact::LauncherResumed),
        Some(Command::ReadNearbyDevices)
    );
    assert_eq!(
        model.apply(Fact::NearbyDevicesRead(Grant::DeniedNoLongerAsked)),
        None
    );
    assert_eq!(
        model.connection(),
        Connection::NearbyDevices(NearbyDevicesAsk::NoLongerAsked)
    );
    assert_eq!(
        model.apply(Fact::NearbyDevicesRead(Grant::Granted)),
        Some(Command::ListPairedVehicles)
    );
}

#[test]
fn an_allowed_permission_read_on_the_idle_screen_lists_no_vehicles() {
    let mut model = model(None);

    assert_eq!(model.apply(Fact::NearbyDevicesRead(Grant::Granted)), None);
    assert_eq!(model.connection(), Connection::NotConnected(IDLE));
}

#[test]
fn skipping_returns_to_not_connected_on_every_asking_screen() {
    let refused_once = {
        let mut model = asking_for_nearby_devices(Refusal::Denied);
        assert_eq!(
            model.apply(Fact::NearbyDevicesAnswered(Grant::Denied)),
            None
        );
        model
    };
    for mut model in [
        asking_for_nearby_devices(Refusal::Denied),
        refused_once,
        asking_for_nearby_devices(Refusal::NoLongerAsked),
    ] {
        assert_eq!(model.act(DeviceAction::SkipNearbyDevices), None);
        assert!(matches!(model.connection(), Connection::NotConnected(_)));
    }
}

#[test]
fn the_vehicle_list_is_read_again_when_the_paired_devices_change() {
    let mut model = model(None);
    assert_eq!(model.apply(Fact::BondsChanged), None);

    let _no_command = model.apply(Fact::VehiclesListed(vec![vehicle(None, "01")]));

    assert_eq!(
        model.apply(Fact::BondsChanged),
        Some(Command::ListPairedVehicles)
    );
}

fn ready(consent_granted: bool, rejected_by_vehicle: bool) -> VehicleCertificate {
    VehicleCertificate::Ready {
        version: Some("16.1".to_owned()),
        from_installed_app: false,
        consent_granted,
        rejected_by_vehicle,
    }
}

fn certificate_opened(certificate: VehicleCertificate) -> DeviceModel<FixedClock> {
    let mut model = model(None);
    assert_eq!(
        model.apply(Fact::VehicleCertificateChanged(certificate.clone())),
        None
    );
    assert_eq!(
        model.act(DeviceAction::OpenVehicleCertificate),
        Some(Command::VehicleCertificate(VehicleCertificateCommand::Read))
    );
    assert_eq!(
        model.connection(),
        Connection::VehicleCertificate(certificate)
    );
    model
}

#[test]
fn the_certificate_opens_from_the_idle_screen_with_its_current_status_and_goes_back() {
    let mut model = certificate_opened(VehicleCertificate::default());

    assert_eq!(model.act(DeviceAction::GoBack), None);

    assert_eq!(model.connection(), Connection::NotConnected(IDLE));
}

#[test]
fn the_certificate_opens_from_a_failed_connection() {
    let mut model = model(None);
    assert_eq!(
        model.apply(Fact::RequestFailed(FailureReason::ConnectionFailed)),
        None
    );

    assert_eq!(
        model.act(DeviceAction::OpenVehicleCertificate),
        Some(Command::VehicleCertificate(VehicleCertificateCommand::Read))
    );

    assert_eq!(
        model.connection(),
        Connection::VehicleCertificate(VehicleCertificate::default())
    );
}

#[test]
fn allowing_the_download_asks_for_it_and_shows_its_progress_and_result() {
    let mut model = certificate_opened(VehicleCertificate::default());

    assert_eq!(
        model.act(DeviceAction::AllowVehicleCertificate),
        Some(Command::VehicleCertificate(
            VehicleCertificateCommand::Allow
        ))
    );
    assert_eq!(
        model.apply(Fact::VehicleCertificateChanged(VehicleCertificate::Working)),
        None
    );
    assert_eq!(
        model.connection(),
        Connection::VehicleCertificate(VehicleCertificate::Working)
    );
    assert_eq!(
        model.apply(Fact::VehicleCertificateChanged(ready(true, false))),
        None
    );

    assert_eq!(
        model.connection(),
        Connection::VehicleCertificate(ready(true, false))
    );
}

#[test]
fn declining_the_download_returns_to_the_idle_screen() {
    let mut model = certificate_opened(VehicleCertificate::default());

    assert_eq!(
        model.act(DeviceAction::DeclineVehicleCertificate),
        Some(Command::VehicleCertificate(
            VehicleCertificateCommand::RevokeConsent
        ))
    );

    assert_eq!(model.connection(), Connection::NotConnected(IDLE));
}

#[test]
fn a_failed_download_is_retried_without_mutating_consent() {
    let mut model = certificate_opened(VehicleCertificate::Failed {
        has_saved: true,
        updates_allowed: true,
        rejected_by_vehicle: false,
        cause: UNREACHABLE,
    });

    assert_eq!(
        model.act(DeviceAction::RetryVehicleCertificate),
        Some(Command::VehicleCertificate(
            VehicleCertificateCommand::CheckForUpdate
        ))
    );
    assert_eq!(
        model.connection(),
        Connection::VehicleCertificate(VehicleCertificate::Failed {
            has_saved: true,
            updates_allowed: true,
            rejected_by_vehicle: false,
            cause: UNREACHABLE,
        })
    );
}

#[test]
fn a_failed_download_can_revoke_permission_or_remove_certificate() {
    for has_saved in [true, false] {
        let mut model = certificate_opened(VehicleCertificate::Failed {
            has_saved,
            updates_allowed: true,
            rejected_by_vehicle: false,
            cause: UNREACHABLE,
        });

        assert_eq!(
            model.act(DeviceAction::RevokeVehicleCertificateConsent),
            Some(Command::VehicleCertificate(
                VehicleCertificateCommand::RevokeConsent
            ))
        );
        let declined = VehicleCertificate::Declined {
            rejected_by_vehicle: false,
        };
        assert_eq!(
            model.apply(Fact::VehicleCertificateChanged(declined.clone())),
            None
        );

        assert_eq!(model.connection(), Connection::VehicleCertificate(declined));
    }

    let mut model = certificate_opened(VehicleCertificate::Failed {
        has_saved: true,
        updates_allowed: false,
        rejected_by_vehicle: false,
        cause: UNREACHABLE,
    });
    assert_eq!(
        model.act(DeviceAction::RemoveVehicleCertificate),
        Some(Command::VehicleCertificate(
            VehicleCertificateCommand::Remove
        ))
    );
}

#[test]
fn a_ready_certificate_supports_update_checks_revoking_permission_and_removal() {
    let mut model = certificate_opened(ready(true, false));

    assert_eq!(
        model.act(DeviceAction::CheckVehicleCertificateUpdate),
        Some(Command::VehicleCertificate(
            VehicleCertificateCommand::CheckForUpdate
        ))
    );
    assert_eq!(
        model.act(DeviceAction::RevokeVehicleCertificateConsent),
        Some(Command::VehicleCertificate(
            VehicleCertificateCommand::RevokeConsent
        ))
    );
    let offline = ready(false, false);
    assert_eq!(
        model.apply(Fact::VehicleCertificateChanged(offline.clone())),
        None
    );
    assert_eq!(model.connection(), Connection::VehicleCertificate(offline));

    assert_eq!(
        model.act(DeviceAction::AllowVehicleCertificateUpdates),
        Some(Command::VehicleCertificate(
            VehicleCertificateCommand::Allow
        ))
    );
    assert_eq!(
        model.act(DeviceAction::RemoveVehicleCertificate),
        Some(Command::VehicleCertificate(
            VehicleCertificateCommand::Remove
        ))
    );
    let needed = VehicleCertificate::Needed {
        updates_allowed: true,
        rejected_by_vehicle: false,
    };
    assert_eq!(
        model.apply(Fact::VehicleCertificateChanged(needed.clone())),
        None
    );
    assert_eq!(model.connection(), Connection::VehicleCertificate(needed));
    assert_eq!(
        model.act(DeviceAction::DownloadVehicleCertificate),
        Some(Command::VehicleCertificate(
            VehicleCertificateCommand::Allow
        ))
    );
}

#[test]
fn a_rejection_by_the_vehicle_reaches_the_idle_screen_once() {
    let mut model = model(None);
    let rejected = ready(false, true);
    let revision = model.revision();

    assert_eq!(
        model.apply(Fact::VehicleCertificateChanged(rejected.clone())),
        None
    );
    assert_eq!(
        model.connection(),
        Connection::NotConnected(IdleSurroundings {
            vehicle_certificate: rejected.clone(),
            ..IDLE
        })
    );
    let changed = model.revision();
    assert_ne!(changed, revision);

    assert_eq!(model.apply(Fact::VehicleCertificateChanged(rejected)), None);
    assert_eq!(model.revision(), changed);
}

#[test]
fn certificate_controls_do_nothing_outside_the_certificate_screen() {
    let mut model = model(None);
    let revision = model.revision();

    for action in [
        DeviceAction::AllowVehicleCertificate,
        DeviceAction::AllowVehicleCertificateUpdates,
        DeviceAction::DownloadVehicleCertificate,
        DeviceAction::DeclineVehicleCertificate,
        DeviceAction::CheckVehicleCertificateUpdate,
        DeviceAction::RevokeVehicleCertificateConsent,
        DeviceAction::RemoveVehicleCertificate,
        DeviceAction::RetryVehicleCertificate,
    ] {
        assert_eq!(model.act(action), None);
    }
    assert_eq!(model.revision(), revision);
}

#[test]
fn a_vehicle_on_the_cable_connects_while_the_certificate_is_shown() {
    let mut model = certificate_opened(VehicleCertificate::default());

    assert_eq!(
        model.apply(Fact::StreamAttached {
            session: SESSION,
            connecting: Connecting::usb(),
        }),
        Some(Command::Consent(SESSION))
    );

    assert_eq!(
        model.connection(),
        Connection::Connecting(Connecting::usb())
    );
}

#[test]
fn a_wait_does_not_take_over_the_certificate_screen() {
    let wagon = vehicle(Some("Wagon"), "01");
    let mut model = certificate_opened(VehicleCertificate::default());

    assert_eq!(
        model.apply(shown(
            &wagon,
            WaitShown::Connecting(WirelessStage::Bluetooth)
        )),
        None
    );

    assert_eq!(
        model.connection(),
        Connection::VehicleCertificate(VehicleCertificate::default())
    );
}

#[test]
fn connect_wirelessly_dials_the_remembered_vehicle_directly_and_choose_another_opens_the_list() {
    let wagon = vehicle(Some("Wagon"), "01");
    let mut model = model(None);

    assert_eq!(
        model.act(DeviceAction::ConnectWirelessly),
        Some(Command::ListPairedVehicles)
    );

    assert_eq!(model.apply(Fact::RememberedVehicle(wagon.clone())), None);
    assert_eq!(model.connection(), idle_remembering(&wagon));
    assert_eq!(
        model.act(DeviceAction::ConnectWirelessly),
        Some(Command::Connect(wagon.clone()))
    );
    assert_eq!(model.apply(Fact::ConnectStarted(wagon.clone())), None);
    assert_eq!(
        model.connection(),
        Connection::Connecting(Connecting::wireless(
            wagon.clone(),
            WirelessStage::Bluetooth,
        ))
    );

    assert_eq!(
        model.apply(Fact::WaitEnded(WaitEnd::Failed(
            FailureReason::VehicleWifiNotStarted,
        ))),
        None
    );
    assert_eq!(
        model.act(DeviceAction::ConnectWirelessly),
        Some(Command::Connect(wagon.clone()))
    );
    assert_eq!(model.apply(Fact::ConnectStarted(wagon.clone())), None);
    assert_eq!(
        model.connection(),
        Connection::Connecting(Connecting::wireless(
            wagon.clone(),
            WirelessStage::Bluetooth,
        ))
    );

    assert_eq!(model.apply(Fact::Stopped), None);
    assert_eq!(
        model.act(DeviceAction::ChooseAnotherVehicle),
        Some(Command::ListPairedVehicles)
    );
}

#[test]
fn granting_nearby_devices_after_direct_connect_resumes_connecting_to_the_remembered_vehicle() {
    let wagon = vehicle(Some("Wagon"), "01");
    let mut model = model(None);
    assert_eq!(model.apply(Fact::RememberedVehicle(wagon.clone())), None);

    assert_eq!(
        model.act(DeviceAction::ConnectWirelessly),
        Some(Command::Connect(wagon.clone()))
    );
    assert_eq!(
        model.apply(Fact::NearbyDevicesNeeded {
            refusal: Refusal::Denied,
            vehicle: Some(wagon.clone()),
        }),
        None
    );
    assert_eq!(
        model.connection(),
        Connection::NearbyDevices(NearbyDevicesAsk::Explained)
    );
    assert_eq!(
        model.apply(Fact::NearbyDevicesAnswered(Grant::Granted)),
        Some(Command::Connect(wagon.clone()))
    );
    assert_eq!(model.apply(Fact::ConnectStarted(wagon.clone())), None);
    assert_eq!(
        model.connection(),
        Connection::Connecting(Connecting::wireless(wagon, WirelessStage::Bluetooth))
    );
}

#[test]
fn granting_nearby_devices_after_choosing_a_vehicle_retries_connecting_to_the_chosen_vehicle() {
    let wagon = vehicle(Some("Wagon"), "01");
    let sedan = vehicle(Some("Sedan"), "02");
    let mut model = model(None);
    assert_eq!(model.apply(Fact::RememberedVehicle(wagon.clone())), None);
    assert_eq!(
        model.apply(Fact::VehiclesListed(vec![wagon, sedan.clone()])),
        None
    );

    assert_eq!(
        model.act(DeviceAction::ChooseVehicle(sedan.address.clone())),
        Some(Command::Connect(sedan.clone()))
    );
    assert_eq!(
        model.apply(Fact::NearbyDevicesNeeded {
            refusal: Refusal::Denied,
            vehicle: Some(sedan.clone()),
        }),
        None
    );
    assert_eq!(
        model.apply(Fact::NearbyDevicesAnswered(Grant::Denied)),
        None
    );
    assert_eq!(
        model.connection(),
        Connection::NearbyDevices(NearbyDevicesAsk::RefusedOnce)
    );
    assert_eq!(
        model.apply(Fact::NearbyDevicesAnswered(Grant::Granted)),
        Some(Command::Connect(sedan))
    );
}

#[test]
fn listening_after_failure_shows_failure_and_recovers_when_vehicle_connects_to_listen() {
    let wagon = vehicle(Some("Wagon"), "01");
    let since = time(14, 32);
    let mut model = connecting(&wagon, Some(since));

    assert_eq!(
        model.apply(shown(
            &wagon,
            WaitShown::ListeningAfterFailure {
                reason: FailureReason::ConnectionFailed,
                stage: None,
            },
        )),
        None
    );
    assert_eq!(
        model.connection(),
        Connection::Failed {
            reason: FailureReason::ConnectionFailed,
            stage: Some(WirelessStage::Bluetooth),
            remembered_vehicle: Some(wagon.clone()),
        }
    );

    assert_eq!(
        model.apply(shown(
            &wagon,
            WaitShown::Connecting(WirelessStage::WifiDetails),
        )),
        None
    );
    assert_eq!(
        model.connection(),
        Connection::Connecting(Connecting::wireless(
            wagon.clone(),
            WirelessStage::WifiDetails,
        ))
    );

    for fact in [
        shown(&wagon, WaitShown::Projecting),
        connected(&wagon),
        Fact::VehicleReached(SESSION),
    ] {
        assert_eq!(model.apply(fact), None);
    }
    assert_eq!(
        model.connection(),
        Connection::Connected {
            start: ConnectionStart::Wireless(wagon),
            since: Some(since),
            display: VehicleDisplay::Device,
            screen: None,
        }
    );
}

#[test]
fn listening_after_failure_uses_reported_stage_and_keeps_failure_when_vehicle_leaves() {
    let wagon = vehicle(Some("Wagon"), "01");
    let mut model = connecting(&wagon, None);

    assert_eq!(
        model.apply(shown(
            &wagon,
            WaitShown::ListeningAfterFailure {
                reason: FailureReason::VehicleWifiNotStarted,
                stage: Some(WirelessStage::VehicleWifiStart),
            },
        )),
        None
    );
    let failed = Connection::Failed {
        reason: FailureReason::VehicleWifiNotStarted,
        stage: Some(WirelessStage::VehicleWifiStart),
        remembered_vehicle: Some(wagon.clone()),
    };
    assert_eq!(model.connection(), failed);

    assert_eq!(model.apply(Fact::WaitEnded(WaitEnd::VehicleGone)), None);
    assert_eq!(
        model.apply(Fact::WaitShown {
            vehicle: wagon.clone(),
            shown: None,
        }),
        None
    );
    assert_eq!(model.connection(), failed);

    assert_eq!(model.apply(shown(&wagon, WaitShown::Listening)), None);
    assert_eq!(model.connection(), failed);

    assert_eq!(
        model.apply(shown(
            &wagon,
            WaitShown::Connecting(WirelessStage::WifiDetails),
        )),
        None
    );
    assert_eq!(
        model.connection(),
        Connection::Connecting(Connecting::wireless(wagon, WirelessStage::WifiDetails))
    );
}

#[test]
fn listening_after_failure_surfaces_from_not_connected_and_updates_when_wait_ends_with_reason() {
    let wagon = vehicle(Some("Wagon"), "01");
    let mut model = model(None);
    assert_eq!(model.apply(Fact::RememberedVehicle(wagon.clone())), None);

    assert_eq!(
        model.apply(shown(
            &wagon,
            WaitShown::ListeningAfterFailure {
                reason: FailureReason::ConnectionFailed,
                stage: Some(WirelessStage::Bluetooth),
            },
        )),
        None
    );
    assert_eq!(
        model.connection(),
        Connection::Failed {
            reason: FailureReason::ConnectionFailed,
            stage: Some(WirelessStage::Bluetooth),
            remembered_vehicle: Some(wagon.clone()),
        }
    );

    assert_eq!(model.apply(Fact::WaitEnded(WaitEnd::BluetoothOff)), None);
    assert_eq!(
        model.connection(),
        Connection::Failed {
            reason: FailureReason::BluetoothOff,
            stage: None,
            remembered_vehicle: Some(wagon.clone()),
        }
    );

    assert_eq!(
        model.apply(Fact::WaitEnded(WaitEnd::NeedsPerson(
            FailureReason::CheckDevice,
        ))),
        None
    );
    assert_eq!(
        model.connection(),
        Connection::Failed {
            reason: FailureReason::CheckDevice,
            stage: None,
            remembered_vehicle: Some(wagon),
        }
    );
}

#[test]
fn a_background_wireless_connection_takes_over_idle_navigation_screens() {
    let wagon = vehicle(Some("Wagon"), "01");
    let since = time(16, 45);

    let mut choosing = model(Some(since));
    assert_eq!(
        choosing.apply(Fact::VehiclesListed(vec![wagon.clone()])),
        None
    );
    assert_eq!(choosing.apply(connected(&wagon)), None);
    assert_eq!(
        choosing.connection(),
        Connection::Connecting(Connecting::wireless(
            wagon.clone(),
            WirelessStage::Projection,
        ))
    );
    assert_eq!(choosing.apply(Fact::VehicleReached(SESSION)), None);
    assert_eq!(
        choosing.connection(),
        Connection::Connected {
            start: ConnectionStart::Wireless(wagon.clone()),
            since: Some(since),
            display: VehicleDisplay::Device,
            screen: None,
        }
    );

    let mut certificate = certificate_opened(VehicleCertificate::default());
    assert_eq!(certificate.apply(connected(&wagon)), None);
    assert_eq!(
        certificate.connection(),
        Connection::Connecting(Connecting::wireless(
            wagon.clone(),
            WirelessStage::Projection,
        ))
    );
    assert_eq!(certificate.apply(Fact::VehicleReached(SESSION)), None);
    assert_eq!(
        certificate.connection(),
        Connection::Connected {
            start: ConnectionStart::Wireless(wagon),
            since: None,
            display: VehicleDisplay::Device,
            screen: None,
        }
    );
}

#[test]
fn sharing_saved_logs_works_in_idle_and_active_states_without_changing_the_screen() {
    let wagon = vehicle(Some("Wagon"), "01");
    let mut idle = model(None);
    let before_idle = idle.connection();
    let revision_idle = idle.revision();
    assert_eq!(idle.act(DeviceAction::ShareLogs), Some(Command::ShareLogs));
    assert_eq!(idle.connection(), before_idle);
    assert_eq!(idle.revision(), revision_idle);

    let mut active = connecting(&wagon, Some(time(14, 32)));
    let before_connecting = active.connection();
    let revision_connecting = active.revision();
    assert_eq!(
        active.act(DeviceAction::ShareLogs),
        Some(Command::ShareLogs)
    );
    assert_eq!(active.connection(), before_connecting);
    assert_eq!(active.revision(), revision_connecting);

    assert_eq!(active.apply(connected(&wagon)), None);
    assert_eq!(active.apply(Fact::VehicleReached(SESSION)), None);
    let before_connected = active.connection();
    let revision_connected = active.revision();
    assert!(matches!(before_connected, Connection::Connected { .. }));
    assert_eq!(
        active.act(DeviceAction::ShareLogs),
        Some(Command::ShareLogs)
    );
    assert_eq!(active.connection(), before_connected);
    assert_eq!(active.revision(), revision_connected);
}

#[test]
fn connect_in_safe_mode_uses_available_transport_or_arms_for_next_session() {
    let wagon = vehicle(Some("Wagon"), "01");

    let mut bare_idle = model(None);
    assert_eq!(
        bare_idle.act(DeviceAction::ConnectInSafeMode),
        Some(Command::ConnectInSafeMode(
            SafeModeConnect::ListPairedVehicles
        ))
    );

    let mut remembered = model(None);
    assert_eq!(
        remembered.apply(Fact::RememberedVehicle(wagon.clone())),
        None
    );
    assert_eq!(
        remembered.act(DeviceAction::ConnectInSafeMode),
        Some(Command::ConnectInSafeMode(
            SafeModeConnect::ConnectWireless(wagon.clone())
        ))
    );

    let mut usb_ready = model(None);
    assert_eq!(
        usb_ready.apply(Fact::UsbCable(UsbCable::Vehicle(VehicleApproval::Granted))),
        None
    );
    assert_eq!(
        usb_ready.act(DeviceAction::ConnectInSafeMode),
        Some(Command::ConnectInSafeMode(SafeModeConnect::OpenUsb))
    );

    let mut usb_unapproved = model(None);
    assert_eq!(
        usb_unapproved.apply(Fact::UsbCable(UsbCable::Vehicle(VehicleApproval::Needed))),
        None
    );
    assert_eq!(
        usb_unapproved.act(DeviceAction::ConnectInSafeMode),
        Some(Command::ConnectInSafeMode(SafeModeConnect::ArmOnly))
    );
    assert_eq!(
        usb_unapproved.connection(),
        Connection::UsbApproval(UsbApproval::Explained)
    );

    let mut active = connecting(&wagon, Some(time(14, 32)));
    assert_eq!(active.apply(connected(&wagon)), None);
    assert_eq!(active.apply(Fact::VehicleReached(SESSION)), None);
    assert_eq!(active.act(DeviceAction::ConnectInSafeMode), None);
}

#[test]
fn safe_mode_one_shot_disarms_on_cancel_or_failure() {
    let wagon = vehicle(Some("Wagon"), "01");

    let mut usb_cancelled = model(None);
    assert_eq!(
        usb_cancelled.apply(Fact::UsbCable(UsbCable::Vehicle(VehicleApproval::Needed))),
        None
    );
    assert_eq!(
        usb_cancelled.act(DeviceAction::ConnectInSafeMode),
        Some(Command::ConnectInSafeMode(SafeModeConnect::ArmOnly))
    );
    assert_eq!(
        usb_cancelled.act(DeviceAction::SkipUsbApproval),
        Some(Command::DisarmSafeMode)
    );
    assert_eq!(usb_cancelled.act(DeviceAction::SkipUsbApproval), None);

    let mut usb_unplugged = model(None);
    assert_eq!(
        usb_unplugged.apply(Fact::UsbCable(UsbCable::Vehicle(VehicleApproval::Needed))),
        None
    );
    assert_eq!(
        usb_unplugged.act(DeviceAction::ConnectInSafeMode),
        Some(Command::ConnectInSafeMode(SafeModeConnect::ArmOnly))
    );
    assert_eq!(
        usb_unplugged.apply(Fact::UsbCable(UsbCable::Detached)),
        Some(Command::DisarmSafeMode)
    );

    let mut picker_cancelled = model(None);
    assert_eq!(
        picker_cancelled.act(DeviceAction::ConnectInSafeMode),
        Some(Command::ConnectInSafeMode(
            SafeModeConnect::ListPairedVehicles
        ))
    );
    assert_eq!(
        picker_cancelled.apply(Fact::VehiclesListed(vec![wagon.clone()])),
        None
    );
    assert_eq!(
        picker_cancelled.act(DeviceAction::GoBack),
        Some(Command::DisarmSafeMode)
    );

    let mut connect_failed = model(None);
    assert_eq!(
        connect_failed.apply(Fact::RememberedVehicle(wagon.clone())),
        None
    );
    assert_eq!(
        connect_failed.act(DeviceAction::ConnectInSafeMode),
        Some(Command::ConnectInSafeMode(
            SafeModeConnect::ConnectWireless(wagon.clone())
        ))
    );
    assert_eq!(
        connect_failed.apply(Fact::RequestFailed(FailureReason::BluetoothOff)),
        Some(Command::DisarmSafeMode)
    );

    let mut listening_keeps_arm = model(None);
    assert_eq!(
        listening_keeps_arm.apply(Fact::RememberedVehicle(wagon.clone())),
        None
    );
    assert_eq!(
        listening_keeps_arm.act(DeviceAction::ConnectInSafeMode),
        Some(Command::ConnectInSafeMode(
            SafeModeConnect::ConnectWireless(wagon.clone())
        ))
    );
    assert_eq!(
        listening_keeps_arm.apply(Fact::ConnectStarted(wagon.clone())),
        None
    );
    assert_eq!(
        listening_keeps_arm.apply(Fact::WaitShown {
            vehicle: wagon.clone(),
            shown: Some(WaitShown::Listening),
        }),
        None
    );
    assert_eq!(
        listening_keeps_arm.apply(Fact::WaitShown {
            vehicle: wagon.clone(),
            shown: Some(WaitShown::ListeningAfterFailure {
                reason: FailureReason::ConnectionFailed,
                stage: Some(WirelessStage::Bluetooth),
            }),
        }),
        Some(Command::DisarmSafeMode)
    );
}

#[test]
fn safe_mode_tracks_active_session_and_override_exit() {
    let wagon = vehicle(Some("Wagon"), "01");

    let mut consumed = model(None);
    assert_eq!(consumed.apply(Fact::RememberedVehicle(wagon.clone())), None);
    assert_eq!(
        consumed.act(DeviceAction::ConnectInSafeMode),
        Some(Command::ConnectInSafeMode(
            SafeModeConnect::ConnectWireless(wagon.clone())
        ))
    );
    assert_eq!(consumed.apply(connected(&wagon)), None);
    let rev_before_session = consumed.revision();
    assert_eq!(
        consumed.apply(Fact::SessionProjectionMode {
            session: SESSION,
            mode: ProjectionMode::Safe,
        }),
        None
    );
    assert_ne!(consumed.revision(), rev_before_session);
    assert_eq!(consumed.snapshot().safe_mode, SafeModeStatus::ActiveSession);
    assert_eq!(consumed.apply(Fact::SessionEnded(SESSION)), None);
    assert_eq!(consumed.snapshot().safe_mode, SafeModeStatus::Off);

    let mut override_active = model(None);
    assert_eq!(override_active.snapshot().safe_mode, SafeModeStatus::Off);
    assert_eq!(override_active.act(DeviceAction::ExitSafeMode), None);
    let rev_before = override_active.revision();
    assert_eq!(
        override_active.apply(Fact::ProjectionModeChanged(ProjectionMode::Safe)),
        None
    );
    assert_ne!(override_active.revision(), rev_before);
    assert_eq!(
        override_active.snapshot().safe_mode,
        SafeModeStatus::Override
    );
    assert_eq!(override_active.act(DeviceAction::ConnectInSafeMode), None);
    assert_eq!(
        override_active.act(DeviceAction::ExitSafeMode),
        Some(Command::ExitSafeMode)
    );
}

#[test]
fn managing_launcher_apps_works_disconnected_and_connected_and_updates_snapshot() {
    let wagon = vehicle(Some("Wagon"), "01");
    let chat = AppAccessKey::package("org.example.chat");
    let apps = vec![ManagedApp {
        key: chat.clone(),
        label: "Chat".to_owned(),
        icon: None,
    }];

    let mut idle = model(None);
    assert_eq!(idle.snapshot().managed_apps, ManagedAppsState::Loading);
    assert_eq!(idle.snapshot().app_access_status, AppAccessStatus::Ready);
    assert_eq!(
        idle.act(DeviceAction::RefreshManagedApps),
        Some(Command::LoadManagedApps)
    );
    let rev_before = idle.revision();
    assert_eq!(
        idle.apply(Fact::AppAccessLoaded {
            policy: Some(AppAccessPolicy::new().with(chat.clone(), AppAccess::Locked)),
            apps: Some(apps.clone()),
        }),
        None
    );
    assert_ne!(idle.revision(), rev_before);
    let snapshot = idle.snapshot();
    assert_eq!(snapshot.managed_apps, ManagedAppsState::Loaded(apps));
    assert_eq!(snapshot.app_access.access(&chat), AppAccess::Locked);

    let rev_set = idle.revision();
    assert_eq!(
        idle.act(DeviceAction::SetAppAccess {
            key: chat.clone(),
            access: AppAccess::Hidden,
        }),
        Some(Command::SetAppAccess {
            key: chat.clone(),
            access: AppAccess::Hidden,
        })
    );
    assert_ne!(idle.revision(), rev_set);
    assert_eq!(idle.snapshot().app_access.access(&chat), AppAccess::Hidden);

    let mut active = connecting(&wagon, Some(time(14, 32)));
    assert_eq!(active.apply(connected(&wagon)), None);
    assert_eq!(active.apply(Fact::VehicleReached(SESSION)), None);
    assert_eq!(
        active.act(DeviceAction::RefreshManagedApps),
        Some(Command::LoadManagedApps)
    );
    assert_eq!(
        active.act(DeviceAction::SetAppAccess {
            key: chat.clone(),
            access: AppAccess::Locked,
        }),
        Some(Command::SetAppAccess {
            key: chat.clone(),
            access: AppAccess::Locked,
        })
    );
    assert_eq!(
        active.apply(Fact::AppAccessChanged(AppAccessPolicy::new())),
        None
    );
    assert_eq!(active.snapshot().app_access.access(&chat), AppAccess::Shown);
}

#[test]
fn failed_app_access_save_rolls_back_optimistic_choice_and_flags_error() {
    let chat = AppAccessKey::package("org.example.chat");
    let persisted = AppAccessPolicy::new().with(chat.clone(), AppAccess::Locked);
    let mut idle = model(None);
    assert_eq!(
        idle.apply(Fact::AppAccessLoaded {
            policy: Some(persisted.clone()),
            apps: Some(Vec::new()),
        }),
        None
    );

    assert_eq!(
        idle.act(DeviceAction::SetAppAccess {
            key: chat.clone(),
            access: AppAccess::Hidden,
        }),
        Some(Command::SetAppAccess {
            key: chat.clone(),
            access: AppAccess::Hidden,
        })
    );
    assert_eq!(idle.snapshot().app_access.access(&chat), AppAccess::Hidden);

    let rev_before_fail = idle.revision();
    assert_eq!(idle.apply(Fact::AppAccessSaveFailed(None)), None);
    assert_ne!(idle.revision(), rev_before_fail);
    assert_eq!(idle.snapshot().app_access, persisted);
    assert_eq!(
        idle.snapshot().app_access_status,
        AppAccessStatus::SaveFailed
    );

    let updated = AppAccessPolicy::new().with(chat.clone(), AppAccess::Hidden);
    assert_eq!(idle.apply(Fact::AppAccessChanged(updated)), None);
    assert_eq!(idle.snapshot().app_access_status, AppAccessStatus::Ready);
    assert_eq!(
        idle.apply(Fact::AppAccessSaveFailed(Some(persisted.clone()))),
        None
    );
    assert_eq!(idle.snapshot().app_access, persisted);
    assert_eq!(
        idle.snapshot().app_access_status,
        AppAccessStatus::SaveFailed
    );
}

#[test]
fn corrupted_app_access_file_and_failed_listing_surface_explicit_errors_in_model() {
    let chat = AppAccessKey::package("org.example.chat");
    let mut idle = model(None);

    let rev_before = idle.revision();
    assert_eq!(idle.apply(Fact::AppAccessLoadFailed), None);
    assert_ne!(idle.revision(), rev_before);
    assert_eq!(
        idle.snapshot().app_access_status,
        AppAccessStatus::LoadFailed
    );
    assert_eq!(
        idle.act(DeviceAction::SetAppAccess {
            key: chat.clone(),
            access: AppAccess::Locked,
        }),
        None
    );

    assert_eq!(
        idle.apply(Fact::AppAccessLoaded {
            policy: None,
            apps: None,
        }),
        None
    );
    assert_eq!(
        idle.snapshot().app_access_status,
        AppAccessStatus::LoadFailed
    );
    assert_eq!(idle.snapshot().managed_apps, ManagedAppsState::Failed);

    assert_eq!(
        idle.act(DeviceAction::RefreshManagedApps),
        Some(Command::LoadManagedApps)
    );
    assert_eq!(idle.snapshot().managed_apps, ManagedAppsState::Loading);
    assert_eq!(
        idle.snapshot().app_access_status,
        AppAccessStatus::LoadFailed
    );

    let apps = vec![ManagedApp {
        key: chat.clone(),
        label: "Chat".to_owned(),
        icon: None,
    }];
    assert_eq!(
        idle.apply(Fact::AppAccessLoaded {
            policy: Some(AppAccessPolicy::new().with(chat, AppAccess::Locked)),
            apps: Some(apps.clone()),
        }),
        None
    );
    assert_eq!(idle.snapshot().app_access_status, AppAccessStatus::Ready);
    assert_eq!(idle.snapshot().managed_apps, ManagedAppsState::Loaded(apps));

    let maps = AppAccessKey::package("org.example.maps");
    let updated_apps = vec![ManagedApp {
        key: maps.clone(),
        label: "Maps".to_owned(),
        icon: None,
    }];
    assert_eq!(
        idle.apply(Fact::ManagedAppsListed(Some(updated_apps.clone()))),
        None
    );
    assert_eq!(
        idle.snapshot().managed_apps,
        ManagedAppsState::Loaded(updated_apps)
    );
    assert_eq!(
        idle.snapshot()
            .app_access
            .access(&AppAccessKey::package("org.example.chat")),
        AppAccess::Locked
    );
    assert_eq!(idle.apply(Fact::ManagedAppsListed(None)), None);
    assert_eq!(idle.snapshot().managed_apps, ManagedAppsState::Failed);
}

#[test]
fn notification_settings_update_rollback_and_access_status_in_device_model() {
    let mut idle = model(None);
    assert_eq!(
        idle.notifications(),
        DeviceNotificationsState {
            settings: NotificationSettings::default(),
            access: NotificationAccessStatus::Disabled,
            status: NotificationSettingsStatus::Ready,
        }
    );

    let enabled_app_only = NotificationSettings::new(true, NotificationContentMode::AppOnly);
    let rev = idle.revision();
    assert_eq!(
        idle.set_notification_settings(enabled_app_only),
        Some(Command::SetNotificationSettings(enabled_app_only))
    );
    assert_ne!(idle.revision(), rev);
    assert_eq!(idle.notifications().settings, enabled_app_only);

    assert_eq!(
        idle.apply(Fact::NotificationSettingsChanged(enabled_app_only)),
        None
    );
    assert_eq!(
        idle.apply(Fact::NotificationAccessChanged(
            NotificationAccessStatus::PermissionRequired
        )),
        None
    );
    assert_eq!(
        idle.notifications().access,
        NotificationAccessStatus::PermissionRequired
    );

    assert_eq!(
        idle.apply(Fact::NotificationAccessChanged(
            NotificationAccessStatus::Active
        )),
        None
    );
    assert_eq!(
        idle.notifications().access,
        NotificationAccessStatus::Active
    );

    let enabled_full = NotificationSettings::new(true, NotificationContentMode::FullContent);
    assert_eq!(
        idle.set_notification_settings(enabled_full),
        Some(Command::SetNotificationSettings(enabled_full))
    );
    assert_eq!(idle.notifications().settings, enabled_full);
    assert_eq!(
        idle.apply(Fact::NotificationSettingsSaveFailed(Some(enabled_app_only))),
        None
    );
    assert_eq!(idle.notifications().settings, enabled_app_only);
    assert_eq!(
        idle.notifications().status,
        NotificationSettingsStatus::SaveFailed
    );

    assert_eq!(
        idle.refresh_notification_settings(),
        Command::LoadNotificationSettings
    );
    assert_eq!(
        idle.notifications().status,
        NotificationSettingsStatus::Ready
    );

    let disabled = NotificationSettings::default();
    assert_eq!(
        idle.set_notification_settings(disabled),
        Some(Command::SetNotificationSettings(disabled))
    );
    assert_eq!(
        idle.notifications().access,
        NotificationAccessStatus::Disabled
    );
}

#[test]
fn corrupted_notification_settings_blocks_edits_until_healthy_reload() {
    let mut idle = model(None);
    let rev = idle.revision();
    assert_eq!(idle.apply(Fact::NotificationSettingsLoadFailed), None);
    assert_ne!(idle.revision(), rev);
    assert_eq!(
        idle.notifications().status,
        NotificationSettingsStatus::LoadFailed
    );
    assert_eq!(
        idle.set_notification_settings(NotificationSettings::new(
            true,
            NotificationContentMode::FullContent,
        )),
        None
    );

    let restored = NotificationSettings::new(true, NotificationContentMode::AppOnly);
    assert_eq!(
        idle.apply(Fact::NotificationSettingsLoaded {
            settings: Some(restored),
            access: Some(NotificationAccessStatus::Active),
        }),
        None
    );
    assert_eq!(
        idle.notifications(),
        DeviceNotificationsState {
            settings: restored,
            access: NotificationAccessStatus::Active,
            status: NotificationSettingsStatus::Ready,
        }
    );
}

#[test]
fn failed_stricter_notification_settings_save_never_re_enables_or_restores_full_content() {
    let enabled_full = NotificationSettings::new(true, NotificationContentMode::FullContent);
    let enabled_app_only = NotificationSettings::new(true, NotificationContentMode::AppOnly);
    let disabled_full = NotificationSettings::new(false, NotificationContentMode::FullContent);

    let mut idle = model(None);
    assert_eq!(
        idle.apply(Fact::NotificationSettingsLoaded {
            settings: Some(enabled_full),
            access: Some(NotificationAccessStatus::Active),
        }),
        None
    );

    assert_eq!(
        idle.set_notification_settings(enabled_app_only),
        Some(Command::SetNotificationSettings(enabled_app_only))
    );
    assert_eq!(idle.apply(Fact::NotificationSettingsSaveFailed(None)), None);
    assert_eq!(idle.notifications().settings, enabled_app_only);
    assert_eq!(
        idle.notifications().status,
        NotificationSettingsStatus::SaveFailed
    );

    assert_eq!(
        idle.apply(Fact::NotificationSettingsLoaded {
            settings: Some(enabled_full),
            access: Some(NotificationAccessStatus::Active),
        }),
        None
    );
    assert_eq!(
        idle.set_notification_settings(disabled_full),
        Some(Command::SetNotificationSettings(disabled_full))
    );
    assert_eq!(
        idle.apply(Fact::NotificationSettingsSaveFailed(Some(enabled_full))),
        None
    );
    assert_eq!(idle.notifications().settings, disabled_full);
    assert_eq!(
        idle.notifications().access,
        NotificationAccessStatus::Disabled
    );
    assert_eq!(
        idle.notifications().status,
        NotificationSettingsStatus::SaveFailed
    );
}

#[test]
fn live_status_updates_snapshot_and_bumps_revision_only_on_change() {
    use librehup_wireless_wait::{IdleReason, LiveStatus, RadioState, WifiStatus};

    let mut idle = model(None);
    let initial_rev = idle.revision();
    let status = LiveStatus {
        bluetooth: RadioState::On,
        wifi: WifiStatus::Off,
        reason: IdleReason::WifiOff,
        ..LiveStatus::INITIAL
    };

    assert_eq!(idle.apply(Fact::LiveStatusChanged(status.clone())), None);
    assert_eq!(idle.snapshot().live_status, status);
    assert_ne!(idle.revision(), initial_rev);

    let after_first = idle.revision();
    assert_eq!(idle.apply(Fact::LiveStatusChanged(status)), None);
    assert_eq!(idle.revision(), after_first);
}

#[test]
fn unknown_usb_vehicle_confirmation_shows_label_and_confirms_when_granted() {
    use librehup_usb_transport::UsbVehicleIdentity;

    let mut device = model(None);
    let granted = UsbCable::Vehicle(VehicleApproval::Granted);
    let identity = UsbVehicleIdentity::new(
        "MotorWorks",
        "Touring",
        Some("Roadster Unit".to_owned()),
        Some("1.0".to_owned()),
        Some("HU-99".to_owned()),
    );

    assert_eq!(device.apply(Fact::UsbCable(granted)), None);
    assert_eq!(
        device.apply(Fact::UsbVehicleConfirmationNeeded(identity.clone())),
        None
    );
    assert_eq!(
        device.connection(),
        Connection::UsbConfirmation {
            label: Some("Roadster Unit".to_owned()),
        }
    );

    assert_eq!(
        device.act(DeviceAction::ConfirmUsbVehicle),
        Some(Command::ConfirmUsbVehicle(identity))
    );
    assert_eq!(device.connection(), idle_with(granted));
}

#[test]
fn unknown_usb_vehicle_confirmation_transitions_to_usb_approval_when_approval_needed() {
    use librehup_usb_transport::UsbVehicleIdentity;

    let mut device = model(None);
    let needed = UsbCable::Vehicle(VehicleApproval::Needed);
    let unlabeled = UsbVehicleIdentity::new("MotorWorks", "", None, None, None);

    assert_eq!(device.apply(Fact::UsbCable(needed)), None);
    assert_eq!(
        device.apply(Fact::UsbVehicleConfirmationNeeded(unlabeled.clone())),
        None
    );
    assert_eq!(
        device.connection(),
        Connection::UsbConfirmation { label: None }
    );

    assert_eq!(
        device.act(DeviceAction::ConfirmUsbVehicle),
        Some(Command::ConfirmUsbVehicle(unlabeled))
    );
    assert_eq!(
        device.connection(),
        Connection::UsbApproval(UsbApproval::Explained)
    );
}

#[test]
fn unknown_usb_vehicle_confirmation_dismisses_and_clears_on_detach_without_interrupting_session() {
    use librehup_usb_transport::UsbVehicleIdentity;

    let mut device = model(None);
    let granted = UsbCable::Vehicle(VehicleApproval::Granted);
    let identity = UsbVehicleIdentity::new(
        "MotorWorks",
        "Touring",
        Some("Passenger Car".to_owned()),
        None,
        None,
    );

    assert_eq!(device.apply(Fact::UsbCable(granted)), None);
    assert_eq!(
        device.apply(Fact::UsbVehicleConfirmationNeeded(identity.clone())),
        None
    );
    assert_eq!(
        device.act(DeviceAction::DismissUsbVehicle),
        Some(Command::DismissUsbVehicle)
    );
    assert_eq!(device.connection(), idle_with(granted));

    assert_eq!(
        device.apply(Fact::UsbVehicleConfirmationNeeded(identity.clone())),
        None
    );
    assert_eq!(device.apply(Fact::UsbCable(UsbCable::Detached)), None);
    assert_eq!(device.connection(), Connection::NotConnected(IDLE));

    assert_eq!(device.apply(Fact::UsbCable(granted)), None);
    assert_eq!(
        device.apply(Fact::UsbVehicleConfirmationNeeded(identity.clone())),
        None
    );
    assert_eq!(device.apply(Fact::UsbVehicleConfirmationCleared), None);
    assert_eq!(device.connection(), idle_with(granted));

    let session = SessionId::new(1);
    assert_eq!(
        device.apply(Fact::StreamAttached {
            session,
            connecting: Connecting::usb(),
        }),
        Some(Command::Consent(session))
    );
    assert_eq!(
        device.apply(Fact::UsbVehicleConfirmationNeeded(identity)),
        None
    );
    assert_eq!(
        device.connection(),
        Connection::Connecting(Connecting::usb())
    );
}

#[test]
fn queued_usb_vehicle_confirmation_surfaces_when_leaving_choosing_vehicle_and_clears_on_detach() {
    use librehup_usb_transport::UsbVehicleIdentity;

    let wagon = vehicle(Some("Wagon"), "01");
    let granted = UsbCable::Vehicle(VehicleApproval::Granted);
    let identity = UsbVehicleIdentity::new(
        "MotorWorks",
        "Touring",
        Some("Roadster Unit".to_owned()),
        Some("1.0".to_owned()),
        Some("SN-77".to_owned()),
    );

    let mut queued = model(None);
    assert_eq!(queued.apply(Fact::UsbCable(granted)), None);
    assert_eq!(
        queued.apply(Fact::VehiclesListed(vec![wagon.clone()])),
        None
    );
    assert_eq!(
        queued.apply(Fact::UsbVehicleConfirmationNeeded(identity.clone())),
        None
    );
    assert_eq!(
        queued.connection(),
        Connection::ChoosingVehicle {
            vehicles: vec![wagon.clone()],
        }
    );
    assert_eq!(queued.act(DeviceAction::GoBack), None);
    assert_eq!(
        queued.connection(),
        Connection::UsbConfirmation {
            label: Some("Roadster Unit".to_owned()),
        }
    );

    let mut detached = model(None);
    assert_eq!(detached.apply(Fact::UsbCable(granted)), None);
    assert_eq!(
        detached.apply(Fact::VehiclesListed(vec![wagon.clone()])),
        None
    );
    assert_eq!(
        detached.apply(Fact::UsbVehicleConfirmationNeeded(identity.clone())),
        None
    );
    assert_eq!(detached.apply(Fact::UsbCable(UsbCable::Detached)), None);
    assert_eq!(detached.act(DeviceAction::GoBack), None);
    assert_eq!(detached.connection(), Connection::NotConnected(IDLE));

    let mut cleared = model(None);
    assert_eq!(cleared.apply(Fact::UsbCable(granted)), None);
    assert_eq!(cleared.apply(Fact::VehiclesListed(vec![wagon])), None);
    assert_eq!(
        cleared.apply(Fact::UsbVehicleConfirmationNeeded(identity)),
        None
    );
    assert_eq!(cleared.apply(Fact::UsbVehicleConfirmationCleared), None);
    assert_eq!(cleared.act(DeviceAction::GoBack), None);
    assert_eq!(cleared.connection(), idle_with(granted));
}

#[test]
fn confirming_stale_or_detached_usb_vehicle_returns_to_not_connected() {
    use librehup_usb_transport::UsbVehicleIdentity;

    let mut device = model(None);
    let identity = UsbVehicleIdentity::new(
        "MotorWorks",
        "Touring",
        Some("Roadster Unit".to_owned()),
        None,
        None,
    );

    assert_eq!(
        device.apply(Fact::UsbVehicleConfirmationNeeded(identity)),
        None
    );
    assert_eq!(
        device.connection(),
        Connection::UsbConfirmation {
            label: Some("Roadster Unit".to_owned()),
        }
    );
    assert_eq!(device.act(DeviceAction::ConfirmUsbVehicle), None);
    assert_eq!(device.connection(), Connection::NotConnected(IDLE));
}

#[test]
fn every_connection_sub_screen_back_action_returns_to_not_connected() {
    use librehup_usb_transport::UsbVehicleIdentity;

    let wagon = vehicle(Some("Wagon"), "01");

    let mut choosing = model(None);
    assert_eq!(choosing.apply(Fact::VehiclesListed(vec![wagon])), None);

    let certificate = certificate_opened(VehicleCertificate::default());

    let mut usb_explained = model(None);
    assert_eq!(
        usb_explained.apply(Fact::UsbCable(UsbCable::Vehicle(VehicleApproval::Needed))),
        None
    );
    assert_eq!(usb_explained.act(DeviceAction::ConnectOverUsb), None);

    let mut usb_refused = model(None);
    assert_eq!(
        usb_refused.apply(Fact::UsbCable(UsbCable::Vehicle(VehicleApproval::Refused))),
        None
    );

    let mut nearby_explained = model(None);
    assert_eq!(
        nearby_explained.apply(Fact::NearbyDevicesNeeded {
            refusal: Refusal::Denied,
            vehicle: None,
        }),
        None
    );

    let mut nearby_refused = model(None);
    assert_eq!(
        nearby_refused.apply(Fact::NearbyDevicesNeeded {
            refusal: Refusal::NoLongerAsked,
            vehicle: None,
        }),
        None
    );

    let mut usb_confirm = model(None);
    assert_eq!(
        usb_confirm.apply(Fact::UsbCable(UsbCable::Vehicle(VehicleApproval::Granted))),
        None
    );
    assert_eq!(
        usb_confirm.apply(Fact::UsbVehicleConfirmationNeeded(UsbVehicleIdentity::new(
            "MotorWorks",
            "Touring",
            None,
            None,
            None,
        ))),
        None
    );

    for (name, mut sub_screen) in [
        ("ChoosingVehicle", choosing),
        ("VehicleCertificate", certificate),
        ("UsbApproval(Explained)", usb_explained),
        ("UsbApproval(Refused)", usb_refused),
        ("NearbyDevices(Explained)", nearby_explained),
        ("NearbyDevices(NoLongerAsked)", nearby_refused),
        ("UsbConfirmation", usb_confirm),
    ] {
        let Some(action) = sub_screen.connection().back_action() else {
            panic!("{name} must have a back_action");
        };
        let command = sub_screen.act(action);
        assert!(
            matches!(
                command,
                None | Some(Command::DismissUsbVehicle | Command::DisarmSafeMode)
            ),
            "{name} returned unexpected command: {command:?}"
        );
        assert!(
            matches!(sub_screen.connection(), Connection::NotConnected(_)),
            "{name} did not return to NotConnected: {:?}",
            sub_screen.connection()
        );
    }
}

#[test]
fn open_settings_action_emits_open_settings_command_when_idle_and_connected() {
    let mut idle = model(None);
    assert_eq!(
        idle.act(DeviceAction::OpenSettings),
        Some(Command::OpenSettings)
    );

    let session = SessionId::new(9);
    assert_eq!(
        idle.apply(Fact::StreamAttached {
            session,
            connecting: Connecting::usb(),
        }),
        Some(Command::Consent(session))
    );
    assert_eq!(idle.apply(Fact::VehicleReached(session)), None);
    assert_eq!(
        idle.act(DeviceAction::OpenSettings),
        Some(Command::OpenSettings)
    );
}

#[test]
fn security_settings_update_dependency_and_fail_closed_recovery_in_device_model() {
    let mut idle = model(None);
    assert_eq!(
        idle.snapshot().security_settings,
        ConnectionSecuritySettings::default()
    );
    assert_eq!(
        idle.snapshot().security_settings_status,
        SecuritySettingsStatus::Ready
    );

    assert_eq!(idle.act(DeviceAction::SetRelockWhenSetDown(false)), None);
    assert_eq!(
        idle.snapshot().security_settings,
        ConnectionSecuritySettings::new(false, true)
    );

    let rev = idle.revision();
    let expected_on = ConnectionSecuritySettings::new(true, true);
    assert_eq!(
        idle.act(DeviceAction::SetRequireUnlock(true)),
        Some(Command::SetSecuritySettings(expected_on))
    );
    assert_ne!(idle.revision(), rev);
    assert_eq!(idle.snapshot().security_settings, expected_on);
    assert_eq!(idle.apply(Fact::SecuritySettingsChanged(expected_on)), None);

    let relock_off = ConnectionSecuritySettings::new(true, false);
    assert_eq!(
        idle.act(DeviceAction::SetRelockWhenSetDown(false)),
        Some(Command::SetSecuritySettings(relock_off))
    );
    assert_eq!(idle.snapshot().security_settings, relock_off);

    assert_eq!(
        idle.apply(Fact::SecuritySettingsSaveFailed(Some(expected_on))),
        None
    );
    assert_eq!(idle.snapshot().security_settings, expected_on);
    assert_eq!(
        idle.snapshot().security_settings_status,
        SecuritySettingsStatus::SaveFailed
    );

    assert_eq!(
        idle.act(DeviceAction::RefreshSecuritySettings),
        Some(Command::LoadSecuritySettings)
    );
    assert_eq!(
        idle.snapshot().security_settings_status,
        SecuritySettingsStatus::Ready
    );

    assert_eq!(idle.apply(Fact::SecuritySettingsLoaded(None)), None);
    assert_eq!(
        idle.snapshot().security_settings,
        ConnectionSecuritySettings::FAIL_CLOSED
    );
    assert_eq!(
        idle.snapshot().security_settings_status,
        SecuritySettingsStatus::LoadFailed
    );
    assert_eq!(idle.act(DeviceAction::SetRequireUnlock(false)), None);
    assert_eq!(idle.act(DeviceAction::SetRelockWhenSetDown(false)), None);

    assert_eq!(
        idle.apply(Fact::SecuritySettingsLoaded(Some(relock_off))),
        None
    );
    assert_eq!(idle.snapshot().security_settings, relock_off);
    assert_eq!(
        idle.snapshot().security_settings_status,
        SecuritySettingsStatus::Ready
    );
}

#[test]
fn security_settings_load_failed_fact_displays_fail_closed_and_updates_confirmed_baseline() {
    let mut idle = model(None);
    assert_eq!(
        idle.snapshot().security_settings,
        ConnectionSecuritySettings::default()
    );
    let rev = idle.revision();
    assert_eq!(idle.apply(Fact::SecuritySettingsLoadFailed), None);
    assert_ne!(idle.revision(), rev);
    assert_eq!(
        idle.snapshot().security_settings,
        ConnectionSecuritySettings::FAIL_CLOSED
    );
    assert_eq!(
        idle.snapshot().security_settings_status,
        SecuritySettingsStatus::LoadFailed
    );
    assert_eq!(idle.act(DeviceAction::SetRequireUnlock(false)), None);
    assert_eq!(idle.act(DeviceAction::SetRelockWhenSetDown(true)), None);

    assert_eq!(idle.apply(Fact::SecuritySettingsSaveFailed(None)), None);
    assert_eq!(
        idle.snapshot().security_settings,
        ConnectionSecuritySettings::FAIL_CLOSED
    );
    assert_eq!(
        idle.snapshot().security_settings_status,
        SecuritySettingsStatus::LoadFailed
    );
}

#[test]
fn lock_all_apps_updates_policy_preserves_rules_and_respects_load_failure() {
    let chat = AppAccessKey::package("org.example.chat");
    let maps = AppAccessKey::package("org.example.maps");
    let initial = AppAccessPolicy::from_rules([(maps.clone(), AppAccess::Hidden)]);

    let mut idle = model(None);
    assert_eq!(idle.apply(Fact::AppAccessChanged(initial.clone())), None);

    let rev = idle.revision();
    assert_eq!(
        idle.act(DeviceAction::SetLockAllApps(true)),
        Some(Command::SetLockAllApps(true))
    );
    assert_ne!(idle.revision(), rev);
    assert!(idle.snapshot().app_access.lock_all());
    assert_eq!(idle.snapshot().app_access.rule(&chat), AppAccess::Shown);
    assert_eq!(idle.snapshot().app_access.access(&chat), AppAccess::Locked);
    assert_eq!(idle.snapshot().app_access.access(&maps), AppAccess::Hidden);

    assert_eq!(idle.apply(Fact::AppAccessSaveFailed(None)), None);
    assert!(!idle.snapshot().app_access.lock_all());
    assert_eq!(
        idle.snapshot().app_access_status,
        AppAccessStatus::SaveFailed
    );

    assert_eq!(idle.apply(Fact::AppAccessLoadFailed), None);
    assert_eq!(idle.act(DeviceAction::SetLockAllApps(true)), None);
}
