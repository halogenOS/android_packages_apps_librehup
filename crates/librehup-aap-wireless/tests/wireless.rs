// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_protocol::{ChannelId, Message, Offer, Outbox, Service};
use librehup_aap_wireless::{
    AccessPoint, AccessPointType, BluetoothEvent, BluetoothService, Password, SecurityMode,
    WifiProjectionEvent, WifiProjectionService,
};

const NOW: Duration = Duration::ZERO;
const BLUETOOTH_A: &[u8] = b"\x32\x06\x0a\x04bt-a";
const BLUETOOTH_B: &[u8] = b"\x32\x06\x0a\x04bt-b";
const BLUETOOTH_WITHOUT_ADDRESS: &[u8] = b"\x32\x00";
const WIFI_A: &[u8] = b"\x72\x06\x0a\x04ap-a";
const WIFI_B: &[u8] = b"\x72\x06\x0a\x04ap-b";
const WIFI_WITHOUT_BSSID: &[u8] = b"\x72\x00";

fn channel_id(channel: u8) -> ChannelId {
    match ChannelId::advertised(u32::from(channel)) {
        Some(channel) => channel,
        None => panic!("test channel must be advertised"),
    }
}

fn offer(channel: u8, record: &[u8]) -> Offer {
    Offer {
        channel: channel_id(channel),
        record: record.to_vec(),
    }
}

fn select_wifi(
    channel: u8,
    record: &[u8],
    bluetooth_address: Option<&str>,
) -> WifiProjectionService {
    match WifiProjectionService::select(&[offer(channel, record)], bluetooth_address) {
        Some((selected, service)) => {
            assert_eq!(selected, channel_id(channel));
            service
        }
        None => panic!("Wi-Fi projection offer must be selected"),
    }
}

fn open_wifi(service: &mut WifiProjectionService, channel: u8) {
    let mut out = Outbox::new(channel_id(channel));
    assert_eq!(service.opened(NOW, &mut out), Ok(()));
    let (messages, events) = out.into_parts();
    assert_eq!(
        messages,
        [Message::new(channel, 0x8001, false, true, Vec::new())]
    );
    assert_eq!(events, []);
}

fn credentials_body() -> Vec<u8> {
    [
        &[0x0a, 0x06][..],
        b"secret",
        &[0x10, 77, 0x1a, 0x04][..],
        b"ssid",
        &[0x28, 9][..],
    ]
    .concat()
}

fn expected_access_point() -> AccessPoint {
    AccessPoint {
        ssid: Some("ssid".to_owned()),
        password: Some(Password::new("secret".to_owned())),
        bssid: Some("ap-a".to_owned()),
        security_mode: Some(SecurityMode::Unknown(77)),
        access_point_type: Some(AccessPointType::Unknown(9)),
        bluetooth_address: Some("bt-a".to_owned()),
    }
}

#[test]
fn selection_takes_the_first_bluetooth_and_wifi_descriptors() {
    let offers = [
        offer(1, &[0x1a, 0]),
        offer(2, BLUETOOTH_A),
        offer(3, BLUETOOTH_B),
        offer(4, WIFI_A),
        offer(5, WIFI_B),
    ];

    let Some((bluetooth_channel, bluetooth)) = BluetoothService::select(&offers) else {
        panic!("Bluetooth offer must be selected");
    };
    assert_eq!(bluetooth_channel, channel_id(2));
    assert_eq!(bluetooth.vehicle_address(), Some("bt-a"));

    let Some((wifi_channel, _wifi)) = WifiProjectionService::select(&offers, None) else {
        panic!("Wi-Fi projection offer must be selected");
    };
    assert_eq!(wifi_channel, channel_id(4));
}

#[test]
fn bluetooth_open_reports_the_address_and_later_messages_are_ignored() {
    let Some((_, mut service)) = BluetoothService::select(&[offer(2, BLUETOOTH_A)]) else {
        panic!("Bluetooth offer must be selected");
    };
    let mut out = Outbox::new(channel_id(2));
    assert_eq!(service.opened(NOW, &mut out), Ok(()));
    let (messages, events) = out.into_parts();
    assert_eq!(messages, []);
    assert_eq!(
        events,
        [BluetoothEvent::VehicleAddress(Some("bt-a".to_owned()))]
    );

    let mut out = Outbox::new(channel_id(2));
    let message = Message::new(2, 0x8002, false, true, vec![0xff, 0xff]);
    assert_eq!(service.receive(&message, NOW, &mut out), Ok(()));
    let (messages, events) = out.into_parts();
    assert_eq!(messages, []);
    assert_eq!(events, []);
}

#[test]
fn bluetooth_refusal_is_reported_without_a_message() {
    let Some((_, mut service)) = BluetoothService::select(&[offer(2, BLUETOOTH_A)]) else {
        panic!("Bluetooth offer must be selected");
    };
    let mut out = Outbox::new(channel_id(2));
    service.refused(&mut out);
    let (messages, events) = out.into_parts();
    assert_eq!(messages, []);
    assert_eq!(events, [BluetoothEvent::OpenRefused]);
}

