// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use lavashell_core::prelude::{
    Density, Dp, Insets, Point, Rect, Role, Size, TextScaling, Viewport,
};
use librehup_aap_identity::CertificateFailure;
use librehup_language::Language;
use librehup_screens_test_support::{SupportError, encloses};
use librehup_usb_transport::{UsbCable, VehicleApproval};
use librehup_wireless_transport::{FailureReason, WirelessStage};

use super::{
    DEVICE, SYSTEM_BARS, Shown, TestError, TestResult, connected, device, vehicle, vehicle_screen,
    vehicle_screen_with_pixels,
};
use crate::controls::ButtonAction;
use crate::copy;
use crate::metrics::{
    BUTTON_HORIZONTAL, BUTTON_VERTICAL, LARGE_BUTTON, PANEL_TOP, ROW_MINIMUM, SHORTEST_OVERVIEW,
    SMALL_BUTTON, STAGE_ROW,
};
use crate::overview::LOADER_TURN;
use crate::part::Part;
use crate::presentation::Offer;
use crate::words::Words;
use crate::{
    AutomaticStart, Connecting, Connection, ConnectionStart, DeviceAction, IdleSurroundings,
    NearbyDevicesAsk, UsbApproval, VehicleCertificate,
};

fn idle() -> Connection {
    Connection::NotConnected(IdleSurroundings::default())
}

fn usb_vehicle(vehicle: VehicleApproval, automatic_start: AutomaticStart) -> Connection {
    Connection::NotConnected(IdleSurroundings {
        usb: UsbCable::Vehicle(vehicle),
        automatic_start,
        ..IdleSurroundings::default()
    })
}

fn taps_send(connection: Connection, actions: &[DeviceAction]) -> TestResult {
    let mut shown = Shown::new(connection)?;
    for action in actions {
        shown.screen.tap(&Part::Control(action.clone()).tag())?;
        shown.screen.frame()?;
    }
    assert_eq!(*shown.sent.borrow(), actions);
    Ok(())
}

#[test]
fn taps_on_usb_confirmation_screens_send_confirm_and_dismiss() -> TestResult {
    for label in [Some("Rental Head Unit".to_owned()), None] {
        taps_send(
            Connection::UsbConfirmation { label },
            &[
                DeviceAction::ConfirmUsbVehicle,
                DeviceAction::DismissUsbVehicle,
            ],
        )?;
    }
    Ok(())
}

#[test]
fn taps_on_every_screen_send_the_actions_of_their_controls() -> TestResult {
    let first = vehicle("Sample vehicle", "01")?;
    let second = vehicle("Héritage wagon", "02")?;
    taps_send(idle(), &[DeviceAction::ConnectWirelessly])?;
    taps_send(
        usb_vehicle(VehicleApproval::Needed, AutomaticStart::NeedsNearbyDevices),
        &[
            DeviceAction::OpenAppSettings,
            DeviceAction::ConnectOverUsb,
            DeviceAction::ConnectWirelessly,
        ],
    )?;
    taps_send(
        Connection::UsbApproval(UsbApproval::Explained),
        &[
            DeviceAction::ContinueUsbApproval,
            DeviceAction::SkipUsbApproval,
        ],
    )?;
    for ask in [NearbyDevicesAsk::Explained, NearbyDevicesAsk::RefusedOnce] {
        taps_send(
            Connection::NearbyDevices(ask),
            &[
                DeviceAction::AskForNearbyDevices,
                DeviceAction::SkipNearbyDevices,
            ],
        )?;
    }
    taps_send(
        Connection::NearbyDevices(NearbyDevicesAsk::NoLongerAsked),
        &[
            DeviceAction::OpenAppSettings,
            DeviceAction::SkipNearbyDevices,
        ],
    )?;
    taps_send(
        Connection::UsbApproval(UsbApproval::Refused),
        &[
            DeviceAction::ConnectOverUsb,
            DeviceAction::ConnectWirelessly,
        ],
    )?;
    taps_send(
        Connection::Failed {
            reason: FailureReason::VpnRequired,
            stage: None,
            remembered_vehicle: None,
        },
        &[
            DeviceAction::OpenVpnSettings,
            DeviceAction::ConnectWirelessly,
        ],
    )?;
    taps_send(
        Connection::ChoosingVehicle {
            vehicles: vec![first.clone(), second.clone()],
        },
        &[
            DeviceAction::ChooseVehicle(second.address),
            DeviceAction::ChooseVehicle(first.address.clone()),
            DeviceAction::RefreshVehicles,
            DeviceAction::OpenBluetoothSettings,
            DeviceAction::GoBack,
        ],
    )?;
    taps_send(
        Connection::Connecting(Connecting::wireless(
            first.clone(),
            WirelessStage::Bluetooth,
        )),
        &[DeviceAction::StopConnection],
    )?;
    taps_send(
        connected(
            ConnectionStart::Wireless(first),
            Some(vehicle_screen(1380, 620)?),
        )?,
        &[DeviceAction::StopConnection],
    )?;
    taps_send(
        Connection::Failed {
            reason: FailureReason::BluetoothOff,
            stage: None,
            remembered_vehicle: None,
        },
        &[
            DeviceAction::ConnectWirelessly,
            DeviceAction::OpenBluetoothSettings,
        ],
    )
}

