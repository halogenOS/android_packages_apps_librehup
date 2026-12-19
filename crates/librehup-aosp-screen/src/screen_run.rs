// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;
use std::sync::Arc;
use std::time::Duration;

use lavashell_aosp::{AospHost, AospHostError, HostLink, HostScreen, NativeWindow};
use lavashell_core::frame::{FrameDemand, FrameDueTimes};

use crate::bounded_join::{BoundedThread, JoinOutcome, spawn_bounded};
use crate::screen_messages::{EndOnDrop, MessagesHandoff, ScreenMessages, handoff};
use crate::screen_name::ScreenName;

pub enum ScreenFinish<T> {
    Finished(Result<T, ScreenRunError>),
    ReapedInBackground { active_reapers: usize },
    ReaperLimitReached { active_reapers: usize },
    ReaperStartFailed(io::Error),
}

pub struct ScreenRun<T, M> {
    host: AospHost,
    end: EndOnDrop<M>,
    screen: Arc<HostScreen>,
    thread: BoundedThread<Result<T, AospHostError>>,
}

impl<T: Send + 'static, M: Send + 'static> ScreenRun<T, M> {
    /// # Errors
    /// Returns the error when the thread for `host` fails to start.
    pub fn start(
        name: ScreenName,
        host: AospHost,
        screen: HostScreen,
        window: ndk::native_window::NativeWindow,
        run: impl FnOnce(HostLink, MessagesHandoff<M>) -> T + Send + 'static,
    ) -> io::Result<(Self, ScreenMessages<M>)> {
        Self::start_with_surface(
            name,
            host,
            screen,
            |screen| screen.surface_created(NativeWindow::new(window)),
            run,
        )
    }

    /// # Errors
    /// Returns the error when the thread for `host` fails to start.
    pub fn start_app_timed(
        name: ScreenName,
        host: AospHost,
        screen: HostScreen,
        window: ndk::native_window::NativeWindow,
        due_times: FrameDueTimes,
        on_frame_demand: impl Fn(FrameDemand) + Send + 'static,
        run: impl FnOnce(HostLink, MessagesHandoff<M>) -> T + Send + 'static,
    ) -> io::Result<(Self, ScreenMessages<M>)> {
        Self::start_with_surface(
            name,
            host,
            screen,
            |screen| {
                screen.app_timed_surface_created(
                    NativeWindow::new(window),
                    due_times,
                    on_frame_demand,
                );
            },
            run,
        )
    }

    fn start_with_surface(
        name: ScreenName,
        host: AospHost,
        screen: HostScreen,
        attach_surface: impl FnOnce(&HostScreen),
        run: impl FnOnce(HostLink, MessagesHandoff<M>) -> T + Send + 'static,
    ) -> io::Result<(Self, ScreenMessages<M>)> {
        let (handoff, handed) = handoff();
        let served = host.clone();
        let thread = spawn_bounded(name.as_str(), move || {
            served.serve(|link| run(link, handoff))
        })?;
        attach_surface(&screen);
        let messages = handed.wait();
        let shown = Self {
            host,
            end: EndOnDrop(messages.clone()),
            screen: Arc::new(screen),
            thread,
        };
        Ok((shown, messages))
    }

    pub fn surface_created(&self, window: ndk::native_window::NativeWindow) {
        self.screen.surface_created(NativeWindow::new(window));
    }

    pub fn app_timed_surface_created(
        &self,
        window: ndk::native_window::NativeWindow,
        due_times: FrameDueTimes,
        on_frame_demand: impl Fn(FrameDemand) + Send + 'static,
    ) {
        self.screen.app_timed_surface_created(
            NativeWindow::new(window),
            due_times,
            on_frame_demand,
        );
    }

    pub fn surface_destroyed(&self) {
        self.screen.surface_destroyed();
    }

    #[must_use]
    pub const fn host(&self) -> &AospHost {
        &self.host
    }

    #[must_use]
    pub const fn screen(&self) -> &Arc<HostScreen> {
        &self.screen
    }

    #[must_use]
    pub fn has_ended(&self) -> bool {
        self.thread.is_finished()
    }

    #[must_use]
    pub fn finish_bounded(
        self,
        timeout: Duration,
        reaper_name: &str,
        on_reaped: impl FnOnce(Result<T, ScreenRunError>) + Send + 'static,
    ) -> ScreenFinish<T> {
        let Self { end, thread, .. } = self;
        drop(end);
        match thread.join_or_reap(timeout, reaper_name, move |result| {
            on_reaped(convert_screen_outcome(result));
        }) {
            JoinOutcome::Joined(result) => {
                ScreenFinish::Finished(result.map_err(ScreenRunError::Host))
            }
            JoinOutcome::Panicked(message) => {
                ScreenFinish::Finished(Err(ScreenRunError::Panicked { message }))
            }
            JoinOutcome::ReapedInBackground { active_reapers } => {
                ScreenFinish::ReapedInBackground { active_reapers }
            }
            JoinOutcome::ReaperLimitReached { active_reapers } => {
                ScreenFinish::ReaperLimitReached { active_reapers }
            }
            JoinOutcome::ReaperStartFailed(error) => ScreenFinish::ReaperStartFailed(error),
        }
    }
}

fn convert_screen_outcome<T>(
    outcome: Result<Result<T, AospHostError>, Option<String>>,
) -> Result<T, ScreenRunError> {
    outcome
        .map_err(|message| ScreenRunError::Panicked { message })?
        .map_err(ScreenRunError::Host)
}

#[derive(Debug)]
pub enum ScreenRunError {
    Panicked { message: Option<String> },
    Host(AospHostError),
}

impl Display for ScreenRunError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Panicked {
                message: Some(message),
            } => write!(formatter, "the run of a screen panicked: {message}"),
            Self::Panicked { message: None } => formatter.write_str("the run of a screen panicked"),
            Self::Host(_) => formatter.write_str("the host used by a screen failed"),
        }
    }
}

impl StdError for ScreenRunError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Panicked { .. } => None,
            Self::Host(error) => Some(error),
        }
    }
}
