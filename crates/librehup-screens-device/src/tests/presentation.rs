// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_identity::CertificateFailure;
use librehup_projection_api::VehicleDisplay;
use librehup_settings_core::TimeOfDay;
use librehup_usb_transport::{UsbCable, VehicleApproval};
use librehup_wireless_transport::{FailureReason, WirelessStage};
use librehup_wireless_wait::{IdleReason, RadioState};

use super::{TestResult, vehicle, vehicle_screen};
use crate::presentation::{
    Actions, Blocker, NearbyRow, Offer, Overview, Presentation, Row, Status, VehicleRow,
};
use crate::{
    AutomaticStart, Connecting, Connection, ConnectionStart, DeviceAction, IdleSurroundings,
    LiveStatus, NearbyDevicesAsk, UsbApproval, VehicleCertificate,
};

fn present(connection: &Connection) -> Presentation<'_> {
    Presentation::of(connection, &LiveStatus::INITIAL)
}

#[test]
fn a_connection_counts_its_steps_among_the_stages_of_its_start() -> TestResult {
    let vehicle = vehicle("Sample vehicle", "01")?;
    for stage in WirelessStage::ALL {
        let wireless = Connection::Connecting(Connecting::wireless(vehicle.clone(), stage));
        let expected = Status::Step {
            number: usize::from(stage.step()),
            count: WirelessStage::ALL.len(),
        };
        assert_eq!(present(&wireless).status, expected);
    }
    let usb = Connection::Connecting(Connecting::usb());
    let only = Status::Step {
        number: 1,
        count: 1,
    };
    assert_eq!(present(&usb).status, only);
    Ok(())
}

#[test]
fn each_connection_start_shows_its_own_row() -> TestResult {
    let vehicle = vehicle("Sample vehicle", "01")?;
    let since = Some(TimeOfDay::new(9, 41)?);
    let connected = |start| Connection::Connected {
        start,
        since,
        display: VehicleDisplay::Device,
        screen: None,
    };
    let usb = [
        Connection::Connecting(Connecting::usb()),
        connected(ConnectionStart::Usb),
    ];
    for connection in &usb {
        assert_eq!(present(connection).rows, [Row::Usb]);
    }
    let forwarded = [
        Connection::Connecting(Connecting::forwarded()),
        connected(ConnectionStart::Forwarded),
    ];
    for connection in &forwarded {
        assert_eq!(present(connection).rows, [Row::Forwarded]);
    }
    let wireless = [
        Connection::Connecting(Connecting::wireless(
            vehicle.clone(),
            WirelessStage::WifiJoin,
        )),
        connected(ConnectionStart::Wireless(vehicle.clone())),
    ];
    for connection in &wireless {
        assert_eq!(
            present(connection).rows,
            [Row::Vehicle(&vehicle, VehicleRow::Shown)]
        );
    }
    Ok(())
}

#[test]
fn every_paired_vehicle_gets_a_row_to_choose_it_by() -> TestResult {
    let vehicles = vec![
        vehicle("Sample vehicle", "01")?,
        vehicle("Héritage wagon", "02")?,
    ];
    let choosing = Connection::ChoosingVehicle {
        vehicles: vehicles.clone(),
    };
    let rows = present(&choosing).rows;

    let expected: Vec<_> = vehicles
        .iter()
        .map(|vehicle| Row::Vehicle(vehicle, VehicleRow::Choosable))
        .collect();
    assert_eq!(rows, expected);
    Ok(())
}

#[test]
fn the_vehicle_screen_follows_what_the_vehicle_shows() -> TestResult {
    let screen = Some(vehicle_screen(1280, 720)?);
    for display in [VehicleDisplay::Device, VehicleDisplay::OwnScreen] {
        let connection = Connection::Connected {
            start: ConnectionStart::Usb,
            since: Some(TimeOfDay::new(9, 41)?),
            display,
            screen,
        };
        let overview = present(&connection).overview;
        assert!(
            matches!(overview, Some(Overview::VehicleReached { display: shown, screen: reported, .. })
                if shown == display && reported == screen)
        );
    }
    Ok(())
}

#[test]
fn a_connection_shows_since_when_it_runs_once_the_device_clock_is_read() -> TestResult {
    let connected = |since| Connection::Connected {
        start: ConnectionStart::Usb,
        since,
        display: VehicleDisplay::Device,
        screen: None,
    };
    let since = TimeOfDay::new(9, 41)?;

    assert_eq!(
        present(&connected(Some(since))).status,
        Status::Since(since)
    );
    assert_eq!(present(&connected(None)).status, Status::AppName);
    Ok(())
}

