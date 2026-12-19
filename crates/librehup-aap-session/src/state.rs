// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_media::{VideoCodec, VideoOffer, Writability};
use librehup_aap_protocol::{ChannelId, Setup};
use librehup_aap_registry::{CommandKind, OpenServices, Registrations, Route, Routes};

use crate::CommandError;
use crate::service::SessionRouter;

pub(crate) struct SetupPhase<E> {
    pub(crate) setup: Setup,
    pub(crate) device_name: String,
    pub(crate) installation_id: String,
    pub(crate) encodable_video: Vec<VideoOffer>,
    pub(crate) registrations: Registrations<E>,
    pub(crate) routes: Routes,
    pub(crate) random: Box<dyn FnMut() -> u64 + Send>,
}

pub(crate) struct Running<E> {
    pub(crate) router: SessionRouter<E>,
    pub(crate) writability: Writability,
    pub(crate) services: Services<E>,
}

pub(crate) enum Services<E> {
    Awaiting {
        encodable_video: Vec<VideoOffer>,
        registrations: Registrations<E>,
        routes: Routes,
    },
    Open {
        services: OpenServices<E>,
        codec: VideoCodec,
    },
}

impl<E: std::error::Error + 'static> Services<E> {
    pub(crate) fn channel(&self, kind: CommandKind) -> Result<ChannelId, CommandError<E>> {
        match self {
            Self::Awaiting { routes, .. } => Err(not_ready(routes, kind)),
            Self::Open { services, .. } => match services.route(kind) {
                Route::Unaccepted => Err(CommandError::NotAccepted(kind)),
                Route::Unoffered => Err(CommandError::ServiceUnavailable(kind)),
                Route::Channel(channel) => Ok(channel),
            },
        }
    }
}

pub(crate) fn not_ready<E>(routes: &Routes, kind: CommandKind) -> CommandError<E> {
    match routes.route(kind) {
        Route::Unaccepted => CommandError::NotAccepted(kind),
        Route::Unoffered | Route::Channel(_) => CommandError::ServiceNotReady(kind),
    }
}

pub(crate) enum Phase<E> {
    Setup(Box<SetupPhase<E>>),
    Running(Box<Running<E>>),
    Ended,
}
