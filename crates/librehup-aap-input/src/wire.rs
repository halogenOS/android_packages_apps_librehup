// SPDX-License-Identifier: GPL-3.0-only
use prost::Message as _;

#[derive(prost::Message)]
pub(super) struct Channel {
    #[prost(message, optional, tag = "4")]
    pub(super) input: Option<InputSource>,
}

#[derive(prost::Message)]
pub(super) struct InputSource {
    #[prost(int32, repeated, packed = "true", tag = "1")]
    pub(super) keycodes: Vec<i32>,
    #[prost(message, repeated, tag = "2")]
    pub(super) touchscreens: Vec<Touchscreen>,
    #[prost(uint32, optional, tag = "5")]
    pub(super) display_id: Option<u32>,
}

#[derive(prost::Message)]
pub(super) struct Touchscreen {}

#[derive(prost::Message)]
struct KeyBindingRequest {
    #[prost(int32, repeated, packed = "true", tag = "1")]
    keys: Vec<i32>,
}

#[derive(prost::Message)]
pub(super) struct Status {
    #[prost(int32, optional, tag = "1")]
    pub(super) status: Option<i32>,
}

#[derive(prost::Message)]
pub(super) struct InputReport {
    #[prost(uint64, required, tag = "1")]
    pub(super) timestamp: u64,
    #[prost(message, optional, tag = "3")]
    pub(super) touch: Option<TouchEvent>,
    #[prost(message, optional, tag = "4")]
    pub(super) key: Option<KeyEvent>,
}

#[derive(prost::Message)]
pub(super) struct KeyEvent {
    #[prost(message, repeated, tag = "1")]
    pub(super) keys: Vec<Key>,
}

#[derive(prost::Message)]
pub(super) struct Key {
    #[prost(uint32, required, tag = "1")]
    pub(super) keycode: u32,
    #[prost(bool, required, tag = "2")]
    pub(super) down: bool,
    #[prost(bool, optional, tag = "4")]
    pub(super) longpress: Option<bool>,
}

#[derive(prost::Message)]
pub(super) struct TouchEvent {
    #[prost(message, repeated, tag = "1")]
    pub(super) pointers: Vec<Pointer>,
    #[prost(uint32, optional, tag = "2")]
    pub(super) index: Option<u32>,
    #[prost(int32, optional, tag = "3")]
    pub(super) action: Option<i32>,
}

#[derive(prost::Message)]
pub(super) struct Pointer {
    #[prost(uint32, required, tag = "1")]
    pub(super) x: u32,
    #[prost(uint32, required, tag = "2")]
    pub(super) y: u32,
    #[prost(uint32, required, tag = "3")]
    pub(super) id: u32,
}

pub(super) fn select_source(record: &[u8]) -> Option<InputSource> {
    Channel::decode(record).ok()?.input
}

pub(super) fn key_binding(keys: Vec<i32>) -> Vec<u8> {
    KeyBindingRequest { keys }.encode_to_vec()
}

pub(super) fn status(body: &[u8]) -> Result<Option<i32>, prost::DecodeError> {
    Status::decode(body).map(|status| status.status)
}

pub(super) fn report(body: &[u8]) -> Result<InputReport, prost::DecodeError> {
    InputReport::decode(body)
}
