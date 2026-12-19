// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_control::Command as ControlCommand;
use librehup_aap_media::VideoSink;
use librehup_aap_protocol::{ChannelId, Offer};
use librehup_aap_registry::{Command, Discovery};

use crate::state::{Running, Services};
use crate::{Error, VideoFailure};

pub(crate) fn discover<E>(
    running: &mut Running<E>,
    offers: &[Offer],
    now: Duration,
) -> Result<(), Error<E>>
where
    E: std::error::Error + 'static,
{
    let Running {
        router, services, ..
    } = running;
    let Services::Awaiting {
        encodable_video,
        registrations,
        routes,
    } = services
    else {
        return Ok(());
    };
    let (video_channel, video) = VideoSink::select(offers, encodable_video)
        .map_err(|error| Error::Video(VideoFailure::NoSink(error)))?;
    let codec = video.codec();
    router.command(
        ChannelId::CONTROL,
        Command::new(ControlCommand::ReleaseAudioFocus),
        now,
    )?;
    let mut discovery = Discovery::new(
        router,
        offers,
        video.display_id(),
        routes.clone(),
        (video_channel, video),
    );
    registrations.open(&mut discovery)?;
    let open = discovery.into_services();
    router.command(
        ChannelId::CONTROL,
        Command::new(ControlCommand::RequestNavigationFocus),
        now,
    )?;
    *services = Services::Open {
        services: open,
        codec,
    };
    Ok(())
}