#[test]
fn taps_on_idle_screens_with_a_remembered_vehicle_send_their_actions() -> TestResult {
    let remembered = vehicle("Sample vehicle", "01")?;
    taps_send(
        Connection::NotConnected(IdleSurroundings {
            remembered_vehicle: Some(remembered.clone()),
            ..IdleSurroundings::default()
        }),
        &[
            DeviceAction::ConnectWirelessly,
            DeviceAction::ChooseAnotherVehicle,
        ],
    )?;
    taps_send(
        Connection::NotConnected(IdleSurroundings {
            usb: UsbCable::Vehicle(VehicleApproval::Granted),
            remembered_vehicle: Some(remembered.clone()),
            ..IdleSurroundings::default()
        }),
        &[
            DeviceAction::ConnectOverUsb,
            DeviceAction::ConnectWirelessly,
            DeviceAction::ChooseAnotherVehicle,
        ],
    )?;
    taps_send(
        Connection::Failed {
            reason: FailureReason::VehicleWifiNotStarted,
            stage: Some(WirelessStage::VehicleWifiStart),
            remembered_vehicle: Some(remembered.clone()),
        },
        &[
            DeviceAction::ConnectWirelessly,
            DeviceAction::OpenBluetoothSettings,
            DeviceAction::ChooseAnotherVehicle,
        ],
    )?;
    taps_send(
        Connection::Failed {
            reason: FailureReason::VpnCoversVehicle,
            stage: Some(WirelessStage::WifiJoin),
            remembered_vehicle: Some(remembered),
        },
        &[
            DeviceAction::OpenVpnSettings,
            DeviceAction::ConnectWirelessly,
            DeviceAction::ChooseAnotherVehicle,
        ],
    )
}

fn vehicle_certificate_screens() -> [(VehicleCertificate, Vec<DeviceAction>); 10] {
    let ready = |consent_granted: bool| VehicleCertificate::Ready {
        version: Some("16.4.651".to_owned()),
        from_installed_app: !consent_granted,
        consent_granted,
        rejected_by_vehicle: true,
    };
    let failed = |has_saved, updates_allowed, cause| VehicleCertificate::Failed {
        has_saved,
        updates_allowed,
        rejected_by_vehicle: false,
        cause,
    };
    [
        (
            VehicleCertificate::Needed {
                updates_allowed: false,
                rejected_by_vehicle: true,
            },
            vec![
                DeviceAction::AllowVehicleCertificate,
                DeviceAction::DeclineVehicleCertificate,
                DeviceAction::GoBack,
            ],
        ),
        (
            VehicleCertificate::Needed {
                updates_allowed: true,
                rejected_by_vehicle: true,
            },
            vec![
                DeviceAction::DownloadVehicleCertificate,
                DeviceAction::RevokeVehicleCertificateConsent,
                DeviceAction::GoBack,
            ],
        ),
        (
            VehicleCertificate::Declined {
                rejected_by_vehicle: false,
            },
            vec![DeviceAction::AllowVehicleCertificate, DeviceAction::GoBack],
        ),
        (VehicleCertificate::Working, vec![DeviceAction::GoBack]),
        (
            ready(true),
            vec![
                DeviceAction::CheckVehicleCertificateUpdate,
                DeviceAction::RevokeVehicleCertificateConsent,
                DeviceAction::RemoveVehicleCertificate,
                DeviceAction::GoBack,
            ],
        ),
        (
            ready(false),
            vec![
                DeviceAction::AllowVehicleCertificateUpdates,
                DeviceAction::RemoveVehicleCertificate,
                DeviceAction::GoBack,
            ],
        ),
        (
            failed(true, true, CertificateFailure::HttpStatus(503)),
            vec![
                DeviceAction::RetryVehicleCertificate,
                DeviceAction::RevokeVehicleCertificateConsent,
                DeviceAction::RemoveVehicleCertificate,
                DeviceAction::GoBack,
            ],
        ),
        (
            failed(true, false, CertificateFailure::HttpStatus(503)),
            vec![
                DeviceAction::AllowVehicleCertificateUpdates,
                DeviceAction::RemoveVehicleCertificate,
                DeviceAction::GoBack,
            ],
        ),
        (
            failed(false, true, CertificateFailure::NetworkUnreachable),
            vec![
                DeviceAction::RetryVehicleCertificate,
                DeviceAction::RevokeVehicleCertificateConsent,
                DeviceAction::GoBack,
            ],
        ),
        (
            failed(false, false, CertificateFailure::LocalStorage),
            vec![DeviceAction::AllowVehicleCertificate, DeviceAction::GoBack],
        ),
    ]
}