#[test]
fn a_missing_permission_offers_the_app_settings_first() {
    let failed = Connection::Failed {
        reason: FailureReason::PermissionMissing,
        stage: None,
        remembered_vehicle: None,
    };
    let presentation = present(&failed);

    assert_eq!(
        presentation.rows,
        [Row::Blocked(Blocker::PermissionMissing)]
    );
    assert_eq!(
        presentation.actions,
        Actions::MainAndSecond {
            main: Offer::OpenAppSettings,
            second: Some(Offer::ConnectWirelessly),
        }
    );
}

#[test]
fn a_vehicle_on_the_cable_gets_its_row_and_offers_the_cable_first() {
    for vehicle in [
        VehicleApproval::Granted,
        VehicleApproval::Needed,
        VehicleApproval::Refused,
    ] {
        let idle = Connection::NotConnected(IdleSurroundings {
            usb: UsbCable::Vehicle(vehicle),
            ..IdleSurroundings::default()
        });
        let presentation = present(&idle);

        assert_eq!(
            presentation.rows,
            [
                Row::UsbVehicle(vehicle),
                Row::VehicleCertificate(&VehicleCertificate::default())
            ]
        );
        assert_eq!(
            presentation.actions,
            Actions::MainAndSecond {
                main: Offer::ConnectOverUsb,
                second: Some(Offer::ConnectWirelessly),
            }
        );
    }
}

#[test]
fn a_cable_without_a_vehicle_and_no_cable_offer_only_the_wireless_connection() {
    for usb in [UsbCable::Detached, UsbCable::HostOnly] {
        let idle = Connection::NotConnected(IdleSurroundings {
            usb,
            ..IdleSurroundings::default()
        });
        let presentation = present(&idle);

        assert_eq!(
            presentation.rows,
            [Row::VehicleCertificate(&VehicleCertificate::default())]
        );
        assert_eq!(
            presentation.actions,
            Actions::MainAndSecond {
                main: Offer::ConnectWirelessly,
                second: None,
            }
        );
    }
}

#[test]
fn the_idle_rows_list_the_automatic_start_then_the_cable_then_the_vehicle_certificate() {
    let idle = Connection::NotConnected(IdleSurroundings {
        usb: UsbCable::Vehicle(VehicleApproval::Needed),
        automatic_start: AutomaticStart::NeedsNearbyDevices,
        vehicle_certificate: VehicleCertificate::Working,
        remembered_vehicle: None,
    });

    assert_eq!(
        present(&idle).rows,
        [
            Row::AutomaticStartBlocked,
            Row::UsbVehicle(VehicleApproval::Needed),
            Row::VehicleCertificate(&VehicleCertificate::Working)
        ]
    );
}

#[test]
fn the_usb_approval_is_explained_before_it_is_asked_and_offers_both_ways_once_refused() {
    let actions = |approval| present(&Connection::UsbApproval(approval)).actions;

    assert_eq!(
        actions(UsbApproval::Explained),
        Actions::MainAndSecond {
            main: Offer::ContinueUsbApproval,
            second: Some(Offer::SkipUsbApproval),
        }
    );
    assert_eq!(
        actions(UsbApproval::Refused),
        Actions::MainAndSecond {
            main: Offer::ConnectOverUsb,
            second: Some(Offer::ConnectWirelessly),
        }
    );
}

#[test]
fn usb_confirmation_presents_optional_label_row_and_confirm_dismiss_actions() {
    let unlabeled = Connection::UsbConfirmation { label: None };
    let unlabeled_presentation = present(&unlabeled);
    assert_eq!(unlabeled_presentation.rows, Vec::new());
    assert_eq!(
        unlabeled_presentation.actions,
        Actions::MainAndSecond {
            main: Offer::ConfirmUsbVehicle,
            second: Some(Offer::DismissUsbVehicle),
        }
    );

    let labeled = Connection::UsbConfirmation {
        label: Some("Rental Head Unit".to_owned()),
    };
    let labeled_presentation = present(&labeled);
    assert_eq!(
        labeled_presentation.rows,
        [Row::UsbVehicleLabel("Rental Head Unit")]
    );
    assert_eq!(
        labeled_presentation.actions,
        Actions::MainAndSecond {
            main: Offer::ConfirmUsbVehicle,
            second: Some(Offer::DismissUsbVehicle),
        }
    );
}

