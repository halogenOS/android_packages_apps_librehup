// SPDX-License-Identifier: GPL-3.0-only
use std::cell::Cell;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Once};
use std::thread;
use std::time::Duration;

use lavashell_aosp::{AospHost, HostLink, HostScreen, MotionEvent};
use lavashell_core::prelude::{Derived, State};
use lavashell_core::view::ComponentFailure;
use lavashell_runtime::App;
use librehup_aosp_host::log_warning;
use librehup_aosp_screen::{
    MessagesHandoff, ScreenFinish, ScreenMessages, ScreenName, ScreenRun, ScreenRunError,
    ScreenSendError, WindowRunError, remove_stale_screen_cache, run_in_window,
};
use librehup_device_app::DeviceSnapshot;
use librehup_screens_controls::Taps;
use librehup_screens_device::{
    DeviceAction, DeviceScreen, DeviceScreenError, DeviceState, SettingsScreen,
};
use librehup_screens_theme::DeviceTheme;
use ndk::native_window::NativeWindow;

use crate::aosp::host_activity::{HostActivity, HostActivityUnavailable};
use crate::aosp::surroundings::{ScreenSurroundings, Surroundings};
use crate::aosp::text_input::SharedInputMethod;
use crate::aosp::worker::{DeviceWorker, ScreenGone, WorkerStopped};

const DEVICE_SCREEN: ScreenName = ScreenName::new("device-screen");
const SETTINGS_SCREEN: ScreenName = ScreenName::new("device-settings-screen");
const LEGACY_PHONE_SCREEN: ScreenName = ScreenName::new("phone-screen");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SurfaceKind {
    Main,
    Settings,
}
pub(crate) const DEVICE_SCREEN_STOP_TIMEOUT: Duration = Duration::from_millis(250);
static CLEAN_LEGACY_CACHE: Once = Once::new();

pub(crate) enum SurfaceInput {
    Changed(Box<Surroundings>),
    Touched(MotionEvent),
    BackPressed,
}

enum ScreenCommand {
    Surroundings(Box<ScreenSurroundings>),
    BackPressed,
}

pub(crate) struct Presenter {
    run: ScreenRun<(), ScreenCommand>,
    changes: ScreenMessages<ScreenCommand>,
    failures: PartFailures,
}

impl Presenter {
    pub(crate) fn start(
        kind: SurfaceKind,
        window: NativeWindow,
        surroundings: Surroundings,
        device: &DeviceWorker,
        input_method: Option<SharedInputMethod>,
        host_activity: Option<HostActivity>,
        on_exit: impl FnOnce() + Send + 'static,
    ) -> Result<Self, RenderError> {
        let (failed, failures) = mpsc::channel();
        let Surroundings {
            display,
            configuration,
            screen,
        } = surroundings;
        let (host, host_screen) =
            AospHost::new(display, configuration, screen.context.animation_speed);
        if let Some(input_method) = input_method {
            host_screen.attach_input_method(input_method);
        }
        let device = device.clone();
        let exit_notice = ExitNotice(Some(Box::new(on_exit)));
        let screen_name = match kind {
            SurfaceKind::Main => DEVICE_SCREEN,
            SurfaceKind::Settings => SETTINGS_SCREEN,
        };
        let (run, changes) = ScreenRun::start(
            screen_name,
            host,
            host_screen,
            window,
            move |link, handoff| {
                let result = match kind {
                    SurfaceKind::Main => {
                        run_main_screen(link, screen, device, host_activity, handoff, failed)
                    }
                    SurfaceKind::Settings => {
                        run_settings_screen(link, screen, device, host_activity, handoff, failed)
                    }
                };
                if let Err(error) = result {
                    log_warning("the device screen ended with a failure", &error);
                }
                drop(exit_notice);
            },
        )
        .map_err(RenderError::Start)?;
        Ok(Self {
            run,
            changes,
            failures: PartFailures(failures),
        })
    }

    pub(crate) fn show(
        &self,
        window: &NativeWindow,
        surroundings: &Surroundings,
    ) -> Result<(), DrawingEnded> {
        self.change_surroundings(surroundings.clone())
            .map_err(|_views_ended| DrawingEnded)?;
        self.run.surface_created(window.clone());
        if self.run.has_ended() {
            Err(DrawingEnded)
        } else {
            Ok(())
        }
    }

    pub(crate) fn has_ended(&self) -> bool {
        self.run.has_ended()
    }

