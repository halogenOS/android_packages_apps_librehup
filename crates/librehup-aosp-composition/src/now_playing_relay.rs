// SPDX-License-Identifier: GPL-3.0-only
use std::num::NonZeroU32;

use librehup_aosp_host::clock::boot_time_now;
use librehup_media_core::NowPlaying;
use librehup_screens_taskbar::ShownTrack;
use librehup_vehicle_video::VehicleDisplay;

use crate::NowPlayingFailure;
use crate::cover_thread::CoverThread;
use crate::now_playing::{Covers, MadeCover, ShownMedia};
use crate::platform_covers::CoverError;
use crate::session::ActiveSession;

pub(crate) struct NowPlayingRelay {
    covers: Covers,
    thread: CoverThread,
    taskbar: Option<ShownTrack>,
}

impl NowPlayingRelay {
    pub(crate) fn new(thread: CoverThread) -> Self {
        Self {
            covers: Covers::default(),
            thread,
            taskbar: None,
        }
    }

    pub(crate) const fn taskbar(&self) -> Option<&ShownTrack> {
        self.taskbar.as_ref()
    }

    pub(crate) fn relay(
        &mut self,
        media: Option<ShownMedia<'_>>,
        active: &ActiveSession,
    ) -> Vec<NowPlayingFailure> {
        let mut failures = Vec::new();
        let shown = self.covers.show(
            media,
            active.vehicle.display().as_ref().and_then(album_art_side),
        );
        match shown.request {
            Some(Ok(request)) => self.thread.request(request),
            Some(Err(error)) => failures.push(NowPlayingFailure::CoverDescriptor(error)),
            None => {}
        }
        self.taskbar = shown.taskbar;
        active.vehicle.show(self.taskbar.as_ref());
        let playing = media.map_or(NowPlaying::NoMedia, |media| media.playing);
        match boot_time_now() {
            Ok(device) => {
                if let Err(failure) = active.playback.send(playing, shown.album_art, device) {
                    failures.push(NowPlayingFailure::Command(failure));
                }
            }
            Err(error) => failures.push(NowPlayingFailure::Clock(error)),
        }
        failures
    }

    pub(crate) fn made(&mut self, made: MadeCover<CoverError>) -> Vec<NowPlayingFailure> {
        let failures = self.covers.made(made);
        failures.into_iter().map(NowPlayingFailure::Cover).collect()
    }
}

fn album_art_side(display: &VehicleDisplay) -> Option<NonZeroU32> {
    let content = display.video.content();
    NonZeroU32::new(content.width.min(content.height))
}