#[test]
fn connection_back_action_maps_every_sub_screen_and_skips_top_level_states() {
    assert_eq!(
        Connection::ChoosingVehicle {
            vehicles: Vec::new()
        }
        .back_action(),
        Some(DeviceAction::GoBack)
    );
    assert_eq!(
        Connection::VehicleCertificate(VehicleCertificate::default()).back_action(),
        Some(DeviceAction::GoBack)
    );
    assert_eq!(
        Connection::UsbApproval(UsbApproval::Explained).back_action(),
        Some(DeviceAction::SkipUsbApproval)
    );
    assert_eq!(
        Connection::UsbApproval(UsbApproval::Refused).back_action(),
        Some(DeviceAction::SkipUsbApproval)
    );
    assert_eq!(
        Connection::NearbyDevices(NearbyDevicesAsk::Explained).back_action(),
        Some(DeviceAction::SkipNearbyDevices)
    );
    assert_eq!(
        Connection::UsbConfirmation { label: None }.back_action(),
        Some(DeviceAction::DismissUsbVehicle)
    );
    assert_eq!(
        Connection::NotConnected(IdleSurroundings::default()).back_action(),
        None
    );
    assert_eq!(
        Connection::Connecting(Connecting::usb()).back_action(),
        None
    );
    assert_eq!(
        Connection::Connected {
            start: ConnectionStart::Usb,
            since: None,
            display: VehicleDisplay::Device,
            screen: None,
        }
        .back_action(),
        None
    );
    assert_eq!(
        Connection::Failed {
            reason: FailureReason::ConnectionFailed,
            stage: None,
            remembered_vehicle: None,
        }
        .back_action(),
        None
    );
}

#[test]
fn a_failure_with_a_remedy_offers_that_remedy_before_the_wireless_connection() {
    for (reason, remedy) in [
        (FailureReason::VpnCoversVehicle, Offer::OpenVpnSettings),
        (FailureReason::VpnRequired, Offer::OpenVpnSettings),
        (
            FailureReason::VehicleNotPaired,
            Offer::OpenBluetoothSettings,
        ),
        (FailureReason::BluetoothOff, Offer::OpenBluetoothSettings),
    ] {
        let failed = Connection::Failed {
            reason,
            stage: None,
            remembered_vehicle: None,
        };

        assert_eq!(
            present(&failed).actions,
            Actions::MainAndSecond {
                main: remedy,
                second: Some(Offer::ConnectWirelessly),
            }
        );
    }
    let check_phone = Connection::Failed {
        reason: FailureReason::CheckDevice,
        stage: None,
        remembered_vehicle: None,
    };
    assert_eq!(
        present(&check_phone).actions,
        Actions::MainAndSecond {
            main: Offer::ConnectWirelessly,
            second: Some(Offer::OpenBluetoothSettings),
        }
    );
}

#[test]
fn a_remembered_vehicle_on_the_idle_screen_is_changeable_without_a_duplicate_action_button()
-> TestResult {
    let remembered = vehicle("Sample vehicle", "01")?;
    let idle = Connection::NotConnected(IdleSurroundings {
        remembered_vehicle: Some(remembered.clone()),
        ..IdleSurroundings::default()
    });
    let presentation = present(&idle);

    assert_eq!(
        presentation.rows,
        [
            Row::Vehicle(&remembered, VehicleRow::Changeable),
            Row::VehicleCertificate(&VehicleCertificate::default()),
        ]
    );
    assert_eq!(
        presentation.actions,
        Actions::MainAndSecond {
            main: Offer::ConnectWirelessly,
            second: None,
        }
    );

    let with_usb = Connection::NotConnected(IdleSurroundings {
        usb: UsbCable::Vehicle(VehicleApproval::Granted),
        remembered_vehicle: Some(remembered.clone()),
        ..IdleSurroundings::default()
    });
    let with_usb_presentation = present(&with_usb);
    assert_eq!(
        with_usb_presentation.rows,
        [
            Row::UsbVehicle(VehicleApproval::Granted),
            Row::Vehicle(&remembered, VehicleRow::Changeable),
            Row::VehicleCertificate(&VehicleCertificate::default()),
        ]
    );
    assert_eq!(
        with_usb_presentation.actions,
        Actions::MainAndSecond {
            main: Offer::ConnectOverUsb,
            second: Some(Offer::ConnectWirelessly),
        }
    );
    Ok(())
}