#[test]
fn every_vehicle_certificate_screen_sends_the_actions_of_its_controls() -> TestResult {
    for (certificate, actions) in vehicle_certificate_screens() {
        taps_send(Connection::VehicleCertificate(certificate), &actions)?;
    }
    Ok(())
}

#[test]
fn vehicle_certificate_screens_compose_no_overview() -> TestResult {
    for (certificate, _) in vehicle_certificate_screens() {
        let shown = Shown::new(Connection::VehicleCertificate(certificate))?;
        assert!(
            shown
                .screen
                .view()
                .bounds_of(&Part::Overview.tag())
                .is_none()
        );
    }
    Ok(())
}

#[test]
fn the_vehicle_certificate_row_of_the_idle_screen_opens_the_vehicle_certificate() -> TestResult {
    for (vehicle_certificate, _) in vehicle_certificate_screens() {
        let idle = Connection::NotConnected(IdleSurroundings {
            vehicle_certificate,
            ..IdleSurroundings::default()
        });
        taps_send(idle, &[DeviceAction::OpenVehicleCertificate])?;
    }
    Ok(())
}

#[test]
fn a_screen_composes_no_control_its_state_does_not_offer() -> TestResult {
    let shown = Shown::new(idle())?;
    for absent in [
        DeviceAction::RefreshVehicles,
        DeviceAction::GoBack,
        DeviceAction::OpenBluetoothSettings,
        DeviceAction::StopConnection,
        DeviceAction::ConnectOverUsb,
        DeviceAction::OpenAppSettings,
    ] {
        assert!(
            shown
                .screen
                .view()
                .bounds_of(&Part::Control(absent).tag())
                .is_none()
        );
    }
    Ok(())
}

#[test]
fn the_screen_follows_its_state_without_a_new_view() -> TestResult {
    let mut shown = Shown::new(idle())?;
    let connecting = Connecting::wireless(
        vehicle("Sample vehicle", "01")?,
        WirelessStage::VehicleWifiStart,
    );
    shown.state.set(device(Connection::Connecting(connecting)));
    shown.screen.frame()?;

    let bounds = |action| shown.screen.view().bounds_of(&Part::Control(action).tag());
    assert!(bounds(DeviceAction::ConnectWirelessly).is_none());
    assert!(bounds(DeviceAction::StopConnection).is_some());
    Ok(())
}

#[test]
fn the_panel_and_the_action_bar_stay_inside_the_system_bars() -> TestResult {
    let shown = Shown::new(Connection::ChoosingVehicle {
        vehicles: vec![vehicle("Sample vehicle", "01")?],
    })?;
    let panel = shown.screen.bounds(&Part::Panel.tag())?;
    let bar = shown.screen.bounds(&Part::ActionBar.tag())?;

    assert!(panel.y >= SYSTEM_BARS.top);
    assert!(panel.y + panel.height <= bar.y);
    assert!(bar.y + bar.height <= DEVICE.height - SYSTEM_BARS.bottom);
    Ok(())
}

#[test]
fn a_later_stage_lies_above_an_earlier_one() -> TestResult {
    for current in WirelessStage::ALL {
        let connecting = Connecting::wireless(vehicle("Sample vehicle", "01")?, current);
        let shown = Shown::new(Connection::Connecting(connecting))?;
        let top = |stage| {
            (shown.screen)
                .bounds(&Part::Stage(stage).tag())
                .map(|rect| rect.y)
        };
        for later in WirelessStage::ALL {
            for earlier in WirelessStage::ALL {
                if later.step() > earlier.step() {
                    assert!(top(later)? < top(earlier)?);
                }
            }
        }
    }
    Ok(())
}

#[test]
fn a_usb_connection_passes_only_the_projection_stage() -> TestResult {
    let shown = Shown::new(Connection::Connecting(Connecting::usb()))?;
    for stage in WirelessStage::ALL {
        let composed = shown.screen.view().bounds_of(&Part::Stage(stage).tag());
        assert_eq!(composed.is_some(), stage == WirelessStage::Projection);
    }
    Ok(())
}

