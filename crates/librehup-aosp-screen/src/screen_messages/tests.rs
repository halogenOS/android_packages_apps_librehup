// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::rc::Rc;

use lavashell_core::prelude::{Density, DpExt};
use lavashell_runtime::window::Window;
use lavashell_runtime::{App, RunError, SetupError, run};
use lavashell_test_platform::{
    Error as PlatformError, HostScript, ScriptedSetup, TestPlatform, registered_store,
};
use lavashell_test_platform_stand_ins::NoBackend;

use super::{EndOnDrop, SendError, handoff};

type ScriptedRunError = RunError<TestPlatform<NoBackend>>;

#[derive(Debug)]
enum TestError {
    Setup(SetupError),
    Run(ScriptedRunError),
    Send(SendError),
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

impl From<SendError> for TestError {
    fn from(error: SendError) -> Self {
        Self::Send(error)
    }
}

impl Display for TestError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Setup(_) => "the window of the test cannot be added",
            Self::Run(_) => "the run of the test failed",
            Self::Send(_) => "a change of the test cannot be sent",
        })
    }
}

impl Error for TestError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Setup(error) => Some(error),
            Self::Run(error) => Some(error),
            Self::Send(error) => Some(error),
        }
    }
}

type TestResult = Result<(), TestError>;

fn app_with_window() -> Result<App, SetupError> {
    let mut app = App::new().facts(lavashell_test_fixtures::facts());
    let window = Window::new("screen", "test.screen").size(100.dp(), 100.dp());
    app.window(window, |_| {})?;
    Ok(app)
}

fn run_until_rest(app: App) -> Result<(), ScriptedRunError> {
    let script = HostScript::new(Density::ONE).expect_run_end();
    let (ran, _frames_are_not_recorded) = script.serve(|host| {
        run::<TestPlatform<NoBackend>>(app, registered_store(), |registered| ScriptedSetup {
            host,
            registered,
        })
    });
    ran
}

#[test]
fn a_run_ends_once_the_thread_that_started_it_ends_it() -> TestResult {
    let (handoff, handed) = handoff::<u32>();
    let app = handoff.hand(app_with_window()?, |_| {});
    drop(EndOnDrop(handed.wait()));
    run_until_rest(app)?;
    Ok(())
}

#[test]
fn a_run_that_was_not_ended_keeps_its_window_open_after_its_messages_are_dropped() -> TestResult {
    let (handoff, handed) = handoff::<u32>();
    let app = handoff.hand(app_with_window()?, |_| {});
    drop(handed.wait());
    let ran = run_until_rest(app);
    assert!(matches!(
        ran,
        Err(RunError::Platform(PlatformError::RunNotEnded { .. }))
    ));
    Ok(())
}

#[test]
fn changes_sent_before_the_end_reach_the_views_in_order() -> TestResult {
    let applied = Rc::new(RefCell::new(Vec::new()));
    let applying = Rc::clone(&applied);
    let (handoff, handed) = handoff();
    let app = handoff.hand(app_with_window()?, move |change| {
        applying.borrow_mut().push(change);
    });
    let messages = handed.wait();
    messages.send(1)?;
    messages.send(2)?;
    drop(EndOnDrop(messages));
    run_until_rest(app)?;
    assert_eq!(*applied.borrow(), [1, 2]);
    Ok(())
}

#[test]
fn a_run_that_ended_takes_no_more_changes() -> TestResult {
    let (handoff, handed) = handoff::<u32>();
    let app = handoff.hand(app_with_window()?, |_| {});
    let messages = handed.wait();
    drop(EndOnDrop(messages.clone()));
    run_until_rest(app)?;
    assert!(matches!(messages.send(1), Err(SendError::Send(_))));
    Ok(())
}

#[test]
fn a_run_that_ended_before_handing_over_its_messages_takes_no_changes() {
    let (handoff, handed) = handoff::<u32>();
    drop(handoff);
    assert!(matches!(handed.wait().send(1), Err(SendError::NotTaken)));
}