    pub(crate) fn forward(&self, input: SurfaceInput) -> Result<(), RenderError> {
        self.take_failure()?;
        match input {
            SurfaceInput::Changed(surroundings) => {
                if let Err(error) = self.change_surroundings(*surroundings) {
                    log_warning("the device screen keeps its last surroundings", &error);
                }
                self.run.screen().surface_changed();
            }
            SurfaceInput::Touched(event) => self.run.screen().motion(event),
            SurfaceInput::BackPressed => {
                if let Err(error) = self.changes.send(ScreenCommand::BackPressed) {
                    log_warning("cannot deliver back press to the device screen", &error);
                }
            }
        }
        Ok(())
    }

    pub(crate) fn screen(&self) -> Arc<HostScreen> {
        Arc::clone(self.run.screen())
    }

    pub(crate) fn finish(self) -> Result<(), RenderError> {
        if !self.run.has_ended() {
            return Ok(());
        }
        self.finish_bounded()
    }

    pub(crate) fn finish_ended(self) -> Result<(), RenderError> {
        self.finish_within(DEVICE_SCREEN_STOP_TIMEOUT)
    }

    pub(crate) fn finish_wedged(self) -> Result<(), RenderError> {
        self.finish_within(Duration::ZERO)
    }

    fn finish_bounded(self) -> Result<(), RenderError> {
        self.finish_within(DEVICE_SCREEN_STOP_TIMEOUT)
    }

    fn finish_within(self, timeout: Duration) -> Result<(), RenderError> {
        let outcome = self
            .run
            .finish_bounded(timeout, "device-screen-reaper", |result| {
                if let Err(error) = result {
                    log_warning(
                        "the reaped device screen thread ended with a failure",
                        &error,
                    );
                }
            });
        match outcome {
            ScreenFinish::Finished(result) => result.map_err(RenderError::Host),
            ScreenFinish::ReapedInBackground { active_reapers } => {
                log_warning(
                    "the device screen thread is blocked; reaping in background",
                    &DeviceScreenStopTimedOut {
                        timeout,
                        active_reapers,
                    },
                );
                Ok(())
            }
            ScreenFinish::ReaperLimitReached { active_reapers } => {
                log_warning(
                    "the device screen thread is blocked and background reaper limit was reached",
                    &DeviceScreenStopTimedOut {
                        timeout,
                        active_reapers,
                    },
                );
                Ok(())
            }
            ScreenFinish::ReaperStartFailed(error) => {
                log_warning(
                    "the device screen thread is blocked and its cleanup thread failed to start",
                    &error,
                );
                Ok(())
            }
        }
    }

    pub(crate) fn take_failure(&self) -> Result<(), RenderError> {
        self.failures.take()
    }

    fn change_surroundings(&self, surroundings: Surroundings) -> Result<(), ScreenSendError> {
        let host = self.run.host();
        let Surroundings {
            display,
            configuration,
            screen,
        } = surroundings;
        self.run.screen().display_changed(display);
        host.configuration_changed(configuration);
        host.animation_speed_changed(screen.context.animation_speed);
        self.changes
            .send(ScreenCommand::Surroundings(Box::new(screen)))
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct DrawingEnded;

struct ExitNotice(Option<Box<dyn FnOnce() + Send>>);

impl Drop for ExitNotice {
    fn drop(&mut self) {
        if let Some(notify) = self.0.take() {
            notify();
        }
    }
}

struct BackHandlingGuard(Option<HostActivity>);

impl Drop for BackHandlingGuard {
    fn drop(&mut self) {
        if let Some(host) = &self.0 {
            host.set_handles_back(false);
        }
    }
}

#[derive(Clone)]
struct BackSync {
    host: Option<HostActivity>,
    reported: Rc<Cell<bool>>,
}

impl BackSync {
    fn new(host: Option<HostActivity>) -> Self {
        Self {
            host,
            reported: Rc::new(Cell::new(false)),
        }
    }

    fn set_enabled(&self, handles_back: bool) {
        if handles_back != self.reported.get() {
            self.reported.set(handles_back);
            if let Some(host) = self.host.as_ref() {
                host.set_handles_back(handles_back);
            }
        }
    }

    fn update(&self, screen: &DeviceScreen, snapshot: &State<DeviceSnapshot>) {
        let handles_back =
            screen.has_open_dialog() || snapshot.with(|s| s.connection.back_action().is_some());
        self.set_enabled(handles_back);
    }

    fn update_settings(&self, screen: &SettingsScreen) {
        self.set_enabled(screen.handles_back());
    }
}

#[derive(Debug)]
struct DeviceScreenStopTimedOut {
    timeout: Duration,
    active_reapers: usize,
}

impl Display for DeviceScreenStopTimedOut {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        if self.timeout.is_zero() {
            write!(
                formatter,
                "the wedged device screen thread is still running (active reapers: {})",
                self.active_reapers
            )
        } else {
            write!(
                formatter,
                "the device screen thread did not exit within {} ms (active reapers: {})",
                self.timeout.as_millis(),
                self.active_reapers
            )
        }
    }
}

impl StdError for DeviceScreenStopTimedOut {}

#[derive(Debug)]
struct StaleCacheCleanPanicked;

impl Display for StaleCacheCleanPanicked {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the stale screen cache cleanup thread panicked")
    }
}

