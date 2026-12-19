// SPDX-License-Identifier: GPL-3.0-only
use librehup_aosp_permissions::Permission;
use librehup_projection_api::{SessionId, Transport, TransportId, TransportKind};
use librehup_wireless_transport::BluetoothAddress;

use super::{
    ConsentError, Coordinator, Platform, ServiceStartError, StartError, StopOutcome,
    WaitStartError, WirelessSession,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct FakeError;

#[derive(Clone, Copy, Default)]
enum ServiceAnswer {
    #[default]
    Starts,
    Fails,
    RefusesInBackground,
}

#[derive(Default)]
struct FakePlatform {
    missing: std::collections::BTreeSet<Permission>,
    calls: Vec<String>,
    service: ServiceAnswer,
}

impl Platform for FakePlatform {
    type Error = FakeError;

    fn missing_grants(
        &mut self,
        required: &std::collections::BTreeSet<Permission>,
    ) -> Result<std::collections::BTreeSet<Permission>, Self::Error> {
        self.calls.push("permissions".into());
        Ok(required.intersection(&self.missing).copied().collect())
    }

    fn start_service(&mut self) -> Result<(), ServiceStartError<Self::Error>> {
        self.calls.push("start-service".into());
        match self.service {
            ServiceAnswer::Starts => Ok(()),
            ServiceAnswer::Fails => Err(ServiceStartError::Failed(FakeError)),
            ServiceAnswer::RefusesInBackground => {
                Err(ServiceStartError::NotAllowedInBackground(FakeError))
            }
        }
    }

    fn stop_service(&mut self) -> Result<(), Self::Error> {
        self.calls.push("stop-service".into());
        Ok(())
    }

    fn stop_session(&mut self, id: SessionId) -> Result<(), Self::Error> {
        self.calls.push(format!("shutdown:{}", id.as_u64()));
        Ok(())
    }
}

fn usb() -> Transport {
    Transport::new(TransportId::new("usb:test"), TransportKind::Usb)
}

fn vehicle() -> BluetoothAddress {
    BluetoothAddress::new("01:02:03:04:05:06").unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn usb_waits_for_explicit_consent_and_session_end_stops_the_service() {
    let mut coordinator = Coordinator::new();
    let mut platform = FakePlatform::default();
    let id = coordinator
        .accessory(usb(), &mut platform)
        .unwrap_or_else(|error| panic!("{error:?}"));

    assert!(
        coordinator
            .consent(SessionId::new(id.as_u64() + 1))
            .is_err()
    );
    assert_eq!(coordinator.consent(id), Ok(usb()));
    assert!(
        coordinator
            .session_finished(id, &mut platform)
            .unwrap_or_else(|error| panic!("{error:?}"))
    );
    assert_eq!(platform.calls, ["start-service", "stop-service"]);
}

#[test]
fn a_forwarded_stream_starts_the_service_for_a_forwarded_receiver() {
    let mut coordinator = Coordinator::new();
    let mut platform = FakePlatform::default();
    let forwarded = Transport::new(TransportId::new("forwarded:test"), TransportKind::Forwarded);
    let id = coordinator
        .accessory(forwarded.clone(), &mut platform)
        .unwrap_or_else(|error| panic!("{error:?}"));

    assert_eq!(coordinator.consent(id), Ok(forwarded));
    assert_eq!(platform.calls, ["start-service"]);
}

#[test]
fn a_service_start_refused_in_the_background_refuses_the_wait_and_leaves_nothing_running() {
    let mut coordinator = Coordinator::new();
    let mut platform = FakePlatform {
        service: ServiceAnswer::RefusesInBackground,
        ..FakePlatform::default()
    };

    let refused = coordinator.start_wait(&vehicle(), &mut platform);

    assert!(matches!(
        refused,
        Err(WaitStartError::BackgroundStartRefused(FakeError))
    ));
    assert!(!coordinator.is_waiting());
    assert_eq!(platform.calls, ["permissions", "start-service"]);
}

#[test]
fn a_service_that_fails_to_start_is_the_platform_failure_of_a_wait_and_of_an_accessory() {
    let mut coordinator = Coordinator::new();
    let mut platform = FakePlatform {
        service: ServiceAnswer::Fails,
        ..FakePlatform::default()
    };

    let wait = coordinator.start_wait(&vehicle(), &mut platform);
    let accessory = coordinator.accessory(usb(), &mut platform);

    assert!(matches!(wait, Err(WaitStartError::Platform(FakeError))));
    assert!(matches!(accessory, Err(StartError::Platform(FakeError))));
}

#[test]
fn an_accessory_refused_in_the_background_is_its_platform_failure() {
    let mut coordinator = Coordinator::new();
    let mut platform = FakePlatform {
        service: ServiceAnswer::RefusesInBackground,
        ..FakePlatform::default()
    };

    let accessory = coordinator.accessory(usb(), &mut platform);

    assert!(matches!(accessory, Err(StartError::Platform(FakeError))));
}

#[test]
fn a_wait_needs_the_nearby_permissions_and_its_connection_becomes_a_session() {
    let mut coordinator = Coordinator::new();
    let mut platform = FakePlatform {
        missing: std::collections::BTreeSet::from([
            Permission::PostNotifications,
            Permission::BluetoothConnect,
            Permission::NearbyWifiDevices,
        ]),
        ..FakePlatform::default()
    };

    let denied = coordinator.start_wait(&vehicle(), &mut platform);
    assert!(matches!(denied, Err(WaitStartError::MissingPermissions)));
    assert!(!coordinator.is_waiting());

    platform.missing = std::collections::BTreeSet::from([Permission::PostNotifications]);
    assert!(coordinator.start_wait(&vehicle(), &mut platform).is_ok());
    assert!(coordinator.start_wait(&vehicle(), &mut platform).is_ok());
    assert_eq!(
        coordinator.wait_connected(),
        Ok(Some(WirelessSession {
            id: SessionId::new(1),
            transport: Transport::new(
                TransportId::new("wireless:01:02:03:04:05:06"),
                TransportKind::Wireless,
            ),
        }))
    );
    assert_eq!(
        platform.calls,
        ["permissions", "permissions", "start-service"]
    );
}

#[test]
fn a_waiting_vehicle_keeps_usb_out_until_the_wait_ends() {
    let mut coordinator = Coordinator::new();
    let mut platform = FakePlatform::default();
    assert!(coordinator.start_wait(&vehicle(), &mut platform).is_ok());
    assert!(matches!(
        coordinator.accessory(usb(), &mut platform),
        Err(StartError::OperationActive)
    ));

    assert_eq!(coordinator.wait_ended(&mut platform), Ok(true));
    assert_eq!(coordinator.wait_ended(&mut platform), Ok(false));
    assert_eq!(coordinator.wait_connected(), Ok(None));
    assert!(coordinator.accessory(usb(), &mut platform).is_ok());
    assert_eq!(
        platform.calls,
        [
            "permissions",
            "start-service",
            "stop-service",
            "start-service"
        ]
    );
}

#[test]
fn stopping_a_wait_stops_the_service() {
    let mut coordinator = Coordinator::new();
    let mut platform = FakePlatform::default();
    assert!(coordinator.start_wait(&vehicle(), &mut platform).is_ok());

    assert_eq!(coordinator.stop(&mut platform), Ok(StopOutcome::WaitEnded));
    assert!(!coordinator.is_waiting());
    assert_eq!(
        platform.calls.last().map(String::as_str),
        Some("stop-service")
    );
}

#[test]
fn a_session_does_not_end_a_wait_or_become_one() {
    let mut coordinator = Coordinator::new();
    let mut platform = FakePlatform::default();
    let id = coordinator
        .accessory(usb(), &mut platform)
        .unwrap_or_else(|error| panic!("{error:?}"));

    assert!(matches!(
        coordinator.start_wait(&vehicle(), &mut platform),
        Err(WaitStartError::OperationActive)
    ));
    assert_eq!(coordinator.wait_ended(&mut platform), Ok(false));
    assert_eq!(coordinator.wait_connected(), Ok(None));
    assert_eq!(coordinator.consent(id), Ok(usb()));
}

#[test]
fn reconnect_identifiers_increase_and_stale_session_end_is_ignored() {
    let mut coordinator = Coordinator::new();
    let mut platform = FakePlatform::default();
    let first = coordinator
        .accessory(usb(), &mut platform)
        .unwrap_or_else(|error| panic!("{error:?}"));
    assert!(coordinator.consent(first).is_ok());
    assert!(
        coordinator
            .session_finished(first, &mut platform)
            .unwrap_or_else(|error| panic!("{error:?}"))
    );
    let second = coordinator
        .accessory(usb(), &mut platform)
        .unwrap_or_else(|error| panic!("{error:?}"));

    assert_ne!(first, second);
    assert!(
        !coordinator
            .session_finished(first, &mut platform)
            .unwrap_or_else(|error| panic!("{error:?}"))
    );
    assert!(coordinator.consent(second).is_ok());
}

#[test]
fn stopping_active_and_awaiting_sessions_cleans_up_at_the_right_time() {
    let mut coordinator = Coordinator::new();
    let mut platform = FakePlatform::default();
    let first = coordinator
        .accessory(usb(), &mut platform)
        .unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(
        coordinator.stop(&mut platform),
        Ok(StopOutcome::ConsentCancelled)
    );
    let second = coordinator
        .accessory(usb(), &mut platform)
        .unwrap_or_else(|error| panic!("{error:?}"));
    assert!(coordinator.consent(second).is_ok());
    assert_eq!(
        coordinator.stop(&mut platform),
        Ok(StopOutcome::SessionStopping(second))
    );
    assert_eq!(
        platform.calls.last().map(String::as_str),
        Some("shutdown:2")
    );
    assert!(
        coordinator
            .session_finished(second, &mut platform)
            .unwrap_or_else(|error| panic!("{error:?}"))
    );
    assert_eq!(
        platform.calls.last().map(String::as_str),
        Some("stop-service")
    );
    assert_ne!(first, second);
}

#[test]
fn consent_requires_an_awaiting_usb_operation() {
    let mut coordinator = Coordinator::new();
    assert_eq!(
        coordinator.consent(SessionId::new(1)),
        Err(ConsentError::NoActiveOperation)
    );
}

fn projecting_for_a_wait(coordinator: &mut Coordinator, platform: &mut FakePlatform) -> SessionId {
    assert!(coordinator.start_wait(&vehicle(), platform).is_ok());
    match coordinator.wait_connected() {
        Ok(Some(WirelessSession { id, .. })) => id,
        other => panic!("the wait did not become a session: {other:?}"),
    }
}

#[test]
fn a_projection_end_hands_the_running_service_back_to_the_wait_that_started_it() {
    let mut coordinator = Coordinator::new();
    let mut platform = FakePlatform::default();
    let id = projecting_for_a_wait(&mut coordinator, &mut platform);

    assert_eq!(coordinator.session_finished(id, &mut platform), Ok(true));

    assert!(coordinator.is_waiting());
    assert!(coordinator.start_wait(&vehicle(), &mut platform).is_ok());
    assert_eq!(platform.calls, ["permissions", "start-service"]);
    assert_eq!(coordinator.wait_ended(&mut platform), Ok(true));
    assert_eq!(
        platform.calls,
        ["permissions", "start-service", "stop-service"]
    );
}

#[test]
fn a_wait_that_ends_during_its_projection_stops_the_service_when_the_projection_ends() {
    let mut coordinator = Coordinator::new();
    let mut platform = FakePlatform::default();
    let id = projecting_for_a_wait(&mut coordinator, &mut platform);

    assert_eq!(coordinator.wait_ended(&mut platform), Ok(false));
    assert_eq!(platform.calls, ["permissions", "start-service"]);
    assert_eq!(coordinator.session_finished(id, &mut platform), Ok(true));

    assert!(!coordinator.is_waiting());
    assert_eq!(
        platform.calls,
        ["permissions", "start-service", "stop-service"]
    );
}

#[test]
fn a_stopped_projection_of_a_wait_stops_the_service_when_it_ends() {
    let mut coordinator = Coordinator::new();
    let mut platform = FakePlatform::default();
    let id = projecting_for_a_wait(&mut coordinator, &mut platform);

    assert_eq!(
        coordinator.stop(&mut platform),
        Ok(StopOutcome::SessionStopping(id))
    );
    assert_eq!(coordinator.session_finished(id, &mut platform), Ok(true));

    assert!(!coordinator.is_waiting());
    assert_eq!(
        platform.calls,
        [
            "permissions".to_owned(),
            "start-service".to_owned(),
            format!("shutdown:{}", id.as_u64()),
            "stop-service".to_owned(),
        ]
    );
}

#[test]
fn stopping_before_wait_end_shuts_down_session_and_keeps_service_until_finished() {
    let mut coordinator = Coordinator::new();
    let mut platform = FakePlatform::default();
    let id = projecting_for_a_wait(&mut coordinator, &mut platform);

    assert_eq!(
        coordinator.stop(&mut platform),
        Ok(StopOutcome::SessionStopping(id))
    );
    assert_eq!(coordinator.wait_ended(&mut platform), Ok(false));
    assert_eq!(
        platform.calls,
        [
            "permissions".to_owned(),
            "start-service".to_owned(),
            format!("shutdown:{}", id.as_u64()),
        ]
    );
    assert_eq!(coordinator.session_finished(id, &mut platform), Ok(true));
    assert!(!coordinator.is_waiting());
    assert_eq!(
        platform.calls,
        [
            "permissions".to_owned(),
            "start-service".to_owned(),
            format!("shutdown:{}", id.as_u64()),
            "stop-service".to_owned(),
        ]
    );
}