#[test]
fn a_failure_with_a_remembered_vehicle_preserves_settings_and_keeps_the_vehicle_changeable()
-> TestResult {
    let remembered = vehicle("Sample vehicle", "01")?;
    let without_remedy = Connection::Failed {
        reason: FailureReason::VehicleWifiNotStarted,
        stage: Some(WirelessStage::VehicleWifiStart),
        remembered_vehicle: Some(remembered.clone()),
    };
    let presentation = present(&without_remedy);
    assert_eq!(
        presentation.rows,
        [Row::Vehicle(&remembered, VehicleRow::Changeable)]
    );
    assert_eq!(
        presentation.actions,
        Actions::MainAndSecond {
            main: Offer::ConnectWirelessly,
            second: Some(Offer::OpenBluetoothSettings),
        }
    );

    let with_remedy = Connection::Failed {
        reason: FailureReason::VpnCoversVehicle,
        stage: Some(WirelessStage::WifiJoin),
        remembered_vehicle: Some(remembered.clone()),
    };
    let remedy_presentation = present(&with_remedy);
    assert_eq!(
        remedy_presentation.rows,
        [Row::Vehicle(&remembered, VehicleRow::Changeable)]
    );
    assert_eq!(
        remedy_presentation.actions,
        Actions::MainAndSecond {
            main: Offer::OpenVpnSettings,
            second: Some(Offer::ConnectWirelessly),
        }
    );
    Ok(())
}

#[test]
fn asking_for_nearby_devices_offers_another_ask_until_the_system_no_longer_asks() {
    for (ask, row, main) in [
        (
            NearbyDevicesAsk::Explained,
            NearbyRow::Asked,
            Offer::AskForNearbyDevices,
        ),
        (
            NearbyDevicesAsk::RefusedOnce,
            NearbyRow::Refused,
            Offer::AskForNearbyDevices,
        ),
        (
            NearbyDevicesAsk::NoLongerAsked,
            NearbyRow::Refused,
            Offer::OpenAppSettings,
        ),
    ] {
        let connection = Connection::NearbyDevices(ask);
        let presentation = present(&connection);

        assert_eq!(presentation.rows, [Row::NearbyDevices(row)], "{ask:?}");
        assert_eq!(
            presentation.actions,
            Actions::MainAndSecond {
                main,
                second: Some(Offer::SkipNearbyDevices),
            },
            "{ask:?}"
        );
    }
}

fn ready(consent_granted: bool, rejected_by_vehicle: bool) -> VehicleCertificate {
    VehicleCertificate::Ready {
        version: None,
        from_installed_app: !consent_granted,
        consent_granted,
        rejected_by_vehicle,
    }
}

fn failed(has_saved: bool, updates_allowed: bool, cause: CertificateFailure) -> VehicleCertificate {
    VehicleCertificate::Failed {
        has_saved,
        updates_allowed,
        rejected_by_vehicle: false,
        cause,
    }
}

const fn needed(updates_allowed: bool) -> VehicleCertificate {
    VehicleCertificate::Needed {
        updates_allowed,
        rejected_by_vehicle: false,
    }
}

const fn back_and_main(main: Offer, middle: Option<Offer>, beside_back: Offer) -> Actions {
    Actions::BackAndMain {
        main,
        middle,
        beside_back,
    }
}

