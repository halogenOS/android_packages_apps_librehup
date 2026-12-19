// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_bootstrap::{Error as BootstrapError, StartRefusal};
use librehup_wireless_transport::{
    ConnectError, ControlFailure, FailureReason, InterfaceName, WirelessStage,
};

#[test]
fn stage_steps_count_from_one_to_the_number_of_stages() {
    let mut steps: Vec<u8> = WirelessStage::ALL.map(WirelessStage::step).to_vec();
    steps.sort_unstable();
    let expected: Vec<u8> = (1..).take(WirelessStage::ALL.len()).collect();
    assert_eq!(steps, expected);
}

#[test]
fn only_a_vpn_an_unpaired_vehicle_an_unsupported_setup_or_a_phone_check_waits_for_a_person() {
    let waiting: Vec<_> = [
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
    ]
    .into_iter()
    .filter(|reason| reason.needs_person())
    .collect();

    assert_eq!(
        waiting,
        [
            FailureReason::SetupUnsupported,
            FailureReason::VpnCoversVehicle,
            FailureReason::VpnRequired,
            FailureReason::VehicleNotPaired,
            FailureReason::CheckDevice,
        ]
    );
}

#[test]
fn an_empty_interface_name_is_no_interface() {
    assert_eq!(InterfaceName::new(String::new()), None);
}

#[test]
fn projection_already_started_maps_to_its_own_failure_reason() {
    let error: ConnectError<()> =
        ConnectError::Control(ControlFailure::Handshake(BootstrapError::StartRefused {
            status: StartRefusal::ProjectionAlreadyStarted,
        }));
    assert_eq!(error.reason(), FailureReason::ProjectionAlreadyStarted);
    assert!(!error.reason().needs_person());
}

#[test]
fn vehicle_wifi_disabled_maps_to_its_own_failure_reason() {
    let error: ConnectError<()> =
        ConnectError::Control(ControlFailure::Handshake(BootstrapError::StartRefused {
            status: StartRefusal::VehicleWifiDisabled,
        }));
    assert_eq!(error.reason(), FailureReason::VehicleWifiDisabled);
    assert!(!error.reason().needs_person());
}
