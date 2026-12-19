// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::f64::consts::FRAC_PI_2;
use std::mem;
use std::time::Duration;

use librehup_audio_convert::{Quantize, decode_scaled};
use librehup_audio_format::{Gain, VehicleFormat, frames_in};

use crate::mixer::VehicleSamples;

#[cfg(test)]
mod tests;

const CROSSFADE: Duration = Duration::from_millis(250);
const HOLD_RAMP: Duration = Duration::from_millis(5);

#[derive(Clone, Copy, Debug)]
pub struct Fade {
    crossfade: Ramp,
    hold: Ramp,
}

impl Fade {
    #[must_use]
    pub const fn full() -> Self {
        Self {
            crossfade: Ramp::resting_at(Level::Full, CROSSFADE),
            hold: Ramp::resting_at(Level::Full, HOLD_RAMP),
        }
    }

    #[must_use]
    pub const fn silent() -> Self {
        Self {
            crossfade: Ramp::resting_at(Level::Silence, CROSSFADE),
            hold: Ramp::resting_at(Level::Full, HOLD_RAMP),
        }
    }

    pub fn cross_in(&mut self) {
        self.crossfade.head_to(Level::Full);
    }

    pub fn cross_out(&mut self) {
        self.crossfade.head_to(Level::Silence);
    }

    pub fn hold(&mut self) {
        self.hold.head_to(Level::Silence);
    }

    pub fn release(&mut self) {
        self.hold.head_to(Level::Full);
    }

    pub fn finish_fading_out(&mut self) {
        self.crossfade.finish_toward(Level::Silence);
        self.hold.finish_toward(Level::Silence);
    }

    #[must_use]
    pub fn is_silent(&self) -> bool {
        self.crossfade.rests_at(Level::Silence) || self.hold.rests_at(Level::Silence)
    }

    #[must_use]
    pub fn fades_out(&self) -> bool {
        !self.is_silent()
            && (self.crossfade.heads_to(Level::Silence) || self.hold.heads_to(Level::Silence))
    }

    #[must_use]
    pub fn is_full(&self) -> bool {
        self.crossfade.rests_at(Level::Full) && self.hold.rests_at(Level::Full)
    }

    pub fn apply(
        &mut self,
        format: VehicleFormat,
        faded_before: usize,
        samples: &mut VehicleSamples,
    ) {
        if self.is_full() || faded_before >= samples.frames(format) {
            return;
        }
        let mut scaled = match mem::replace(samples, VehicleSamples::Untouched(Vec::new())) {
            VehicleSamples::Untouched(bytes) => {
                let mut decoded =
                    Vec::with_capacity(bytes.len() / usize::from(format.encoding().bytes()));
                decode_scaled(format.pcm(), &bytes, Gain::UNITY, &mut decoded);
                decoded
            }
            VehicleSamples::Float { samples, .. } => samples,
        };
        let rate = format.sample_rate();
        let frame_samples = format.channels().samples_per_frame();
        for frame in scaled.chunks_exact_mut(frame_samples).skip(faded_before) {
            let gain = self.crossfade.advance(rate) * self.hold.advance(rate);
            for sample in frame {
                *sample *= gain;
            }
        }
        *samples = VehicleSamples::Float {
            samples: scaled,
            quantize: Quantize::Dither,
        };
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Level {
    Silence,
    Full,
}

impl Level {
    const fn gain(self) -> f64 {
        match self {
            Self::Silence => 0.0,
            Self::Full => 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Ramp {
    state: RampState,
    length: Duration,
}

#[derive(Clone, Copy, Debug)]
enum RampState {
    Resting(Level),
    Moving { target: Level, progress: Progress },
}

#[derive(Clone, Copy, Debug)]
struct Progress {
    done: u64,
    of: u64,
}

impl Ramp {
    const fn resting_at(level: Level, length: Duration) -> Self {
        Self {
            state: RampState::Resting(level),
            length,
        }
    }

    fn head_to(&mut self, target: Level) {
        self.state = match self.state {
            RampState::Resting(level) if level == target => RampState::Resting(level),
            RampState::Resting(_) => RampState::Moving {
                target,
                progress: Progress { done: 0, of: 1 },
            },
            RampState::Moving {
                target: heading,
                progress,
            } if heading == target => RampState::Moving { target, progress },
            RampState::Moving { progress, .. } => RampState::Moving {
                target,
                progress: Progress {
                    done: progress.of - progress.done,
                    of: progress.of,
                },
            },
        };
    }

    fn finish_toward(&mut self, level: Level) {
        if self.heads_to(level) {
            self.state = RampState::Resting(level);
        }
    }

    fn heads_to(&self, level: Level) -> bool {
        matches!(self.state, RampState::Moving { target, .. } if target == level)
    }

    fn rests_at(&self, level: Level) -> bool {
        matches!(self.state, RampState::Resting(resting) if resting == level)
    }

    fn advance(&mut self, sample_rate: u32) -> f64 {
        let RampState::Moving { target, progress } = self.state else {
            return self.gain();
        };
        let of = frames_in(self.length, sample_rate).max(1);
        let done = progress.done * of / progress.of + 1;
        self.state = if done >= of {
            RampState::Resting(target)
        } else {
            RampState::Moving {
                target,
                progress: Progress { done, of },
            }
        };
        self.gain()
    }

    fn gain(&self) -> f64 {
        match self.state {
            RampState::Resting(level) => level.gain(),
            RampState::Moving { target, progress } => {
                let share = ratio(progress.done, progress.of);
                let position = match target {
                    Level::Full => share,
                    Level::Silence => 1.0 - share,
                };
                (position * FRAC_PI_2).sin()
            }
        }
    }
}

fn ratio(part: u64, whole: u64) -> f64 {
    let exact = |frames: u64| f64::from(u32::try_from(frames).unwrap_or(u32::MAX));
    exact(part) / exact(whole)
}
