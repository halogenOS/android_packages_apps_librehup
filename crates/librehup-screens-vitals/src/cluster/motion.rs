// SPDX-License-Identifier: GPL-3.0-only
use std::f64::consts::TAU;
use std::hash::Hash;
use std::time::Duration;

use lavashell_core::animation::{KeyframesError, PlaybackRateError};
use lavashell_core::prelude::{
    Animation, AnimationError, Direction, Easing, Keyframe, Keyframes, MOTION, MotionPreference,
    NumberError, Playback, Repeat, Spring, Tween, Ui, Vector, spring,
};
use lavashell_core::view::CompositionError;
use librehup_vitals_app::{CourseFix, CruiseMode, Indicator, ShownHeading, ShownVitals};

use self::needle::Needle;

pub(super) const NEEDLE_SPRING: Spring = spring!(Duration::from_millis(524), 0.9);
const TRAIL: Spring = spring!(Duration::from_millis(2094), 1.0);
const GPS_MARK: Spring = spring!(Duration::from_millis(628), 0.55);
const BUG: Spring = spring!(Duration::from_millis(449), 0.7);
const BUG_SCALE: Spring = spring!(Duration::from_millis(483), 0.7);
const BUG_LIT: Spring = spring!(Duration::from_millis(698), 1.0);
const HEADING: Spring = spring!(Duration::from_millis(2094), 1.0);
const ROAD_LIGHTS_UP: Duration = Duration::from_millis(600);
const ROAD_DIMS: Duration = Duration::from_millis(400);
const GEAR_FLASH: Duration = Duration::from_millis(700);
const ROAD_REPEAT: u32 = 120;
const BREATH: Duration = Duration::from_millis(2600);
const FOREVER: Playback = Playback {
    repeat: Repeat::Forever,
    direction: Direction::Forward,
};
const BRAKING: (f64, f64) = (0.6, 1.7);
const SHARPEST_BEND: f64 = 1.0 / 120.0;
const BEND_GAIN: f64 = 1.5;
const LARGEST_BUG: f64 = 1.2;

pub(crate) struct Loops {
    flow: Keyframes<f64>,
    breath: Keyframes<f64>,
}

