// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_control::Command as ControlCommand;
use librehup_aap_media::{VideoCommand, VideoOffer, Writability};
use librehup_aap_protocol::ChannelId;
use librehup_aap_registry::{CommandKind, Registrations, Route, Routes, ServiceEvent};

use crate::ConfigError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Authenticated;

impl ServiceEvent for Authenticated {}

pub struct Config<E> {
    pub(crate) device_name: String,
    pub(crate) installation_id: String,
    pub(crate) encodable_video: Vec<VideoOffer>,
    pub(crate) registrations: Registrations<E>,
    pub(crate) routes: Routes,
}

impl<E: 'static> Config<E> {
    /// # Errors
    /// Rejects a configuration without an encodable video offer or a registration for the
    /// mandatory video sink,
    /// and one with two registrations that accept the same type of command.
    pub fn new(
        device_name: impl Into<String>,
        installation_id: impl Into<String>,
        encodable_video: Vec<VideoOffer>,
        registrations: Registrations<E>,
    ) -> Result<Self, ConfigError> {
        if encodable_video.is_empty() {
            return Err(ConfigError::NoEncodableVideo);
        }
        let routes = registrations
            .routes([(CommandKind::of::<ControlCommand>(), ChannelId::CONTROL)])
            .map_err(ConfigError::CommandKindTaken)?;
        if routes.route(CommandKind::of::<VideoCommand>()) == Route::Unaccepted {
            return Err(ConfigError::NoVideoService);
        }
        Ok(Self {
            device_name: device_name.into(),
            installation_id: installation_id.into(),
            encodable_video,
            registrations,
            routes,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CommandReply {
    pub video: Writability,
}
