// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::num::NonZeroU8;
use std::rc::Rc;
use std::time::{Duration, Instant};

use lavashell_core::animation::KeyframesError;
use lavashell_core::prelude::{Density, Dp, MOTION, MotionPreference, Size, State, View, Viewport};
use librehup_screens_test_support::{Screen, SupportError};
use librehup_vehicle_apps::MeasurementSystem;
use librehup_vehicle_data::{
    Acceleration, Gear, Heading, InvalidValue, Position, Speed, SpeedTrack, VehicleData,
};
use librehup_vitals_app::ShownVitals;

use super::{GEAR_FLASH, Loops, Motion, SceneAnimated, SpeedAnimated};

#[derive(Debug)]
enum TestError {
    Support(SupportError),
    Loops(KeyframesError),
    Value(InvalidValue),
    NotComposed,
}

impl From<SupportError> for TestError {
    fn from(error: SupportError) -> Self {
        Self::Support(error)
    }
}

impl From<KeyframesError> for TestError {
    fn from(error: KeyframesError) -> Self {
        Self::Loops(error)
    }
}

impl From<InvalidValue> for TestError {
    fn from(error: InvalidValue) -> Self {
        Self::Value(error)
    }
}

impl Display for TestError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Support(_) => "the view under test cannot be framed",
            Self::Loops(_) => "the repeating motions cannot be built",
            Self::Value(_) => "a value of the fixture is invalid",
            Self::NotComposed => "the motion was not composed",
        })
    }
}

impl Error for TestError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Support(error) => Some(error),
            Self::Loops(error) => Some(error),
            Self::Value(error) => Some(error),
            Self::NotComposed => None,
        }
    }
}

type TestResult = Result<(), TestError>;

const SCREEN: Size = Size::new(Dp::new(800.0), Dp::new(480.0));
const AT_REST: Duration = Duration::from_secs(10);

struct Driven {
    screen: Screen,
    data: State<VehicleData>,
    track: State<Option<SpeedTrack>>,
    motion: Rc<RefCell<Option<Motion>>>,
}

impl Driven {
    fn new(data: VehicleData) -> Result<Self, TestError> {
        let loops = Loops::new()?;
        let data = State::new(data);
        let track = State::new(None);
        let motion = Rc::new(RefCell::new(None));
        let (shown, tracked, composed) = (data.clone(), track.clone(), Rc::clone(&motion));
        let view = View::new(lavashell_test_fixtures::facts(), move |ui| {
            let track = tracked.get();
            let vitals = shown.with(|data| ShownVitals::of(data, track, MeasurementSystem::Metric));
            match Motion::compose(ui, &vitals, &loops) {
                Ok(motion) => *composed.borrow_mut() = Some(motion),
                Err(error) => ui.fail(error),
            }
        });
        view.provide(&MOTION, MotionPreference::Full);
        let mut screen = Screen::new(view, Viewport::new(SCREEN, Density::ONE));
        screen.frame()?;
        Ok(Self {
            screen,
            data,
            track,
            motion,
        })
    }

    fn show(&mut self, data: VehicleData) -> TestResult {
        self.data.set(data);
        Ok(self.screen.frame()?)
    }

    fn show_track(&mut self, track: SpeedTrack) -> TestResult {
        self.track.set(Some(track));
        Ok(self.screen.frame()?)
    }

    fn scene(&self) -> Result<SceneAnimated, TestError> {
        (self.motion.borrow().as_ref())
            .map(|motion| motion.scene.sample())
            .ok_or(TestError::NotComposed)
    }

    fn speed(&self) -> Result<SpeedAnimated, TestError> {
        (self.motion.borrow().as_ref())
            .map(|motion| motion.speed.sample())
            .ok_or(TestError::NotComposed)
    }

    fn compass(&self) -> Result<f64, TestError> {
        (self.motion.borrow().as_ref())
            .map(|motion| motion.compass.sample())
            .ok_or(TestError::NotComposed)
    }

    fn gear_flash(&self) -> Result<f64, TestError> {
        (self.motion.borrow().as_ref())
            .map(|motion| motion.gear.sample())
            .ok_or(TestError::NotComposed)
    }
}

fn moving_at(kilometers_per_hour: f64) -> Result<VehicleData, TestError> {
    Ok(VehicleData {
        speed: Some(Speed::new(kilometers_per_hour)?),
        ..VehicleData::default()
    })
}