impl StdError for StaleCacheCleanPanicked {}

struct StaleCacheCleanGuard(Option<thread::JoinHandle<()>>);

impl Drop for StaleCacheCleanGuard {
    fn drop(&mut self) {
        if let Some(handle) = self.0.take()
            && handle.join().is_err()
        {
            log_warning(
                "the stale screen cache cleanup thread did not stop cleanly",
                &StaleCacheCleanPanicked,
            );
        }
    }
}

struct PartFailures(Receiver<RenderError>);

impl PartFailures {
    fn take(&self) -> Result<(), RenderError> {
        self.0.try_recv().map_or(Ok(()), Err)
    }
}

impl Drop for PartFailures {
    fn drop(&mut self) {
        for failure in self.0.try_iter() {
            log_warning("the device screen ended after a failure", &failure);
        }
    }
}

fn derive_device_state(
    surroundings: State<ScreenSurroundings>,
    snapshot: State<DeviceSnapshot>,
) -> Derived<DeviceState> {
    Derived::new(move || {
        surroundings.with(|surroundings| {
            let current = snapshot.get();
            DeviceState {
                connection: current.connection,
                live_status: current.live_status,
                language: surroundings.context.language,
                hour_cycle: surroundings.context.hour_cycle,
                system_bars: surroundings.system_bars,
                ime_bottom: surroundings.ime_bottom,
                app_access: current.app_access,
                managed_apps: current.managed_apps,
                app_access_status: current.app_access_status,
                security_settings: current.security_settings,
                security_settings_status: current.security_settings_status,
                safe_mode: current.safe_mode,
            }
        })
    })
}

fn run_main_screen(
    link: HostLink,
    surroundings: ScreenSurroundings,
    device: DeviceWorker,
    host_activity: Option<HostActivity>,
    handoff: MessagesHandoff<ScreenCommand>,
    failures: Sender<RenderError>,
) -> Result<(), RenderError> {
    let mut stale_cache_clean = StaleCacheCleanGuard(None);
    CLEAN_LEGACY_CACHE.call_once(|| {
        match thread::Builder::new()
            .name("stale-cache-clean".to_owned())
            .spawn(|| remove_stale_screen_cache(LEGACY_PHONE_SCREEN))
        {
            Ok(handle) => stale_cache_clean.0 = Some(handle),
            Err(error) => log_warning("cannot start thread to remove stale screen cache", &error),
        }
    });
    let theme = State::new(DeviceTheme::device(&surroundings.dark_roles));
    let configured = surroundings.context.configure(App::new(), &theme.get());
    let surroundings = State::new(surroundings);
    let screen = Rc::new(DeviceScreen::new().map_err(RenderError::Screen)?);
    let snapshot = State::new(device.snapshot().map_err(RenderError::Connection)?);
    let clear_back = BackHandlingGuard(host_activity.clone());
    let back_sync = BackSync::new(host_activity);
    back_sync.update(&screen, &snapshot);
    let (changed, themed, dismiss, back_snapshot, back_device, command_back) = (
        surroundings.clone(),
        theme.clone(),
        Rc::clone(&screen),
        snapshot.clone(),
        device.clone(),
        back_sync.clone(),
    );
    let mut app = handoff.hand(configured, move |command: ScreenCommand| match command {
        ScreenCommand::Surroundings(next) => {
            themed.set_if_changed(DeviceTheme::device(&next.dark_roles));
            changed.set_if_changed(*next);
        }
        ScreenCommand::BackPressed => {
            if dismiss.has_open_dialog() {
                dismiss.dismiss_open_dialog();
                command_back.update(&dismiss, &back_snapshot);
            } else if let Some(action) = back_snapshot.with(|s| s.connection.back_action()) {
                back_device.tap(action);
            }
        }
    });
    let followed = snapshot.clone();
    let message_screen = Rc::clone(&screen);
    let message_back = back_sync.clone();
    let snapshots = app.on_message(move |next| {
        followed.set_if_changed(next);
        message_back.update(&message_screen, &followed);
    });
    device.watch(Box::new(move |next| {
        snapshots.send(next).map_err(|_views_ended| ScreenGone)
    }));
    let state = derive_device_state(surroundings, snapshot.clone());
    let taps = Taps::new(move |action| device.tap(action));
    let app = app.failure_observer(move |_, failure| {
        if let Err(mpsc::SendError(unread)) = failures.send(RenderError::Part(failure)) {
            log_warning(
                "the device screen failed after its surface was let go",
                &unread,
            );
        }
    });
    let run_result = run_in_window(link, DEVICE_SCREEN, "device screen", app, move |ui| {
        state.with(|state| theme.with(|theme| screen.compose(ui, theme, state, &taps)));
        back_sync.update(&screen, &snapshot);
    })
    .map_err(RenderError::Run);
    drop(clear_back);
    drop(stale_cache_clean);
    run_result
}