impl Loops {
    pub(crate) fn new() -> Result<Self, KeyframesError> {
        let once = |time: Duration, end: f64| {
            Keyframes::new([
                Keyframe::new(Duration::ZERO, 0.0).easing(Easing::Linear),
                Keyframe::new(time, end),
            ])
        };
        Ok(Self {
            flow: once(Duration::from_secs(ROAD_REPEAT.into()), ROAD_REPEAT.into())?,
            breath: once(BREATH, 1.0)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SceneAnimated {
    pub road_light: f64,
    pub brake: f64,
    pub heading: f64,
    pub bend: f64,
    pub flow: f64,
    pub breath: f64,
    pub meters_per_second: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SpeedAnimated {
    pub needle: f64,
    pub needle_rate: f64,
    pub trail: f64,
    pub gps_mark: f64,
    pub bug: f64,
    pub bug_scale: f64,
    pub bug_lit: f64,
}

pub(super) struct SceneMotion {
    road_light: Animation<f64>,
    heading: Animation<f64>,
    bend: Animation<f64>,
    meters_per_second: Animation<f64>,
    acceleration: Option<f64>,
    flow: Animation<f64>,
    breath: Animation<f64>,
}

impl SceneMotion {
    pub(super) fn sample(&self) -> SceneAnimated {
        let (lighting, lit) = BRAKING;
        let deceleration = -self
            .acceleration
            .unwrap_or_else(|| rate(&self.meters_per_second));
        SceneAnimated {
            road_light: self.road_light.get(),
            brake: ((deceleration - lighting) / (lit - lighting)).clamp(0.0, 1.0),
            heading: self.heading.get(),
            bend: self.bend.get(),
            flow: self.flow.get(),
            breath: (TAU * self.breath.get()).sin(),
            meters_per_second: self.meters_per_second.get().max(0.0),
        }
    }
}

pub(super) struct SpeedMotion {
    needle: Needle,
    trail: Animation<f64>,
    gps_mark: Animation<f64>,
    bug: Animation<f64>,
    bug_scale: Animation<f64>,
    bug_lit: Animation<f64>,
}

impl SpeedMotion {
    pub(super) fn sample(&self) -> SpeedAnimated {
        SpeedAnimated {
            needle: self.needle.position(),
            needle_rate: self.needle.rate(),
            trail: self.trail.get(),
            gps_mark: self.gps_mark.get(),
            bug: self.bug.get(),
            bug_scale: self.bug_scale.get().clamp(0.0, LARGEST_BUG),
            bug_lit: self.bug_lit.get().clamp(0.0, 1.0),
        }
    }
}

pub(super) struct CompassMotion {
    heading: Animation<f64>,
}

impl CompassMotion {
    pub(super) fn sample(&self) -> f64 {
        self.heading.get()
    }
}

pub(super) struct GearMotion {
    flash: Animation<f64>,
}

impl GearMotion {
    pub(super) fn sample(&self) -> f64 {
        self.flash.get()
    }
}

pub(super) struct Motion {
    pub scene: SceneMotion,
    pub speed: SpeedMotion,
    pub compass: CompassMotion,
    pub gear: GearMotion,
}

impl Motion {
    pub(super) fn compose(
        ui: &mut Ui,
        shown: &ShownVitals,
        loops: &Loops,
    ) -> Result<Self, CompositionError> {
        let speed = shown.speed.map_or(0.0, |speed| speed.figure.value.get());
        let meters_per_second = shown.speed.map_or(0.0, |speed| speed.meters_per_second);
        let gps = (shown.gps_speed).map_or(speed, |gps| gps.figure.value.get());
        let cruise = shown.cruise;
        let set_speed = cruise.and_then(|cruise| cruise.set_speed);
        let mode = cruise.map(|cruise| cruise.mode);
        let set = matches!(mode, Some(CruiseMode::Holding | CruiseMode::Standby));
        let holding = mode == Some(CruiseMode::Holding);
        let on = |on: bool| if on { 1.0 } else { 0.0 };
        let reduced = ui.local(&MOTION) == MotionPreference::Reduced;
        let flow = compose_loop(ui, ("road-flow", reduced), &loops.flow)?;
        pass_road(&flow, meters_per_second)?;
        let heading = compose_heading(ui, shown.heading)?;
        let scene = SceneMotion {
            road_light: ui.animate("road-light", on(holding), road_light_motion(holding))?,
            heading: heading.clone(),
            bend: compose_bend(ui, shown.course)?,
            meters_per_second: ui.animate("meters-per-second", meters_per_second, NEEDLE_SPRING)?,
            acceleration: (shown.speed)
                .and_then(|speed| speed.track)
                .map(|track| track.acceleration),
            flow,
            breath: compose_loop(ui, ("breath", reduced), &loops.breath)?,
        };
        let speed = SpeedMotion {
            needle: Needle::compose(ui, shown.speed)?,
            trail: ui.animate("trail", speed, TRAIL)?,
            gps_mark: ui.animate("gps-mark", gps, GPS_MARK)?,
            bug: ui.animate("bug", set_speed.map_or(speed, |set| set.value.get()), BUG)?,
            bug_scale: ui.animate("bug-scale", on(set), BUG_SCALE)?,
            bug_lit: ui.animate("bug-lit", on(holding), BUG_LIT)?,
        };
        let compass = CompassMotion { heading };
        let gear = GearMotion {
            flash: compose_gear_flash(ui, shown.indicator)?,
        };
        Ok(Self {
            scene,
            speed,
            compass,
            gear,
        })
    }
}

fn rate(animation: &Animation<f64>) -> f64 {
    let Vector([rate]) = animation.velocity();
    rate.get()
}

fn road_light_motion(holding: bool) -> Tween {
    let duration = if holding { ROAD_LIGHTS_UP } else { ROAD_DIMS };
    Tween::new(duration)
        .easing(Easing::Smooth)
        .preserve_velocity(false)
}

fn compose_loop(
    ui: &mut Ui,
    key: impl Hash,
    frames: &Keyframes<f64>,
) -> Result<Animation<f64>, AnimationError> {
    let remembered = ui.state(key, || None::<Animation<f64>>);
    if let Some(playing) = remembered.peek() {
        return Ok(playing);
    }
    let animation = ui.motion().animation(*frames.first())?;
    animation.play(frames.clone(), FOREVER);
    remembered.set(Some(animation.clone()));
    Ok(animation)
}

fn pass_road(flow: &Animation<f64>, meters_per_second: f64) -> Result<(), CompositionError> {
    match flow.playback_rate(meters_per_second) {
        Ok(()) => flow.resume(),
        Err(PlaybackRateError::NotPositive) => flow.pause(),
        Err(PlaybackRateError::NotFinite) => return Err(NumberError::NotFinite.into()),
    }
    Ok(())
}

fn compose_gear_flash(
    ui: &mut Ui,
    indicator: Option<Indicator>,
) -> Result<Animation<f64>, AnimationError> {
    let fade = Tween::new(GEAR_FLASH)
        .easing(Easing::Smooth)
        .preserve_velocity(false);
    let flash = ui.animate("gear-flash", 0.0, fade)?;
    let shown = ui.state("gear-shown", || indicator);
    let shifted = matches!((shown.peek(), indicator), (Some(before), Some(now)) if before != now);
    shown.set_if_changed(indicator);
    if shifted {
        flash.snap(1.0)?;
        flash.animate_to(0.0, fade)?;
    }
    Ok(flash)
}

fn compose_heading(
    ui: &mut Ui,
    heading: Option<ShownHeading>,
) -> Result<Animation<f64>, AnimationError> {
    let bearing = heading.map(|heading| heading.degrees.get());
    let target = ui.state("heading-target", || None::<f64>);
    let from = target.peek();
    let to = bearing
        .map(|bearing| from.map_or(bearing, |from| from + turn_toward(from, bearing)))
        .or(from);
    target.set_if_changed(to);
    let animation = ui.animate("heading", to.unwrap_or_default(), HEADING)?;
    if let (None, Some(first)) = (from, to) {
        animation.snap(first)?;
    }
    Ok(animation)
}

fn turn_toward(from: f64, bearing: f64) -> f64 {
    (bearing - from + 540.0).rem_euclid(360.0) - 180.0
}

fn compose_bend(ui: &mut Ui, course: Option<CourseFix>) -> Result<Animation<f64>, AnimationError> {
    let last_fix = ui.state("course-fix", || course);
    let bend = ui.state("bend-target", || 0.0);
    let new_fix = (last_fix.peek().zip(course)).filter(|(last, now)| last != now);
    if let Some((last, now)) = new_fix {
        let curvature = now.curvature_since(last);
        bend.set_if_changed(BEND_GAIN * curvature.clamp(-SHARPEST_BEND, SHARPEST_BEND));
    }
    last_fix.set_if_changed(course.or(last_fix.peek()));
    ui.animate("bend", bend.peek(), HEADING)
}

mod needle;

#[cfg(test)]
mod tests;
