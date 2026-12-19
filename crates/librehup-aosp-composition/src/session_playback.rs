// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_driver::{Clock, CommandReply, DriverEvent, MonotonicClock};
use librehup_aap_media::VideoEvent;
use librehup_aap_playback::{AlbumArt, ClockReading, Playback, PlaybackEvent};
use librehup_aap_session::Command;
#[cfg(target_os = "android")]
use librehup_aosp_host::{LOG_TAG, Priority, log_warning, write_log};
use librehup_media_core::NowPlaying;
#[cfg(target_os = "android")]
use librehup_projection_api::SessionId;

use crate::vehicle_services::{CommandError, CommandFailure, Commander};

pub(crate) struct SessionPlayback {
    commands: Commander,
    clock: MonotonicClock,
}

impl SessionPlayback {
    pub(crate) const fn new(commands: Commander, clock: MonotonicClock) -> Self {
        Self { commands, clock }
    }

    pub(crate) fn send(
        &self,
        playing: NowPlaying<'_>,
        album_art: Option<AlbumArt>,
        device: Duration,
    ) -> Result<(), CommandFailure> {
        let mut session = self.clock;
        let read_at = ClockReading {
            device,
            session: session.now(),
        };
        let playback = Playback::of(playing, album_art, read_at);
        sent(self.commands.command(Command::new(playback)))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PlaybackUpdate {
    ServiceOpened,
    ServiceOpenRefused,
    DisplayChanged,
}

impl PlaybackUpdate {
    const fn needs_track(self) -> bool {
        matches!(self, Self::ServiceOpened | Self::DisplayChanged)
    }
}

fn classify_playback_event(event: &DriverEvent) -> Option<PlaybackUpdate> {
    let DriverEvent::Session(event) = event else {
        return None;
    };
    if let Some(playback) = event.get::<PlaybackEvent>() {
        return Some(match playback {
            PlaybackEvent::Opened => PlaybackUpdate::ServiceOpened,
            PlaybackEvent::OpenRefused => PlaybackUpdate::ServiceOpenRefused,
        });
    }
    matches!(
        event.get::<VideoEvent>(),
        Some(VideoEvent::DisplayChanged(_))
    )
    .then_some(PlaybackUpdate::DisplayChanged)
}

pub(crate) fn needs_track(event: &DriverEvent) -> bool {
    classify_playback_event(event).is_some_and(PlaybackUpdate::needs_track)
}

#[cfg(target_os = "android")]
pub(crate) fn log_playback_event(id: SessionId, event: &DriverEvent) {
    match classify_playback_event(event) {
        Some(PlaybackUpdate::ServiceOpened) => log_playback_info(&format!(
            "session {} media playback service opened",
            id.as_u64()
        )),
        Some(PlaybackUpdate::ServiceOpenRefused) => log_playback_info(&format!(
            "session {} media playback service open refused by vehicle",
            id.as_u64()
        )),
        Some(PlaybackUpdate::DisplayChanged) | None => {}
    }
}

#[cfg(target_os = "android")]
fn log_playback_info(message: &str) {
    if let Err(error) = write_log(Priority::Info, LOG_TAG, message) {
        log_warning("cannot write playback lifecycle log", &error);
    }
}

fn sent(result: Result<CommandReply, CommandFailure>) -> Result<(), CommandFailure> {
    match result {
        Ok(_playback_has_no_video_to_report) => Ok(()),
        Err(failure) if failure.is_session_gone() => Ok(()),
        Err(CommandFailure::Session(
            CommandError::ServiceUnavailable(_) | CommandError::ServiceNotReady(_),
        )) => Ok(()),
        Err(failure) => Err(failure),
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;
    use std::time::Duration;

    use librehup_aap_driver::{DriverEvent, MonotonicClock, SessionEvent, command_channel};
    use librehup_aap_media::{Display, Insets, PixelAspectRatio, Rect, Size, VideoEvent};
    use librehup_aap_playback::{Playback, PlaybackEvent};
    use librehup_aap_session::CommandKind;
    use librehup_media_core::NowPlaying;

    use super::{PlaybackUpdate, SessionPlayback, classify_playback_event, needs_track, sent};
    use crate::vehicle_services::{CommandError, CommandFailure};

    #[test]
    fn a_track_sent_after_the_driver_stopped_is_not_a_failure() {
        let (commands, driver) = command_channel();
        drop(driver);
        let playback = SessionPlayback::new(commands, MonotonicClock::new());

        let sent = playback.send(NowPlaying::NoMedia, None, Duration::from_secs(1));

        assert!(sent.is_ok(), "{sent:?}");
    }

    #[test]
    fn the_track_is_sent_again_once_the_service_opened() {
        let event = |event: PlaybackEvent| DriverEvent::Session(SessionEvent::new(event));
        let display = Display {
            display_id: 0,
            frame: Size {
                width: 800,
                height: 480,
            },
            frames_per_second: NonZeroU32::MIN.saturating_add(29),
            density: 160,
            margins: Insets::default(),
            content_insets: Insets::default(),
            stable_insets: None,
            shown: Rect {
                left: 0,
                top: 0,
                right: 800,
                bottom: 480,
            },
            content: Rect {
                left: 0,
                top: 0,
                right: 800,
                bottom: 480,
            },
            pixel_aspect_ratio: PixelAspectRatio::SQUARE,
            theme: None,
            cutout: None,
            corner_radii: None,
            receiver_elements: Vec::new(),
        };

        let opened = event(PlaybackEvent::Opened);
        let refused = event(PlaybackEvent::OpenRefused);
        let display_changed =
            DriverEvent::Session(SessionEvent::new(VideoEvent::DisplayChanged(display)));
        let video_refused = DriverEvent::Session(SessionEvent::new(VideoEvent::OpenRefused));

        assert_eq!(
            classify_playback_event(&opened),
            Some(PlaybackUpdate::ServiceOpened)
        );
        assert!(needs_track(&opened));
        assert_eq!(
            classify_playback_event(&refused),
            Some(PlaybackUpdate::ServiceOpenRefused)
        );
        assert!(!needs_track(&refused));
        assert_eq!(
            classify_playback_event(&display_changed),
            Some(PlaybackUpdate::DisplayChanged)
        );
        assert!(needs_track(&display_changed));
        assert_eq!(classify_playback_event(&video_refused), None);
        assert!(!needs_track(&video_refused));
    }

    #[test]
    fn a_session_that_ended_or_a_service_that_is_not_open_is_not_a_failure() {
        let playback = CommandKind::of::<Playback>();
        for failure in [
            CommandFailure::DriverStopped,
            CommandFailure::Session(CommandError::SessionEnded),
            CommandFailure::Session(CommandError::ServiceUnavailable(playback)),
            CommandFailure::Session(CommandError::ServiceNotReady(playback)),
        ] {
            assert!(sent(Err(failure)).is_ok());
        }
    }

    #[test]
    fn any_other_command_failure_is_returned() {
        let unaccepted =
            CommandFailure::Session(CommandError::NotAccepted(CommandKind::of::<Playback>()));

        assert!(matches!(
            sent(Err(unaccepted)),
            Err(CommandFailure::Session(CommandError::NotAccepted(_)))
        ));
    }
}