fn run_settings_screen(
    link: HostLink,
    surroundings: ScreenSurroundings,
    device: DeviceWorker,
    host_activity: Option<HostActivity>,
    handoff: MessagesHandoff<ScreenCommand>,
    failures: Sender<RenderError>,
) -> Result<(), RenderError> {
    device.tap(DeviceAction::RefreshSecuritySettings);
    device.tap(DeviceAction::RefreshManagedApps);
    let theme = State::new(DeviceTheme::device(&surroundings.dark_roles));
    let configured = surroundings.context.configure(App::new(), &theme.get());
    let surroundings = State::new(surroundings);
    let clear_back = BackHandlingGuard(host_activity.clone());
    let close_host = host_activity.clone();
    let back_close_host = host_activity.clone();
    let back_sync = BackSync::new(host_activity);
    let page_back_sync = back_sync.clone();
    let screen = Rc::new(
        SettingsScreen::new()
            .map_err(RenderError::Screen)?
            .with_on_handles_back(Taps::new(move |enabled| {
                page_back_sync.set_enabled(enabled);
            })),
    );
    let snapshot = State::new(device.snapshot().map_err(RenderError::Connection)?);
    back_sync.update_settings(&screen);
    let (changed, themed, back_screen, command_back) = (
        surroundings.clone(),
        theme.clone(),
        Rc::clone(&screen),
        back_sync.clone(),
    );
    let mut app = handoff.hand(configured, move |command: ScreenCommand| match command {
        ScreenCommand::Surroundings(next) => {
            themed.set_if_changed(DeviceTheme::device(&next.dark_roles));
            changed.set_if_changed(*next);
        }
        ScreenCommand::BackPressed => {
            if back_screen.handle_back() {
                command_back.update_settings(&back_screen);
            } else {
                command_back.set_enabled(false);
                match back_close_host.as_ref() {
                    Some(host) => host.close_host_activity(),
                    None => log_warning(
                        "cannot close settings screen because host activity is unavailable",
                        &HostActivityUnavailable,
                    ),
                }
            }
        }
    });
    let followed = snapshot.clone();
    let snapshots = app.on_message(move |next| {
        followed.set_if_changed(next);
    });
    device.watch(Box::new(move |next| {
        snapshots.send(next).map_err(|_views_ended| ScreenGone)
    }));
    let state = derive_device_state(surroundings, snapshot);
    let taps = Taps::new(move |action| device.tap(action));
    let close = Taps::new(move |()| match close_host.as_ref() {
        Some(host) => host.close_host_activity(),
        None => log_warning(
            "cannot close settings screen because host activity is unavailable",
            &HostActivityUnavailable,
        ),
    });
    let app = app.failure_observer(move |_, failure| {
        if let Err(mpsc::SendError(unread)) = failures.send(RenderError::Part(failure)) {
            log_warning(
                "the device settings screen failed after its surface was let go",
                &unread,
            );
        }
    });
    let run_result = run_in_window(
        link,
        SETTINGS_SCREEN,
        "device settings screen",
        app,
        move |ui| {
            state.with(|state| theme.with(|theme| screen.compose(ui, theme, state, &taps, &close)));
            back_sync.update_settings(&screen);
        },
    )
    .map_err(RenderError::Run);
    drop(clear_back);
    run_result
}

#[derive(Debug)]
pub(crate) enum RenderError {
    Start(io::Error),
    Host(ScreenRunError),
    Connection(WorkerStopped),
    Screen(DeviceScreenError),
    Run(WindowRunError),
    Part(ComponentFailure),
}

impl Display for RenderError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Start(_) => "cannot start drawing the device screen",
            Self::Host(_) => "the Surface used by the device screen failed",
            Self::Connection(_) => "cannot read the connection that the device screen shows",
            Self::Screen(_) => "cannot build the device screen",
            Self::Run(_) => "drawing the device screen failed",
            Self::Part(_) => "a part of the device screen failed and is left out",
        })
    }
}

impl StdError for RenderError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Start(error) => Some(error),
            Self::Host(error) => Some(error),
            Self::Connection(error) => Some(error),
            Self::Screen(error) => Some(error),
            Self::Run(error) => Some(error),
            Self::Part(error) => Some(error),
        }
    }
}