#[test]
fn the_vehicle_screen_keeps_its_aspect_ratio_inside_the_overview() -> TestResult {
    for (width, height, pixel_aspect_ratio, shape) in [
        (1380, 620, 1.0, 1380.0 / 620.0),
        (1080, 1080, 1.0, 1.0),
        (800, 1280, 1.0, 800.0 / 1280.0),
        (1280, 720, 1.5, 1920.0 / 720.0),
        (1280, 720, 0.75, 960.0 / 720.0),
    ] {
        let screen = vehicle_screen_with_pixels(width, height, pixel_aspect_ratio)?;
        let shown = Shown::new(connected(ConnectionStart::Usb, Some(screen))?)?;
        let frame = shown.screen.bounds(&Part::VehicleScreen.tag())?;
        let overview = shown.screen.bounds(&Part::Overview.tag())?;

        let ratio = frame.width.get() / frame.height.get();
        assert!((ratio - shape).abs() < 1e-6, "{width}x{height}: {ratio}");
        assert!(frame.x >= overview.x && frame.y >= overview.y);
        assert!(frame.x + frame.width <= overview.x + overview.width);
        assert!(frame.y + frame.height <= overview.y + overview.height);
    }
    Ok(())
}

#[test]
fn many_vehicles_scroll_and_leave_the_overview_its_shortest_height() -> TestResult {
    let vehicles = (10..30)
        .map(|octet| vehicle("Sample vehicle", &octet.to_string()))
        .collect::<Result<_, _>>()?;
    let shown = Shown::new(Connection::ChoosingVehicle { vehicles })?;
    let panel = shown.screen.bounds(&Part::Panel.tag())?;
    let bar = shown.screen.bounds(&Part::ActionBar.tag())?;
    let overview = shown.screen.bounds(&Part::Overview.tag())?;

    assert!(panel.y + panel.height <= bar.y);
    assert!(overview.height >= SHORTEST_OVERVIEW);
    Ok(())
}

#[test]
fn the_loader_of_a_running_stage_keeps_turning() -> TestResult {
    let connecting =
        Connecting::wireless(vehicle("Sample vehicle", "01")?, WirelessStage::WifiJoin);
    let mut running = Shown::new(Connection::Connecting(connecting))?;
    let mut connected = Shown::new(connected(ConnectionStart::Usb, None)?)?;

    assert!(matches!(
        running.screen.settle(LOADER_TURN),
        Err(SupportError::StillMoving { .. })
    ));
    connected.screen.settle(Duration::ZERO)?;
    Ok(())
}

const LABELLED: [ButtonAction; 21] = [
    ButtonAction::Offer(Offer::ConnectWirelessly),
    ButtonAction::Offer(Offer::OpenBluetoothSettings),
    ButtonAction::Offer(Offer::OpenAppSettings),
    ButtonAction::StopConnection,
    ButtonAction::Offer(Offer::ConnectOverUsb),
    ButtonAction::Offer(Offer::ConfirmUsbVehicle),
    ButtonAction::Offer(Offer::DismissUsbVehicle),
    ButtonAction::Offer(Offer::ContinueUsbApproval),
    ButtonAction::Offer(Offer::SkipUsbApproval),
    ButtonAction::Offer(Offer::AskForNearbyDevices),
    ButtonAction::Offer(Offer::SkipNearbyDevices),
    ButtonAction::Offer(Offer::OpenVpnSettings),
    ButtonAction::Offer(Offer::GoBack),
    ButtonAction::Offer(Offer::AllowVehicleCertificate),
    ButtonAction::Offer(Offer::AllowVehicleCertificateUpdates),
    ButtonAction::Offer(Offer::DownloadVehicleCertificate),
    ButtonAction::Offer(Offer::DeclineVehicleCertificate),
    ButtonAction::Offer(Offer::CheckVehicleCertificateUpdate),
    ButtonAction::Offer(Offer::RevokeVehicleCertificateConsent),
    ButtonAction::Offer(Offer::RemoveVehicleCertificate),
    ButtonAction::Offer(Offer::RetryVehicleCertificate),
];

fn action_states() -> Result<Vec<Connection>, TestError> {
    let mut states = vec![
        idle(),
        Connection::NotConnected(IdleSurroundings {
            remembered_vehicle: Some(vehicle("Vehicle", "01")?),
            ..IdleSurroundings::default()
        }),
        usb_vehicle(VehicleApproval::Granted, AutomaticStart::Available),
        Connection::UsbApproval(UsbApproval::Explained),
        Connection::UsbApproval(UsbApproval::Refused),
        Connection::UsbConfirmation { label: None },
        Connection::UsbConfirmation {
            label: Some("Rental Head Unit".to_owned()),
        },
        Connection::NearbyDevices(NearbyDevicesAsk::Explained),
        Connection::NearbyDevices(NearbyDevicesAsk::RefusedOnce),
        Connection::NearbyDevices(NearbyDevicesAsk::NoLongerAsked),
        Connection::ChoosingVehicle {
            vehicles: Vec::new(),
        },
        Connection::ChoosingVehicle {
            vehicles: vec![vehicle("Vehicle", "01")?],
        },
        Connection::Connecting(Connecting::usb()),
        connected(ConnectionStart::Usb, None)?,
    ];
    let failures = [
        FailureReason::BluetoothOff,
        FailureReason::BluetoothUnavailable,
        FailureReason::PermissionMissing,
        FailureReason::WifiNotJoined,
        FailureReason::VehicleWifiNotStarted,
        FailureReason::VehicleWifiDisabled,
        FailureReason::ProjectionAlreadyStarted,
        FailureReason::SetupUnsupported,
        FailureReason::ConnectionFailed,
        FailureReason::VpnCoversVehicle,
        FailureReason::VpnRequired,
        FailureReason::VehicleNotPaired,
        FailureReason::CheckDevice,
    ];
    states.extend(failures.map(|reason| Connection::Failed {
        reason,
        stage: None,
        remembered_vehicle: None,
    }));
    states.extend(
        vehicle_certificate_screens()
            .map(|(certificate, _)| Connection::VehicleCertificate(certificate)),
    );
    Ok(states)
}

