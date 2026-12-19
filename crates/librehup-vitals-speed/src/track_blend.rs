// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use crate::time::Moment;
use crate::track::Track;
use crate::window::{Before, TimedWindow};

const TO_FILTER: f64 = 5.0;
const TO_PREDICTOR: f64 = 10.0;
const KEPT: Duration = Duration::from_secs(3);
const LEAD: Duration = Duration::from_millis(300);
const HELD_SHARE: f64 = 0.5;
const HELD_FADE: Duration = Duration::from_secs(3);

#[derive(Debug)]
pub(crate) struct TrackBlend {
    share: f64,
    shared_at: Option<Moment>,
    held: Option<Track>,
    shown: TimedWindow<Track>,
}

impl Default for TrackBlend {
    fn default() -> Self {
        Self {
            share: 0.0,
            shared_at: None,
            held: None,
            shown: TimedWindow::new(KEPT, Before::Dropped),
        }
    }
}

impl TrackBlend {
    pub(crate) fn publish(
        &mut self,
        now: Moment,
        filter: Option<Track>,
        predictor: Track,
        hold_for: Duration,
    ) -> Track {
        if filter.is_some() {
            self.held = None;
        }
        let held = (self.held)
            .filter(|held| now - held.at < hold_for.as_secs_f64())
            .map(|held| faded_from(held, now));
        let source = filter.or(held);
        let step = self.shared_at.map_or(0.0, |at| (now - at).max(0.0));
        self.shared_at = Some(now);
        self.share = if source.is_some() {
            (self.share + TO_FILTER * step).min(1.0)
        } else {
            (self.share - TO_PREDICTOR * step).max(0.0)
        };
        let share = self.share;
        let track = source.map_or(predictor, |source| Track {
            at: now,
            speed: source.speed * share + predictor.speed * (1.0 - share),
            acceleration: source.acceleration * share + predictor.acceleration * (1.0 - share),
        });
        let track = Track { at: now, ..track };
        self.shown.add(track, drop);
        track
    }

    pub(crate) fn hold(&mut self, start: Moment) {
        if self.share <= HELD_SHARE {
            return;
        }
        if let Some(shown) = (self.shown.iter())
            .rev()
            .find(|shown| shown.at <= start - LEAD)
        {
            self.held = Some(*shown);
        }
    }
}

fn faded_from(held: Track, now: Moment) -> Track {
    let fade_time = HELD_FADE.as_secs_f64();
    let fade = (-(now - held.at) / fade_time).exp();
    let speed = (held.speed + held.acceleration * fade_time * (1.0 - fade)).max(0.0);
    let acceleration = if speed > 0.0 {
        held.acceleration * fade
    } else {
        0.0
    };
    Track {
        at: now,
        speed,
        acceleration,
    }
}
