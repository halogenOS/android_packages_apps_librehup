// SPDX-License-Identifier: GPL-3.0-only
use std::convert::Infallible;
use std::error::Error as StdError;
use std::fmt::{Display as FmtDisplay, Formatter};

use librehup_aap_media::{Display, VideoEvent, Writability};
use librehup_aap_protocol::ChannelId;
use librehup_aap_registry::{
    Command as SessionCommand, CommandKind, Discovery, Error, Event as SessionEvent, FollowContext,
    Follower, Registration,
};

use crate::{Command, Event, GeometryError, Input, Rectangle, Size, VideoGeometry, VideoState};

pub struct TouchRegistration;

impl<E> Registration<E> for TouchRegistration
where
    E: From<Infallible> + From<TouchError> + StdError + 'static,
{
    fn commands(&self) -> Vec<CommandKind> {
        vec![CommandKind::of::<Command>()]
    }

    fn open(&mut self, discovery: &mut Discovery<'_, E>) -> Result<(), Error<E>> {
        let Some((channel, input)) =
            Input::select(&discovery.offers(), discovery.projected_display())
        else {
            return Ok(());
        };
        discovery.open(channel, input)?;
        discovery.follow(VideoRelay {
            channel,
            display: None,
            writability: Writability::Stopped,
        });
        Ok(())
    }
}

struct VideoRelay {
    channel: ChannelId,
    display: Option<Display>,
    writability: Writability,
}

impl VideoRelay {
    fn active(&self) -> bool {
        self.writability != Writability::Stopped
    }

    fn state(&self) -> Result<VideoState, TouchError> {
        if !self.active() {
            return Ok(VideoState::Stopped);
        }
        let display = self
            .display
            .as_ref()
            .ok_or(TouchError::VideoGeometryMissing)?;
        Ok(VideoState::Started(geometry(display)?))
    }
}

impl<E: From<TouchError> + StdError + 'static> Follower<E> for VideoRelay {
    fn follow(
        &mut self,
        event: &SessionEvent,
        context: &mut FollowContext<'_, E>,
    ) -> Result<(), Error<E>> {
        let relay = match event.get::<VideoEvent>() {
            Some(VideoEvent::DisplayChanged(display)) => {
                self.display = Some(display.clone());
                self.active()
            }
            Some(&VideoEvent::WritabilityChanged(writability)) => {
                self.writability = writability;
                writability != Writability::CreditExhausted
            }
            _ => matches!(event.get::<Event>(), Some(Event::Ready)),
        };
        if !relay {
            return Ok(());
        }
        let state = self
            .state()
            .map_err(|error| Error::Service(E::from(error)))?;
        context.send(self.channel, SessionCommand::new(Command::Video(state)))
    }
}

fn geometry(display: &Display) -> Result<VideoGeometry, TouchError> {
    let shown = display.shown;
    let size = shown.size().ok_or(TouchError::InvalidDisplayBounds)?;
    VideoGeometry::new(
        Size {
            width: display.frame.width,
            height: display.frame.height,
        },
        Rectangle {
            left: shown.left,
            top: shown.top,
            width: size.width,
            height: size.height,
        },
    )
    .map_err(TouchError::Geometry)
}

#[derive(Debug)]
pub enum TouchError {
    Geometry(GeometryError),
    VideoGeometryMissing,
    InvalidDisplayBounds,
}

impl FmtDisplay for TouchError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Geometry(_) => "cannot compute the video geometry of the selected display",
            Self::VideoGeometryMissing => "video started without display geometry",
            Self::InvalidDisplayBounds => "the selected display has inverted bounds",
        })
    }
}

impl StdError for TouchError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Geometry(error) => Some(error),
            Self::VideoGeometryMissing | Self::InvalidDisplayBounds => None,
        }
    }
}