fn labelled_buttons(shown: &Shown) -> Result<Vec<(ButtonAction, Rect, Rect)>, TestError> {
    let buttons = (LABELLED.into_iter())
        .filter_map(|action| {
            let device_action = action.action();
            let label = shown
                .screen
                .view()
                .bounds_of(&Part::ButtonLabel(device_action.clone()).tag())?;
            let button = shown.screen.bounds(&Part::Control(device_action).tag());
            Some(button.map(|button| (action, button, label)))
        })
        .collect::<Result<Vec<_>, _>>()?;
    assert!(!buttons.is_empty(), "{:?}", shown.state.get().connection);
    Ok(buttons)
}

#[test]
fn every_button_label_lies_inside_its_button_on_a_narrow_device_at_any_text_scale() -> TestResult {
    let narrow = Viewport::new(Size::new(Dp::new(320.0), Dp::new(640.0)), Density::ONE);
    let doubled = TextScaling::linear(2.0).ok_or(TestError::Scaling)?;
    let scales = [TextScaling::default(), doubled];
    for (scaling, language) in scales
        .iter()
        .flat_map(|scaling| Language::ALL.map(|language| (scaling, language)))
    {
        for connection in action_states()? {
            let mut shown = Shown::scaled(connection, scaling.clone(), language)?;
            shown.screen.set_viewport(narrow);
            shown.screen.frame()?;
            for (action, button, label) in labelled_buttons(&shown)? {
                let needed = shown
                    .screen
                    .measured(copy::button_label(Words::of(language), action), label.width)?;
                let text = Rect::new(label.x, label.y, needed.width, needed.height);
                let inside = button.inset(Insets::xy(BUTTON_HORIZONTAL, BUTTON_VERTICAL));

                assert!(
                    encloses(inside, text),
                    "{scaling:?} {language:?} {action:?} {text:?}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn a_button_whose_label_fits_one_line_has_its_least_height_with_the_label_in_the_middle()
-> TestResult {
    for connection in action_states()? {
        let shown = Shown::new(connection)?;
        for (action, button, label) in labelled_buttons(&shown)? {
            assert!(
                [SMALL_BUTTON, LARGE_BUTTON].contains(&button.height),
                "{action:?} {button:?}"
            );
            assert_eq!(label.center().y, button.center().y, "{action:?}");
        }
    }
    Ok(())
}

fn populated_live_status(car: &librehup_wireless_transport::PairedVehicle) -> crate::LiveStatus {
    use librehup_wireless_wait::{
        AttemptOutcome, ConnectedAudioProfiles, IdleReason, LastAttempt, Link, LiveStatus,
        RadioState, RememberedVehicleStatus, VehiclePresence, WifiStatus, WirelessPath,
    };

    LiveStatus {
        bluetooth: RadioState::On,
        wifi: WifiStatus::On,
        vehicle: VehiclePresence::Remembered(RememberedVehicleStatus {
            vehicle: car.clone(),
            link: Link::Working,
            link_age: Some(Duration::from_secs(75)),
            reconnected_after_drop: Some(Duration::from_secs(42)),
            audio_profiles: ConnectedAudioProfiles {
                hands_free: true,
                media: true,
            },
            listen_active: true,
        }),
        reason: IdleReason::WaitingForVehicle {
            active_dial: true,
            listening: true,
        },
        last_attempt: Some(LastAttempt {
            path: WirelessPath::RememberedWifi,
            stage: Some(WirelessStage::Projection),
            outcome: AttemptOutcome::ProjectionRefused,
            ago: Some(Duration::from_secs(60)),
        }),
    }
}

#[test]
fn all_five_stage_rows_and_active_card_never_overlap_across_device_widths_and_languages()
-> TestResult {
    let car = vehicle("Sample vehicle", "01")?;
    let status = populated_live_status(&car);
    let viewports = [Size::new(Dp::new(360.0), Dp::new(800.0)), DEVICE];
    let descending = [
        WirelessStage::Projection,
        WirelessStage::WifiJoin,
        WirelessStage::VehicleWifiStart,
        WirelessStage::WifiDetails,
        WirelessStage::Bluetooth,
    ];

    for size in viewports {
        for language in Language::ALL {
            for current in WirelessStage::ALL {
                let connections = [
                    Connection::Connecting(Connecting::wireless(car.clone(), current)),
                    Connection::Failed {
                        reason: FailureReason::VehicleWifiNotStarted,
                        stage: Some(current),
                        remembered_vehicle: Some(car.clone()),
                    },
                ];
                for connection in connections {
                    let mut shown = Shown::sized(connection, language, size)?;
                    let mut next = shown.state.get();
                    next.live_status = status.clone();
                    shown.state.set(next);
                    shown.screen.frame()?;

                    let overview = shown.screen.bounds(&Part::Overview.tag())?;
                    let live_status = shown.screen.bounds(&Part::LiveStatus.tag())?;
                    assert!(
                        overview.y + overview.height <= live_status.y,
                        "{size:?} {language:?} {current:?}: overview {overview:?} overlaps live_status {live_status:?}"
                    );

                    let stage_rects: Vec<_> = descending
                        .iter()
                        .map(|stage| shown.screen.bounds(&Part::Stage(*stage).tag()))
                        .collect::<Result<_, _>>()?;

                    for (stage, rect) in descending.iter().zip(&stage_rects) {
                        assert!(
                            encloses(overview, *rect),
                            "{size:?} {language:?} {current:?}: overview {overview:?} does not enclose {stage:?} {rect:?}"
                        );
                    }
                    for pair in stage_rects.windows(2) {
                        let (upper, lower) = (pair[0], pair[1]);
                        assert!(
                            upper.y + upper.height <= lower.y,
                            "{size:?} {language:?} {current:?}: stage {upper:?} overlaps {lower:?}"
                        );
                    }

                    let vehicle_label = shown
                        .screen
                        .text_bounds_inside(Words::of(language).vehicle, overview)
                        .unwrap_or_else(|| {
                            panic!("{size:?} {language:?} {current:?}: missing Vehicle label inside {overview:?}")
                        });
                    assert!(
                        vehicle_label.y + vehicle_label.height <= stage_rects[0].y,
                        "{size:?} {language:?} {current:?}: vehicle label {vehicle_label:?} overlaps top stage {:?}",
                        stage_rects[0]
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn disconnected_and_broken_link_overviews_never_overlap_rows_and_keep_compact_status_card()
-> TestResult {
    let car = vehicle("Sample vehicle", "01")?;
    let status = populated_live_status(&car);
    let viewports = [Size::new(Dp::new(360.0), Dp::new(800.0)), DEVICE];

    for size in viewports {
        for language in Language::ALL {
            let connections = [
                Connection::NotConnected(IdleSurroundings {
                    remembered_vehicle: Some(car.clone()),
                    ..IdleSurroundings::default()
                }),
                Connection::Failed {
                    reason: FailureReason::ConnectionFailed,
                    stage: None,
                    remembered_vehicle: Some(car.clone()),
                },
            ];
            for connection in connections {
                let mut shown = Shown::sized(connection, language, size)?;
                let mut next = shown.state.get();
                next.live_status = status.clone();
                shown.state.set(next);
                shown.screen.frame()?;

                let overview = shown.screen.bounds(&Part::Overview.tag())?;
                let live_status = shown.screen.bounds(&Part::LiveStatus.tag())?;
                assert!(
                    overview.y + overview.height <= live_status.y,
                    "{size:?} {language:?}: overview {overview:?} overlaps live_status {live_status:?}"
                );
                assert!(
                    live_status.height <= ROW_MINIMUM + Dp::new(24.0),
                    "{size:?} {language:?}: live status card too tall: {live_status:?}"
                );
                let lines = shown.screen.texts_inside(live_status);
                assert!(
                    lines.len() <= 2,
                    "{size:?} {language:?}: expected at most title + 1 summary line, got {lines:?}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn remembered_vehicle_card_shows_trailing_chevron_and_omits_choose_another_vehicle_button()
-> TestResult {
    let car = vehicle("Sample vehicle", "01")?;

    for language in Language::ALL {
        let words = Words::of(language);
        let states = [
            Connection::NotConnected(IdleSurroundings {
                remembered_vehicle: Some(car.clone()),
                ..IdleSurroundings::default()
            }),
            Connection::NotConnected(IdleSurroundings {
                usb: UsbCable::Vehicle(VehicleApproval::Granted),
                remembered_vehicle: Some(car.clone()),
                ..IdleSurroundings::default()
            }),
            Connection::Failed {
                reason: FailureReason::ConnectionFailed,
                stage: None,
                remembered_vehicle: Some(car.clone()),
            },
        ];
        for connection in states {
            let mut shown = Shown::scaled(connection, TextScaling::default(), language)?;

            assert!(
                !shown.shows_drawn_text(words.action_choose_another_vehicle),
                "{language:?}: redundant Choose another vehicle button must not render"
            );
            assert!(
                shown
                    .screen
                    .view()
                    .accessibility()
                    .nodes
                    .values()
                    .any(|node| {
                        node.role == Role::Button
                            && node.name.as_deref() == Some(words.action_choose_another_vehicle)
                    }),
                "{language:?}: tappable vehicle row must expose accessible label"
            );
            assert!(
                shown
                    .screen
                    .view()
                    .bounds_of(&Part::ButtonLabel(DeviceAction::ChooseAnotherVehicle).tag())
                    .is_none()
            );

            let panel = shown.screen.bounds(&Part::Panel.tag())?;
            let vehicle_card = shown
                .screen
                .bounds(&Part::Control(DeviceAction::ChooseAnotherVehicle).tag())?;
            assert!(
                encloses(panel, vehicle_card),
                "{language:?}: vehicle card {vehicle_card:?} should sit inside panel {panel:?}"
            );

            let trailing_half = Rect::new(
                vehicle_card.x + vehicle_card.width * 0.75,
                vehicle_card.y,
                vehicle_card.width * 0.25,
                vehicle_card.height,
            );
            assert!(
                shown.screen.path_bounds_inside(trailing_half).is_some(),
                "{language:?}: expected trailing chevron inside {trailing_half:?} of {vehicle_card:?}"
            );

            shown.tap_part(&Part::Control(DeviceAction::ChooseAnotherVehicle))?;
            assert_eq!(*shown.sent.borrow(), [DeviceAction::ChooseAnotherVehicle]);
        }
    }
    Ok(())
}

fn scroll_panel_to(shown: &mut Shown, target: &Part) -> TestResult {
    let panel = shown.screen.bounds(&Part::Panel.tag())?;
    let middle = panel.center();
    let lifted = Point::new(middle.x, panel.y + PANEL_TOP);
    for _ in 0..8 {
        let rect = shown.screen.bounds(&target.tag())?;
        if encloses(panel, rect) {
            return Ok(());
        }
        shown.screen.swipe(middle, lifted)?;
        shown.screen.advance(Duration::from_millis(250))?;
        let after = shown.screen.bounds(&target.tag())?;
        if after.y >= rect.y {
            break;
        }
    }
    Ok(())
}

#[test]
fn stage_rows_never_overlap_or_overflow_at_double_text_scale() -> TestResult {
    let car = vehicle("Sample vehicle", "01")?;
    let status = populated_live_status(&car);
    let doubled = TextScaling::linear(2.0).ok_or(TestError::Scaling)?;
    let viewports = [
        Size::new(Dp::new(360.0), Dp::new(640.0)),
        Size::new(Dp::new(360.0), Dp::new(800.0)),
    ];
    let descending = [
        WirelessStage::Projection,
        WirelessStage::WifiJoin,
        WirelessStage::VehicleWifiStart,
        WirelessStage::WifiDetails,
        WirelessStage::Bluetooth,
    ];

    for size in viewports {
        for language in Language::ALL {
            let words = Words::of(language);
            for current in WirelessStage::ALL {
                let stage_states = [
                    Connection::Connecting(Connecting::wireless(car.clone(), current)),
                    Connection::Failed {
                        reason: FailureReason::VehicleWifiNotStarted,
                        stage: Some(current),
                        remembered_vehicle: Some(car.clone()),
                    },
                ];
                for connection in stage_states {
                    let mut shown = Shown::scaled(connection, doubled.clone(), language)?;
                    let mut next = shown.state.get();
                    next.live_status = status.clone();
                    shown.state.set(next);
                    shown.screen.set_viewport(Viewport::new(size, Density::ONE));
                    shown.screen.frame()?;

                    let overview = shown.screen.bounds(&Part::Overview.tag())?;
                    let live_status = shown.screen.bounds(&Part::LiveStatus.tag())?;
                    assert!(
                        overview.y + overview.height <= live_status.y,
                        "{size:?} {language:?} {current:?}: overview {overview:?} overlaps live_status {live_status:?}"
                    );

                    let stage_rects: Vec<_> = descending
                        .iter()
                        .map(|stage| shown.screen.bounds(&Part::Stage(*stage).tag()))
                        .collect::<Result<_, _>>()?;
                    for (stage, rect) in descending.iter().zip(&stage_rects) {
                        assert!(
                            encloses(overview, *rect) && rect.height >= STAGE_ROW,
                            "{size:?} {language:?} {current:?}: stage {stage:?} {rect:?} outside {overview:?}"
                        );
                    }
                    for pair in stage_rects.windows(2) {
                        let (upper, lower) = (pair[0], pair[1]);
                        assert!(
                            upper.y + upper.height <= lower.y,
                            "{size:?} {language:?} {current:?}: stage {upper:?} overlaps {lower:?}"
                        );
                    }
                    for stage in descending {
                        scroll_panel_to(&mut shown, &Part::Stage(stage))?;
                        let rect = shown.screen.bounds(&Part::Stage(stage).tag())?;
                        let label_rect = shown
                            .screen
                            .text_bounds_inside(copy::stage_label(words, stage), rect)
                            .unwrap_or_else(|| {
                                panic!(
                                    "{size:?} {language:?} {current:?}: missing label for {stage:?} inside {rect:?}"
                                )
                            });
                        assert!(
                            encloses(rect, label_rect),
                            "{size:?} {language:?} {current:?}: stage {stage:?} {rect:?} overflows label {label_rect:?}"
                        );
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn vehicle_reached_no_vehicle_and_choosing_overviews_fit_at_double_text_scale() -> TestResult {
    let car = vehicle("Sample vehicle", "01")?;
    let second = vehicle("Second vehicle", "02")?;
    let doubled = TextScaling::linear(2.0).ok_or(TestError::Scaling)?;
    let viewports = [
        Size::new(Dp::new(360.0), Dp::new(640.0)),
        Size::new(Dp::new(360.0), Dp::new(800.0)),
    ];

    for size in viewports {
        for language in Language::ALL {
            let words = Words::of(language);
            let screen = Some(vehicle_screen(1380, 620)?);
            for reached_screen in [screen, None] {
                let mut shown = Shown::scaled(
                    connected(ConnectionStart::Wireless(car.clone()), reached_screen)?,
                    doubled.clone(),
                    language,
                )?;
                shown.screen.set_viewport(Viewport::new(size, Density::ONE));
                shown.screen.frame()?;
                let overview = shown.screen.bounds(&Part::Overview.tag())?;
                let frame = shown.screen.bounds(&Part::VehicleScreen.tag())?;
                assert!(
                    frame.width > Dp::ZERO && frame.height > Dp::ZERO,
                    "{size:?} {language:?}: vehicle screen frame collapsed: {frame:?}"
                );
                assert!(
                    encloses(overview, frame),
                    "{size:?} {language:?}: vehicle screen {frame:?} outside overview {overview:?}"
                );
                assert!(
                    overview.height >= frame.height + Dp::new(250.0),
                    "{size:?} {language:?}: overview {overview:?} too short for 5 dots below {frame:?}"
                );
            }

            let mut no_vehicle = Shown::scaled(
                Connection::ChoosingVehicle {
                    vehicles: Vec::new(),
                },
                doubled.clone(),
                language,
            )?;
            no_vehicle
                .screen
                .set_viewport(Viewport::new(size, Density::ONE));
            no_vehicle.screen.frame()?;
            scroll_panel_to(&mut no_vehicle, &Part::Overview)?;
            let overview = no_vehicle.screen.bounds(&Part::Overview.tag())?;
            let hint = no_vehicle
                .screen
                .text_bounds_inside(words.no_vehicle_paired, overview)
                .unwrap_or_else(|| {
                    panic!(
                        "{size:?} {language:?}: missing no_vehicle_paired hint inside {overview:?}"
                    )
                });
            assert!(
                encloses(overview, hint),
                "{size:?} {language:?}: no_vehicle_paired hint {hint:?} clipped by {overview:?}"
            );

            let mut choosing = Shown::scaled(
                Connection::ChoosingVehicle {
                    vehicles: vec![car.clone(), second.clone()],
                },
                doubled.clone(),
                language,
            )?;
            choosing
                .screen
                .set_viewport(Viewport::new(size, Density::ONE));
            choosing.screen.frame()?;
            let overview = choosing.screen.bounds(&Part::Overview.tag())?;
            let first_row = choosing
                .screen
                .bounds(&Part::Control(DeviceAction::ChooseVehicle(car.address.clone())).tag())?;
            assert!(
                overview.height >= SHORTEST_OVERVIEW,
                "{size:?} {language:?}: choosing overview too short: {overview:?}"
            );
            assert!(
                first_row.height >= ROW_MINIMUM,
                "{size:?} {language:?}: vehicle list row collapsed: {first_row:?}"
            );
            assert!(
                overview.y + overview.height <= first_row.y,
                "{size:?} {language:?}: choosing overview {overview:?} overlaps row {first_row:?}"
            );
        }
    }
    Ok(())
}