#[test]
fn a_vehicle_certificate_screen_offers_its_own_actions() {
    let cases = [
        (
            needed(false),
            back_and_main(
                Offer::AllowVehicleCertificate,
                None,
                Offer::DeclineVehicleCertificate,
            ),
        ),
        (
            needed(true),
            back_and_main(
                Offer::DownloadVehicleCertificate,
                None,
                Offer::RevokeVehicleCertificateConsent,
            ),
        ),
        (
            VehicleCertificate::Declined {
                rejected_by_vehicle: false,
            },
            Actions::MainAndSecond {
                main: Offer::AllowVehicleCertificate,
                second: Some(Offer::GoBack),
            },
        ),
        (
            VehicleCertificate::Working,
            Actions::MainAndSecond {
                main: Offer::GoBack,
                second: None,
            },
        ),
        (
            ready(true, false),
            back_and_main(
                Offer::CheckVehicleCertificateUpdate,
                Some(Offer::RevokeVehicleCertificateConsent),
                Offer::RemoveVehicleCertificate,
            ),
        ),
        (
            ready(false, false),
            back_and_main(
                Offer::AllowVehicleCertificateUpdates,
                None,
                Offer::RemoveVehicleCertificate,
            ),
        ),
        (
            failed(true, true, CertificateFailure::HttpStatus(503)),
            back_and_main(
                Offer::RetryVehicleCertificate,
                Some(Offer::RevokeVehicleCertificateConsent),
                Offer::RemoveVehicleCertificate,
            ),
        ),
        (
            failed(true, false, CertificateFailure::HttpStatus(503)),
            back_and_main(
                Offer::AllowVehicleCertificateUpdates,
                None,
                Offer::RemoveVehicleCertificate,
            ),
        ),
        (
            failed(false, true, CertificateFailure::NetworkUnreachable),
            back_and_main(
                Offer::RetryVehicleCertificate,
                None,
                Offer::RevokeVehicleCertificateConsent,
            ),
        ),
        (
            failed(false, false, CertificateFailure::LocalStorage),
            Actions::MainAndSecond {
                main: Offer::AllowVehicleCertificate,
                second: Some(Offer::GoBack),
            },
        ),
    ];
    for (certificate, actions) in cases {
        let rows: Vec<Row<'_>> = match certificate {
            VehicleCertificate::Failed { cause, .. } => vec![Row::VehicleCertificateFailed(cause)],
            VehicleCertificate::Needed { .. }
            | VehicleCertificate::Declined { .. }
            | VehicleCertificate::Working
            | VehicleCertificate::Ready { .. } => Vec::new(),
        };
        let connection = Connection::VehicleCertificate(certificate);
        let presentation = present(&connection);

        assert_eq!(presentation.overview, None, "{connection:?}");
        assert_eq!(presentation.actions, actions, "{connection:?}");
        assert_eq!(presentation.status, Status::AppName, "{connection:?}");
        assert_eq!(presentation.rows, rows, "{connection:?}");
    }
}

#[test]
fn a_vehicle_certificate_the_vehicle_rejected_shows_a_warning_row() {
    for certificate in [
        VehicleCertificate::Needed {
            updates_allowed: false,
            rejected_by_vehicle: true,
        },
        VehicleCertificate::Needed {
            updates_allowed: true,
            rejected_by_vehicle: true,
        },
        VehicleCertificate::Declined {
            rejected_by_vehicle: true,
        },
        ready(true, true),
        ready(false, true),
    ] {
        let connection = Connection::VehicleCertificate(certificate);
        let presentation = present(&connection);

        assert_eq!(presentation.overview, None, "{connection:?}");
        assert_eq!(
            presentation.rows,
            [Row::VehicleCertificateRejected],
            "{connection:?}"
        );
    }
}

#[test]
fn a_failed_vehicle_certificate_the_vehicle_rejected_shows_the_failure_and_the_warning() {
    let connection = Connection::VehicleCertificate(VehicleCertificate::Failed {
        has_saved: true,
        updates_allowed: true,
        rejected_by_vehicle: true,
        cause: CertificateFailure::NetworkUnreachable,
    });

    assert_eq!(
        present(&connection).rows,
        [
            Row::VehicleCertificateFailed(CertificateFailure::NetworkUnreachable),
            Row::VehicleCertificateRejected,
        ]
    );
}

#[test]
fn the_idle_screen_hides_initial_live_status_until_a_status_arrives() -> TestResult {
    let remembered = vehicle("Sample vehicle", "01")?;
    let idle = Connection::NotConnected(IdleSurroundings {
        remembered_vehicle: Some(remembered.clone()),
        ..IdleSurroundings::default()
    });

    assert_eq!(
        Presentation::of(&idle, &LiveStatus::INITIAL).rows,
        [
            Row::Vehicle(&remembered, VehicleRow::Changeable),
            Row::VehicleCertificate(&VehicleCertificate::default()),
        ]
    );

    let populated = LiveStatus {
        bluetooth: RadioState::On,
        reason: IdleReason::WaitingForVehicle {
            active_dial: false,
            listening: true,
        },
        ..LiveStatus::INITIAL
    };
    assert_eq!(
        Presentation::of(&idle, &populated).rows,
        [
            Row::LiveStatus(&populated),
            Row::Vehicle(&remembered, VehicleRow::Changeable),
            Row::VehicleCertificate(&VehicleCertificate::default()),
        ]
    );
    Ok(())
}
