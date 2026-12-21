// SPDX-License-Identifier: GPL-3.0-only
use prost::Message as _;

#[derive(prost::Message)]
struct DiscoveryRequest {
    #[prost(string, required, tag = "4")]
    device_name: String,
    #[prost(string, required, tag = "5")]
    device_brand: String,
    #[prost(message, optional, tag = "6")]
    phone_info: Option<PhoneInfo>,
}

#[derive(prost::Message)]
struct PhoneInfo {
    #[prost(string, required, tag = "1")]
    instance_id: String,
}

#[derive(prost::Message)]
struct DiscoveryResponse {
    #[prost(bytes = "vec", repeated, tag = "1")]
    channels: Vec<Vec<u8>>,
    #[prost(int32, optional, tag = "6")]
    driver_position: Option<i32>,
    #[prost(bool, optional, tag = "12")]
    hide_clock: Option<bool>,
    #[prost(int32, optional, tag = "13")]
    session_configuration: Option<i32>,
}

#[derive(prost::Message)]
struct Channel {
    #[prost(uint32, required, tag = "1")]
    id: u32,
}

#[derive(prost::Message)]
struct PingRequest {
    #[prost(int64, optional, tag = "1")]
    timestamp: Option<i64>,
    #[prost(int32, optional, tag = "2")]
    ping_flags: Option<i32>,
}

#[derive(prost::Message)]
struct PingTimestamp {
    #[prost(int64, optional, tag = "1")]
    timestamp: Option<i64>,
}

#[derive(prost::Message)]
struct Focus {
    #[prost(int32, required, tag = "1")]
    mode: i32,
}

#[derive(prost::Message)]
struct ShutdownRequest {
    #[prost(int32, optional, tag = "1")]
    reason: Option<i32>,
}

#[derive(prost::Message)]
struct Status {
    #[prost(int32, optional, tag = "1")]
    status: Option<i32>,
}

pub(crate) struct Discovery {
    pub(crate) channels: Vec<Vec<u8>>,
    pub(crate) driver_position: Option<i32>,
    pub(crate) hide_clock: Option<bool>,
    pub(crate) session_configuration: Option<i32>,
}

pub(crate) fn discovery_request(device_name: String, installation_id: String) -> Vec<u8> {
    DiscoveryRequest {
        device_brand: device_name.clone(),
        device_name,
        phone_info: Some(PhoneInfo {
            instance_id: installation_id,
        }),
    }
    .encode_to_vec()
}

pub(crate) fn decode_discovery(body: &[u8]) -> Result<Discovery, prost::DecodeError> {
    let response = DiscoveryResponse::decode(body)?;
    Ok(Discovery {
        channels: response.channels,
        driver_position: response.driver_position,
        hide_clock: response.hide_clock,
        session_configuration: response.session_configuration,
    })
}

pub(crate) fn channel_id(record: &[u8]) -> Option<u32> {
    Channel::decode(record).ok().map(|channel| channel.id)
}

pub(crate) fn ping_request(timestamp: i64) -> Vec<u8> {
    PingRequest {
        timestamp: Some(timestamp),
        ping_flags: Some(0),
    }
    .encode_to_vec()
}

pub(crate) fn ping_timestamp(body: &[u8]) -> Option<i64> {
    PingTimestamp::decode(body)
        .ok()
        .and_then(|ping| ping.timestamp)
}

pub(crate) fn focus(mode: i32) -> Vec<u8> {
    Focus { mode }.encode_to_vec()
}

pub(crate) fn focus_mode(body: &[u8]) -> Option<i32> {
    Focus::decode(body).ok().map(|focus| focus.mode)
}

pub(crate) fn shutdown_request(reason: i32) -> Vec<u8> {
    ShutdownRequest {
        reason: Some(reason),
    }
    .encode_to_vec()
}

pub(crate) fn shutdown_reason(body: &[u8]) -> Option<i32> {
    ShutdownRequest::decode(body)
        .ok()
        .and_then(|shutdown| shutdown.reason)
}

pub(crate) fn success_status() -> Vec<u8> {
    Status { status: Some(0) }.encode_to_vec()
}