fn track(
    kilometers_per_hour: f64,
    meters_per_second_squared: f64,
) -> Result<SpeedTrack, TestError> {
    Ok(SpeedTrack {
        at: Instant::now(),
        speed: Speed::new(kilometers_per_hour)?,
        acceleration: Acceleration::from_meters_per_second_squared(meters_per_second_squared)?,
    })
}

fn heading_to(degrees: f64) -> Result<VehicleData, TestError> {
    Ok(VehicleData {
        position: Some(Position::new(48.0, 11.0, None)?),
        heading: Some(Heading::new(degrees)?),
        ..moving_at(50.0)?
    })
}

fn in_gear(gear: Gear) -> VehicleData {
    VehicleData {
        gear: Some(gear),
        ..VehicleData::default()
    }
}

#[test]
fn the_first_bearing_sets_the_heading_to_the_bearing_with_zero_bend() -> TestResult {
    let mut driven = Driven::new(moving_at(50.0)?)?;
    driven.show(heading_to(214.0)?)?;
    let scene = driven.scene()?;
    assert!((scene.heading - 214.0).abs() < f64::EPSILON);
    assert!((driven.compass()? - 214.0).abs() < f64::EPSILON);
    assert!(scene.bend.abs() < f64::EPSILON);
    Ok(())
}

#[test]
fn a_bearing_past_north_turns_the_heading_the_shorter_way_round() -> TestResult {
    let mut driven = Driven::new(heading_to(350.0)?)?;
    driven.show(heading_to(10.0)?)?;
    driven.screen.advance(AT_REST)?;
    assert!((driven.scene()?.heading - 370.0).abs() < 0.5);
    assert!((driven.compass()? - 370.0).abs() < 0.5);
    Ok(())
}

#[test]
fn a_shift_flashes_the_rim_of_the_gear_disc_which_fades_out_but_the_first_gear_does_not()
-> TestResult {
    let mut driven = Driven::new(in_gear(Gear::Drive))?;
    assert!(driven.gear_flash()?.abs() < f64::EPSILON);
    driven.show(in_gear(Gear::Forward(NonZeroU8::MIN.saturating_add(2))))?;
    assert!(driven.gear_flash()? > 0.9);
    driven.screen.advance(GEAR_FLASH)?;
    assert!(driven.gear_flash()?.abs() < f64::EPSILON);
    Ok(())
}

#[test]
fn a_drop_in_speed_lights_the_brake_lights() -> TestResult {
    let mut driven = Driven::new(moving_at(100.0)?)?;
    driven.screen.advance(AT_REST)?;
    assert!(driven.scene()?.brake.abs() < f64::EPSILON);
    driven.show(moving_at(50.0)?)?;
    driven.screen.frame()?;
    assert!(driven.scene()?.brake > 0.0);
    Ok(())
}

#[test]
fn a_vehicle_at_a_standstill_leaves_the_road_still() -> TestResult {
    let mut driven = Driven::new(moving_at(0.0)?)?;
    let before = driven.scene()?.flow;
    driven.screen.advance(AT_REST)?;
    assert!((driven.scene()?.flow - before).abs() < f64::EPSILON);
    Ok(())
}

#[test]
fn the_needle_follows_a_track_extended_at_its_rate_for_a_quarter_second() -> TestResult {
    let mut driven = Driven::new(moving_at(50.0)?)?;
    driven.screen.advance(AT_REST)?;
    driven.show_track(track(50.0, 10.0)?)?;
    driven.screen.advance(AT_REST)?;

    let needle = driven.speed()?.needle;
    assert!((needle - 59.0).abs() < 0.01, "{needle}");
    Ok(())
}

#[test]
fn a_braking_track_stops_the_needle_at_zero() -> TestResult {
    let mut driven = Driven::new(moving_at(1.0)?)?;
    driven.show_track(track(1.0, -10.0 / 3.6)?)?;
    driven.screen.advance(AT_REST)?;

    let needle = driven.speed()?.needle;
    assert!(needle.abs() < 0.01, "{needle}");
    Ok(())
}

#[test]
fn the_brake_lights_follow_the_acceleration_of_the_track_over_the_change_of_the_reading()
-> TestResult {
    let mut driven = Driven::new(moving_at(100.0)?)?;
    driven.show_track(track(100.0, 0.5)?)?;
    driven.screen.advance(AT_REST)?;
    driven.show(moving_at(50.0)?)?;
    driven.screen.frame()?;
    assert!(driven.scene()?.brake.abs() < f64::EPSILON);

    driven.show_track(track(99.0, -3.0)?)?;
    assert!((driven.scene()?.brake - 1.0).abs() < f64::EPSILON);
    Ok(())
}
