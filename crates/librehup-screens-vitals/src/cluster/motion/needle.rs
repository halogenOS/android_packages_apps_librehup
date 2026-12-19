// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use lavashell_core::prelude::{Animation, AnimationError, Easing, Finite, Tween, Ui, Vector};
use librehup_vitals_app::{ShownSpeed, ShownSpeedTrack};

use super::{NEEDLE_SPRING, rate};

const HORIZON: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq)]
enum NeedleCourse {
    Track(ShownSpeedTrack),
    Steady(f64),
}

impl NeedleCourse {
    fn of(speed: Option<ShownSpeed>) -> Self {
        match speed {
            Some(ShownSpeed {
                track: Some(track), ..
            }) => Self::Track(track),
            Some(speed) => Self::Steady(speed.figure.value.get()),
            None => Self::Steady(0.0),
        }
    }

    fn start(self) -> (f64, f64) {
        match self {
            Self::Track(track) => (track.speed.max(0.0), track.rate),
            Self::Steady(speed) => (speed, 0.0),
        }
    }

    fn end(self) -> (Duration, f64) {
        let (speed, rate) = self.start();
        let horizon = HORIZON.as_secs_f64();
        let stopping = speed + rate * horizon < 0.0;
        match self {
            Self::Track(_) if stopping => (Duration::from_secs_f64(-speed / rate), 0.0),
            Self::Track(_) => (HORIZON, speed + rate * horizon),
            Self::Steady(_) => (Duration::ZERO, speed),
        }
    }

    fn play_on(self, animation: &Animation<f64>) -> Result<(), AnimationError> {
        let (start, _) = self.start();
        animation.snap(start)?;
        let (time, end) = self.end();
        if time.is_zero() {
            return Ok(());
        }
        let line = Tween::new(time)
            .easing(Easing::Linear)
            .preserve_velocity(false);
        animation.animate_to(end, line)
    }
}

pub(super) struct Needle {
    course: Animation<f64>,
    lag: Animation<f64>,
}

impl Needle {
    pub(super) fn compose(ui: &mut Ui, speed: Option<ShownSpeed>) -> Result<Self, AnimationError> {
        let course = NeedleCourse::of(speed);
        let followed = ui.state("needle-course", || None::<NeedleCourse>);
        let remembered = ui.state("needle-course-motion", || None::<Animation<f64>>);
        let lag = ui.animate("needle-lag", 0.0, NEEDLE_SPRING)?;
        let motion = if let Some(motion) = remembered.peek() {
            motion
        } else {
            let motion = ui.motion().animation(course.start().0)?;
            remembered.set(Some(motion.clone()));
            motion
        };
        let needle = Self {
            course: motion,
            lag,
        };
        if followed.peek() != Some(course) {
            let (speed, rate) = course.start();
            if followed.peek().is_some() {
                needle.lag.snap(needle.position() - speed)?;
                let velocity =
                    Finite::try_new(needle.rate() - rate).map_err(AnimationError::Motion)?;
                needle
                    .lag
                    .animate_to_with_velocity(0.0, Vector([velocity]), NEEDLE_SPRING)?;
            }
            course.play_on(&needle.course)?;
            followed.set(Some(course));
        }
        Ok(needle)
    }

    pub(super) fn position(&self) -> f64 {
        self.course.get() + self.lag.get()
    }

    pub(super) fn rate(&self) -> f64 {
        rate(&self.course) + rate(&self.lag)
    }
}
