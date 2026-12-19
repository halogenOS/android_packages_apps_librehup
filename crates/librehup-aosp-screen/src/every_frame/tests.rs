// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::rc::Rc;
use std::time::Duration;

use lavashell_core::prelude::{Density, DpExt, constant};
use lavashell_runtime::window::Window;
use lavashell_runtime::{App, RunError, SetupError, run};
use lavashell_test_platform::{
    Error as PlatformError, FrameInterval, HostBackend, HostScript, Pace, PacedLinks,
    ScriptedSetup, TestPlatform, registered_store,
};

use super::draw_every_frame;

const FRAMES: usize = 5;

type ScriptedRunError = RunError<TestPlatform<HostBackend>>;

#[derive(Debug)]
enum TestError {
    Setup(SetupError),
    Run(ScriptedRunError),
    Record(PlatformError),
}

impl From<SetupError> for TestError {
    fn from(error: SetupError) -> Self {
        Self::Setup(error)
    }
}

impl From<ScriptedRunError> for TestError {
    fn from(error: ScriptedRunError) -> Self {
        Self::Run(error)
    }
}

impl Display for TestError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Setup(_) => "the window of the test cannot be added",
            Self::Run(_) => "the run of the test failed",
            Self::Record(_) => "the frames of the test were not recorded",
        })
    }
}

impl Error for TestError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Setup(error) => Some(error),
            Self::Run(error) => Some(error),
            Self::Record(error) => Some(error),
        }
    }
}

fn still_screen() -> Result<App, SetupError> {
    let mut app = App::new().facts(lavashell_test_fixtures::facts());
    let window = Window::new("screen", "test.screen").size(100.dp(), 100.dp());
    app.window(window, |_| {})?;
    Ok(app)
}

fn drawn_frames(app: App) -> Result<Vec<Duration>, TestError> {
    let links = PacedLinks::default();
    let every = Some(constant!(FrameInterval::per_second(60)));
    let (times, pace) = (Rc::new(RefCell::new(Vec::new())), links.pace.clone());
    let drawn = Rc::clone(&times);
    let app = app.view_observer(move |_, timing, _, _| {
        let mut drawn = drawn.borrow_mut();
        drawn.push(timing.presentation);
        pace.publish(if drawn.len() < FRAMES {
            Pace::Wake { at: None, every }
        } else {
            Pace::Finished
        });
    });
    let script = HostScript::new(Density::ONE).record_paced(links);
    let (ran, recorded) = script.serve(|host| {
        run::<TestPlatform<HostBackend>>(app, registered_store(), |registered| ScriptedSetup {
            host,
            registered,
        })
    });
    ran?;
    let recorded = recorded.map_err(TestError::Record)?;
    let times = times.take();
    let last_recorded = recorded
        .frames()
        .last()
        .map(|frame| frame.time.presentation);
    assert_eq!(last_recorded, times.last().copied());
    Ok(times)
}

#[test]
fn a_screen_drawn_only_on_change_stops_drawing_once_it_stands_still() -> Result<(), TestError> {
    assert_eq!(drawn_frames(still_screen()?)?, [Duration::ZERO]);
    Ok(())
}

#[test]
fn a_screen_that_draws_every_frame_keeps_drawing_while_it_stands_still() -> Result<(), TestError> {
    let drawn = drawn_frames(draw_every_frame(still_screen()?, |_| {}))?;

    assert_eq!(drawn.len(), FRAMES);
    assert!(drawn.windows(2).all(|pair| pair[0] < pair[1]));
    Ok(())
}

#[test]
fn each_frame_is_told_the_time_passed_since_the_previous_frame() -> Result<(), TestError> {
    let passed = Rc::new(RefCell::new(Vec::new()));
    let telling = Rc::clone(&passed);
    let app = draw_every_frame(still_screen()?, move |since_previous| {
        telling.borrow_mut().push(since_previous);
    });

    let drawn = drawn_frames(app)?;

    let total: Duration = passed.borrow().iter().sum();
    assert_eq!(passed.borrow().len(), FRAMES);
    assert_eq!(Some(total), drawn.last().copied());
    Ok(())
}