#[test]
fn successful_wifi_open_sends_the_empty_credentials_request() {
    let mut service = select_wifi(4, WIFI_A, Some("bt-a"));
    open_wifi(&mut service, 4);
}

#[test]
fn credentials_become_one_access_point_with_explicit_unknown_values() {
    let offers = [offer(4, WIFI_A), offer(5, WIFI_B)];
    let Some((_, mut service)) = WifiProjectionService::select(&offers, Some("bt-a")) else {
        panic!("Wi-Fi projection offer must be selected");
    };
    open_wifi(&mut service, 4);

    let mut out = Outbox::new(channel_id(4));
    let credentials = Message::new(4, 0x8002, false, true, credentials_body());
    assert_eq!(service.receive(&credentials, NOW, &mut out), Ok(()));
    let (messages, events) = out.into_parts();
    assert_eq!(messages, []);
    assert_eq!(
        events,
        [WifiProjectionEvent::AccessPoint(expected_access_point())]
    );

    let mut out = Outbox::new(channel_id(4));
    assert_eq!(service.receive(&credentials, NOW, &mut out), Ok(()));
    let (messages, events) = out.into_parts();
    assert_eq!(messages, []);
    assert_eq!(events, []);
}

#[test]
fn absent_discovery_and_credential_values_stay_absent() {
    let Some((_, bluetooth)) = BluetoothService::select(&[offer(2, BLUETOOTH_WITHOUT_ADDRESS)])
    else {
        panic!("Bluetooth offer must be selected");
    };
    assert_eq!(bluetooth.vehicle_address(), None);

    let mut service = select_wifi(4, WIFI_WITHOUT_BSSID, bluetooth.vehicle_address());
    open_wifi(&mut service, 4);
    let mut out = Outbox::new(channel_id(4));
    let credentials = Message::new(4, 0x8002, false, true, Vec::new());
    assert_eq!(service.receive(&credentials, NOW, &mut out), Ok(()));
    let (messages, events) = out.into_parts();
    assert_eq!(messages, []);
    assert_eq!(
        events,
        [WifiProjectionEvent::AccessPoint(AccessPoint {
            ssid: None,
            password: None,
            bssid: None,
            security_mode: None,
            access_point_type: None,
            bluetooth_address: None,
        })]
    );
}

#[test]
fn refused_and_malformed_wifi_answers_only_disable_the_service() {
    let mut refused = select_wifi(4, WIFI_A, Some("bt-a"));
    let mut out = Outbox::new(channel_id(4));
    refused.refused(&mut out);
    let (messages, events) = out.into_parts();
    assert_eq!(messages, []);
    assert_eq!(events, [WifiProjectionEvent::OpenRefused]);

    let credentials = Message::new(4, 0x8002, false, true, credentials_body());
    let mut out = Outbox::new(channel_id(4));
    assert_eq!(refused.receive(&credentials, NOW, &mut out), Ok(()));
    let (messages, events) = out.into_parts();
    assert_eq!(messages, []);
    assert_eq!(events, []);

    let mut malformed = select_wifi(4, WIFI_A, Some("bt-a"));
    open_wifi(&mut malformed, 4);
    let mut out = Outbox::new(channel_id(4));
    let invalid = Message::new(4, 0x8002, false, true, vec![0x0a, 0x06, b'x']);
    assert_eq!(malformed.receive(&invalid, NOW, &mut out), Ok(()));
    let (messages, events) = out.into_parts();
    assert_eq!(messages, []);
    assert_eq!(events, [WifiProjectionEvent::MalformedCredentials]);

    let mut out = Outbox::new(channel_id(4));
    assert_eq!(malformed.receive(&credentials, NOW, &mut out), Ok(()));
    let (messages, events) = out.into_parts();
    assert_eq!(messages, []);
    assert_eq!(events, []);
}

#[test]
fn wifi_messages_outside_the_credentials_exchange_are_ignored() {
    let mut service = select_wifi(4, WIFI_A, Some("bt-a"));
    let credentials = Message::new(4, 0x8002, false, true, credentials_body());
    let mut out = Outbox::new(channel_id(4));
    assert_eq!(service.receive(&credentials, NOW, &mut out), Ok(()));
    let (messages, events) = out.into_parts();
    assert_eq!(messages, []);
    assert_eq!(events, []);

    open_wifi(&mut service, 4);
    let unrelated = Message::new(4, 0x8003, false, true, vec![0xff, 0xff]);
    let mut out = Outbox::new(channel_id(4));
    assert_eq!(service.receive(&unrelated, NOW, &mut out), Ok(()));
    let (messages, events) = out.into_parts();
    assert_eq!(messages, []);
    assert_eq!(events, []);
}

#[test]
fn password_text_is_absent_from_diagnostic_output() {
    let password = Password::new("secret".to_owned());
    let event = WifiProjectionEvent::AccessPoint(expected_access_point());
    for output in [
        format!("{password:?}"),
        format!("{password}"),
        format!("{event:?}"),
    ] {
        assert!(!output.contains("secret"));
    }
}
