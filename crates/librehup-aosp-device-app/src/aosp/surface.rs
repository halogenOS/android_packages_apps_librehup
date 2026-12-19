// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvError, RecvTimeoutError, Sender};
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use jni::objects::{JObject, JValue};
use jni::refs::Global;
use jni::{Env, EnvUnowned, jni_sig, jni_str};
use lavashell_aosp::HostScreen;
use librehup_aosp_host::{
    EntryError, WorkerStopped, boundary, call_java, java_vm, log_warning, worker_result,
};
use librehup_aosp_screen::{JoinOutcome, spawn_bounded};

use librehup_device_app::{RecoveryDecision, RecoveryLimiter};

use crate::aosp::host_activity::{HostActivity, HostActivityUnavailable};
use crate::aosp::java::JavaError;
use crate::aosp::render::{
    DEVICE_SCREEN_STOP_TIMEOUT, DrawingEnded, Presenter, SurfaceInput, SurfaceKind,
};
use crate::aosp::surroundings::{Surroundings, read_surroundings};
use crate::aosp::text_input::{self, SharedInputMethod};
use crate::aosp::worker::{DeviceWorker, InstallError, NotInstalled, ThreadPanicked, join_aborted};

type ScreenView = Arc<Global<JObject<'static>>>;

static PENDING_DESTROYS: AtomicUsize = AtomicUsize::new(0);

struct PendingDestroy;

impl PendingDestroy {
    fn enter() -> Self {
        let previous = PENDING_DESTROYS.fetch_add(1, Ordering::AcqRel);
        debug_assert!(previous < usize::MAX);
        Self
    }
}

impl Drop for PendingDestroy {
    fn drop(&mut self) {
        let previous = PENDING_DESTROYS.fetch_sub(1, Ordering::Release);
        debug_assert!(previous > 0);
    }
}

enum SurfaceCommand {
    Created {
        view: ScreenView,
        kind: SurfaceKind,
        window: ndk::native_window::NativeWindow,
        surroundings: Box<Surroundings>,
        device: DeviceWorker,
        input_method: Option<SharedInputMethod>,
        host_activity: Option<HostActivity>,
    },
    Forward {
        view: ScreenView,
        input: SurfaceInput,
    },
    OpenSettings,
    Destroyed {
        view: ScreenView,
        pending: PendingDestroy,
    },
    Detached(ScreenView),
    PresenterEnded {
        surface_id: u64,
        presenter_id: u64,
    },
    RetryRecoveries,
}

static SURFACES: OnceLock<Sender<SurfaceCommand>> = OnceLock::new();

pub(crate) struct PreparedSurfaces {
    commands: Sender<SurfaceCommand>,
    thread: JoinHandle<()>,
}

impl PreparedSurfaces {
    pub(crate) fn commit(self) -> Result<(), InstallError> {
        let Self { commands, thread } = self;
        match SURFACES.set(commands) {
            Ok(()) => {
                drop(thread);
                Ok(())
            }
            Err(commands) => {
                drop(commands);
                join_aborted(
                    thread,
                    "the aborted device screen surface worker did not stop cleanly",
                    "device-surface",
                );
                Err(InstallError::AlreadyInstalled)
            }
        }
    }

    pub(crate) fn abort(self) {
        let Self { commands, thread } = self;
        drop(commands);
        join_aborted(
            thread,
            "the aborted device screen surface worker did not stop cleanly",
            "device-surface",
        );
    }
}

pub(crate) fn prepare() -> Result<PreparedSurfaces, InstallError> {
    if SURFACES.get().is_some() {
        return Err(InstallError::AlreadyInstalled);
    }
    let (commands, receiver) = mpsc::channel();
    let thread = thread::Builder::new()
        .name("device-surface".to_owned())
        .spawn(move || run(&receiver))
        .map_err(InstallError::StartSurface)?;
    Ok(PreparedSurfaces { commands, thread })
}

pub(crate) fn open_settings() -> Result<(), SurfaceError> {
    post(SurfaceCommand::OpenSettings)
}

fn post(command: SurfaceCommand) -> Result<(), SurfaceError> {
    let commands = SURFACES.get().ok_or(SurfaceError::WorkerNotInstalled)?;
    commands
        .send(command)
        .map_err(|_| SurfaceError::WorkerStopped)
}

fn run(commands: &Receiver<SurfaceCommand>) {
    let mut surfaces = DeviceSurfaces::default();
    loop {
        let command = match surfaces.next_retry_delay(Instant::now()) {
            Some(wait) => match commands.recv_timeout(wait) {
                Ok(command) => command,
                Err(RecvTimeoutError::Timeout) => SurfaceCommand::RetryRecoveries,
                Err(RecvTimeoutError::Disconnected) => break,
            },
            None => match commands.recv() {
                Ok(command) => command,
                Err(RecvError) => break,
            },
        };
        match worker_result(|| surfaces.handle(command)) {
            Ok(Ok(())) => {}
            Ok(Err(error)) => log_warning("the device screen surface worker failed", &error),
            Err(WorkerStopped) => log_warning(
                "the device screen surface worker panicked while handling a surface event",
                &ThreadPanicked("device-surface"),
            ),
        }
    }
}

struct LiveSurface {
    kind: SurfaceKind,
    window: ndk::native_window::NativeWindow,
    surroundings: Surroundings,
    device: DeviceWorker,
    input_method: Option<SharedInputMethod>,
    host_activity: Option<HostActivity>,
}

struct ActivePresenter {
    id: u64,
    presenter: Presenter,
    input_method: Option<SharedInputMethod>,
}

struct ShownSurface {
    id: u64,
    view: ScreenView,
    presenter: Option<ActivePresenter>,
    live_surface: Option<LiveSurface>,
    retry_at: Option<Instant>,
}

#[derive(Default)]
struct DeviceSurfaces {
    surfaces: Vec<ShownSurface>,
    next_id: u64,
    visible_reported: bool,
    recovery: RecoveryLimiter,
}

impl DeviceSurfaces {
    fn alloc_id(&mut self) -> u64 {
        self.next_id = self.next_id.wrapping_add(1);
        self.next_id
    }

    fn next_retry_delay(&self, now: Instant) -> Option<Duration> {
        self.surfaces
            .iter()
            .filter(|surface| surface.live_surface.is_some())
            .filter_map(|surface| surface.retry_at)
            .map(|deadline| deadline.saturating_duration_since(now))
            .min()
    }

    fn sync_visibility(&mut self) {
        let visible = self.surfaces.iter().any(|surface| {
            surface
                .live_surface
                .as_ref()
                .is_some_and(|live| live.kind == SurfaceKind::Main)
        });
        if visible != self.visible_reported {
            self.visible_reported = visible;
            librehup_aosp_composition::set_device_screen_visible(visible);
        }
    }

    fn start_presenter(
        surface_id: u64,
        presenter_id: u64,
        view: &ScreenView,
        live: &LiveSurface,
    ) -> Result<ActivePresenter, crate::aosp::render::RenderError> {
        let presenter = Presenter::start(
            live.kind,
            live.window.clone(),
            live.surroundings.clone(),
            &live.device,
            live.input_method.clone(),
            live.host_activity.clone(),
            move || {
                if let Err(error) = post(SurfaceCommand::PresenterEnded {
                    surface_id,
                    presenter_id,
                }) {
                    log_warning(
                        "cannot notify surface worker that the device screen ended",
                        &error,
                    );
                }
            },
        )?;
        text_input::register_screen(
            surface_id,
            Arc::clone(view),
            presenter.screen(),
            live.input_method.clone(),
        );
        Ok(ActivePresenter {
            id: presenter_id,
            presenter,
            input_method: live.input_method.clone(),
        })
    }

    fn handle(&mut self, command: SurfaceCommand) -> Result<(), ViewLookupError> {
        match command {
            SurfaceCommand::Created {
                view,
                kind,
                window,
                surroundings,
                device,
                input_method,
                host_activity,
            } => {
                let live_surface = LiveSurface {
                    kind,
                    window,
                    surroundings: *surroundings,
                    device,
                    input_method,
                    host_activity,
                };
                self.created(view, live_surface)?;
                self.sync_visibility();
            }
            SurfaceCommand::Forward { view, input } => self.forward(&view, input)?,
            SurfaceCommand::OpenSettings => {
                let host = self.surfaces.iter().find_map(|surface| {
                    let live = surface.live_surface.as_ref()?;
                    if live.kind == SurfaceKind::Main {
                        live.host_activity.as_ref()
                    } else {
                        None
                    }
                });
                match host {
                    Some(host) => host.open_settings(),
                    None => log_warning(
                        "cannot open settings because no active device host activity is available",
                        &HostActivityUnavailable,
                    ),
                }
            }
            SurfaceCommand::Destroyed { view, pending } => {
                if let Some(surface) = self.surface_mut(&view)? {
                    let wedged = surface
                        .presenter
                        .as_ref()
                        .is_some_and(|active| !destroy_surface_bounded(active.presenter.screen()));
                    if wedged && let Some(dead) = surface.presenter.take() {
                        text_input::unregister_screen(surface.id);
                        if let Err(error) = dead.presenter.finish_wedged() {
                            log_warning("the wedged device screen ended with a failure", &error);
                        }
                    }
                    surface.live_surface = None;
                    surface.retry_at = None;
                }
                self.sync_visibility();
                drop(pending);
            }
            SurfaceCommand::Detached(view) => {
                if let Some(removed) = self.take_surface(&view)? {
                    text_input::unregister_screen(removed.id);
                }
                self.sync_visibility();
            }
            SurfaceCommand::PresenterEnded {
                surface_id,
                presenter_id,
            } => self.presenter_ended(surface_id, presenter_id),
            SurfaceCommand::RetryRecoveries => self.retry_recoveries(),
        }
        Ok(())
    }

    fn created(
        &mut self,
        view: ScreenView,
        live_surface: LiveSurface,
    ) -> Result<(), ViewLookupError> {
        let mut recover = false;
        if let Some(mut existing) = self.take_surface(&view)?
            && let Some(active) = existing.presenter.take()
        {
            let Err(DrawingEnded) = active
                .presenter
                .show(&live_surface.window, &live_surface.surroundings)
            else {
                if let Err(error) = active.presenter.take_failure() {
                    log_warning("the device screen failed", &error);
                }
                text_input::register_screen(
                    existing.id,
                    Arc::clone(&view),
                    active.presenter.screen(),
                    active.input_method.clone(),
                );
                self.surfaces.push(ShownSurface {
                    id: existing.id,
                    view,
                    presenter: Some(active),
                    live_surface: Some(live_surface),
                    retry_at: None,
                });
                return Ok(());
            };
            text_input::unregister_screen(existing.id);
            if let Err(error) = active.presenter.finish() {
                log_warning("the device screen ended with a failure", &error);
            }
            recover = true;
        }
        let now = Instant::now();
        let surface_id = self.alloc_id();
        let presenter_id = self.alloc_id();
        let shown = ShownSurface {
            id: surface_id,
            view: Arc::clone(&view),
            presenter: None,
            live_surface: Some(live_surface),
            retry_at: None,
        };
        let index = self.surfaces.len();
        self.surfaces.push(shown);
        if recover || self.recovery.in_recovery_window(now) {
            self.recover_surface(index, presenter_id, now);
        } else if let Some(live) = self.surfaces[index].live_surface.as_ref() {
            match Self::start_presenter(surface_id, presenter_id, &view, live) {
                Ok(active) => self.surfaces[index].presenter = Some(active),
                Err(error) => {
                    log_warning("cannot start the device screen", &error);
                    self.schedule_retry(index, Instant::now());
                }
            }
        }
        Ok(())
    }

    fn presenter_ended(&mut self, surface_id: u64, presenter_id: u64) {
        let Some(index) = self
            .surfaces
            .iter()
            .position(|surface| surface.id == surface_id)
        else {
            return;
        };
        let matches_active = self.surfaces[index]
            .presenter
            .as_ref()
            .is_some_and(|active| active.id == presenter_id);
        if !matches_active {
            return;
        }
        if let Some(dead) = self.surfaces[index].presenter.take() {
            text_input::unregister_screen(surface_id);
            if let Err(error) = dead.presenter.finish_ended() {
                log_warning("the device screen ended with a failure", &error);
            }
        }
        let next_presenter_id = self.alloc_id();
        self.recover_surface(index, next_presenter_id, Instant::now());
    }

    fn retry_recoveries(&mut self) {
        let now = Instant::now();
        for index in 0..self.surfaces.len() {
            let due = self.surfaces[index].live_surface.is_some()
                && self.surfaces[index].presenter.is_none()
                && self.surfaces[index]
                    .retry_at
                    .is_some_and(|deadline| now >= deadline);
            if due {
                self.surfaces[index].retry_at = None;
                let next_presenter_id = self.alloc_id();
                self.recover_surface(index, next_presenter_id, now);
            }
        }
    }

    fn recover_surface(&mut self, index: usize, presenter_id: u64, now: Instant) {
        if self.surfaces[index].live_surface.is_none() {
            self.surfaces[index].retry_at = None;
            return;
        }
        match self.recovery.plan_restart(now) {
            RecoveryDecision::RestartNow => {
                self.surfaces[index].retry_at = None;
                let surface_id = self.surfaces[index].id;
                let view = Arc::clone(&self.surfaces[index].view);
                let Some(live) = self.surfaces[index].live_surface.as_ref() else {
                    return;
                };
                match Self::start_presenter(surface_id, presenter_id, &view, live) {
                    Ok(restarted) => self.surfaces[index].presenter = Some(restarted),
                    Err(error) => {
                        log_warning("cannot restart the device screen", &error);
                        self.schedule_retry(index, Instant::now());
                    }
                }
            }
            RecoveryDecision::RetryAfter(delay) => {
                if self.surfaces[index].retry_at.is_none() {
                    log_warning(
                        "delaying device screen restart after repeated exit",
                        &RecoveryThrottled(delay),
                    );
                }
                self.surfaces[index].retry_at = Some(now + delay);
            }
        }
    }

    fn schedule_retry(&mut self, index: usize, now: Instant) {
        let delay = self.recovery.delay_after_start_failure(now);
        log_warning(
            "delaying device screen restart after start failure",
            &RecoveryThrottled(delay),
        );
        self.surfaces[index].retry_at = Some(now + delay);
    }

    fn forward(&mut self, view: &ScreenView, input: SurfaceInput) -> Result<(), ViewLookupError> {
        let Some(index) = self.position(view)? else {
            return Ok(());
        };
        if let SurfaceInput::Changed(surroundings) = &input
            && let Some(live) = self.surfaces[index].live_surface.as_mut()
        {
            live.surroundings = (**surroundings).clone();
        }
        let ended = self.surfaces[index]
            .presenter
            .as_ref()
            .is_none_or(|active| active.presenter.has_ended());
        if ended {
            if let Some(dead) = self.surfaces[index].presenter.take() {
                text_input::unregister_screen(self.surfaces[index].id);
                if let Err(error) = dead.presenter.finish() {
                    log_warning("the device screen ended with a failure", &error);
                }
            }
            let next_presenter_id = self.alloc_id();
            self.recover_surface(index, next_presenter_id, Instant::now());
            if let SurfaceInput::Touched(event) = input
                && let Some(active) = self.surfaces[index].presenter.as_ref()
                && let Err(error) = active.presenter.forward(SurfaceInput::Touched(event))
            {
                log_warning("the restarted device screen failed", &error);
            }
            return Ok(());
        }
        if let Some(active) = self.surfaces[index].presenter.as_ref()
            && let Err(error) = active.presenter.forward(input)
        {
            log_warning("the device screen failed", &error);
        }
        Ok(())
    }

    fn surface_mut(
        &mut self,
        view: &ScreenView,
    ) -> Result<Option<&mut ShownSurface>, ViewLookupError> {
        Ok(self
            .position(view)?
            .and_then(|index| self.surfaces.get_mut(index)))
    }

    fn take_surface(&mut self, view: &ScreenView) -> Result<Option<ShownSurface>, ViewLookupError> {
        Ok(self
            .position(view)?
            .map(|index| self.surfaces.swap_remove(index)))
    }

    fn position(&self, view: &ScreenView) -> Result<Option<usize>, ViewLookupError> {
        let vm = java_vm().ok_or(ViewLookupError::HostUnavailable)?;
        call_java(vm, |env| {
            for (index, shown) in self.surfaces.iter().enumerate() {
                if env.is_same_object(&*shown.view, &**view)? {
                    return Ok(Some(index));
                }
            }
            Ok(None)
        })
        .map_err(ViewLookupError::Compare)
    }
}

#[derive(Debug)]
struct SurfaceDestroyTimedOut {
    active_reapers: usize,
}

impl Display for SurfaceDestroyTimedOut {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "the device screen did not release its destroyed surface within {} ms \
             (active reapers: {})",
            DEVICE_SCREEN_STOP_TIMEOUT.as_millis(),
            self.active_reapers
        )
    }
}

impl StdError for SurfaceDestroyTimedOut {}

fn destroy_surface_bounded(screen: Arc<HostScreen>) -> bool {
    let thread = match spawn_bounded("surface-destroy", move || screen.surface_destroyed()) {
        Ok(thread) => thread,
        Err(error) => {
            log_warning(
                "cannot start bounded wait for device surface destruction",
                &error,
            );
            return false;
        }
    };
    let outcome = thread.join_or_reap(
        DEVICE_SCREEN_STOP_TIMEOUT,
        "surface-destroy-reaper",
        |result| {
            if result.is_err() {
                log_warning(
                    "the reaped device surface destruction thread did not stop cleanly",
                    &ThreadPanicked("surface-destroy"),
                );
            }
        },
    );
    match outcome {
        JoinOutcome::Joined(()) => true,
        JoinOutcome::Panicked(_) => {
            log_warning(
                "the device surface destruction thread panicked",
                &ThreadPanicked("surface-destroy"),
            );
            false
        }
        JoinOutcome::ReapedInBackground { active_reapers } => {
            log_warning(
                "device surface destruction is blocked; reaping in background",
                &SurfaceDestroyTimedOut { active_reapers },
            );
            false
        }
        JoinOutcome::ReaperLimitReached { active_reapers } => {
            log_warning(
                "device surface destruction is blocked and background reaper limit was reached",
                &SurfaceDestroyTimedOut { active_reapers },
            );
            false
        }
        JoinOutcome::ReaperStartFailed(error) => {
            log_warning(
                "device surface destruction is blocked and its cleanup thread failed to start",
                &error,
            );
            false
        }
    }
}

#[derive(Debug)]
struct RecoveryThrottled(Duration);

impl Display for RecoveryThrottled {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "retrying device screen restart in {} ms",
            self.0.as_millis()
        )
    }
}

impl StdError for RecoveryThrottled {}

#[derive(Debug)]
enum ViewLookupError {
    HostUnavailable,
    Compare(jni::errors::Error),
}

impl Display for ViewLookupError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::HostUnavailable => "the Java VM of the device screen is not registered",
            Self::Compare(_) => "cannot tell the views of the device screens apart",
        })
    }
}

impl StdError for ViewLookupError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::HostUnavailable => None,
            Self::Compare(error) => Some(error),
        }
    }
}

#[derive(Debug)]
pub(crate) enum SurfaceError {
    Java(JavaError),
    Window(lavashell_aosp::JavaObjectError),
    Motion(lavashell_aosp::JavaObjectError),
    Device(NotInstalled),
    WorkerNotInstalled,
    WorkerStopped,
}

impl From<JavaError> for SurfaceError {
    fn from(error: JavaError) -> Self {
        Self::Java(error)
    }
}

impl Display for SurfaceError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Java(_) => "cannot read the view of the device screen",
            Self::Window(_) => "cannot get the Surface for the device screen",
            Self::Motion(_) => "cannot read a touch on the device screen",
            Self::Device(_) => "the device screen does not have a connection state to show",
            Self::WorkerNotInstalled => "the device screen surface worker is not installed",
            Self::WorkerStopped => "the device screen surface worker stopped",
        })
    }
}

impl StdError for SurfaceError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Java(error) => Some(error),
            Self::Window(error) | Self::Motion(error) => Some(error),
            Self::Device(error) => Some(error),
            Self::WorkerNotInstalled | Self::WorkerStopped => None,
        }
    }
}

fn keep_display_on(env: &mut Env<'_>, view: &JObject<'_>) -> Result<(), JavaError> {
    let _void = env.call_method(
        view,
        jni_str!("setKeepScreenOn"),
        jni_sig!("(Z)V"),
        &[JValue::Bool(true)],
    )?;
    Ok(())
}

fn post_for_view(
    env: &mut Env<'_>,
    view: &JObject<'_>,
    build: impl FnOnce(&mut Env<'_>, ScreenView) -> Result<SurfaceCommand, SurfaceError>,
) -> Result<(), EntryError<SurfaceError>> {
    let global = Arc::new(
        env.new_global_ref(view)
            .map_err(|error| EntryError::Process(SurfaceError::Java(JavaError::Jni(error))))?,
    );
    let command = build(env, global).map_err(EntryError::Process)?;
    post(command).map_err(EntryError::Process)
}

fn post_surface_created(
    env: &mut Env<'_>,
    view: &JObject<'_>,
    surface: &JObject<'_>,
    kind: SurfaceKind,
) -> Result<(), EntryError<SurfaceError>> {
    post_for_view(env, view, |env, global| {
        if kind == SurfaceKind::Main {
            keep_display_on(env, view)?;
        }
        let input_method = match text_input::create_input_method(env, view, Arc::clone(&global)) {
            Ok(method) => Some(method),
            Err(error) => {
                log_warning(
                    "the device screen will run without soft keyboard integration",
                    &error,
                );
                None
            }
        };
        let host_activity = match HostActivity::new(env, Arc::clone(&global)) {
            Ok(host) => Some(host),
            Err(error) => {
                log_warning(
                    "the device screen will run without host activity integration",
                    &error,
                );
                None
            }
        };
        Ok(SurfaceCommand::Created {
            view: global,
            kind,
            window: lavashell_aosp::window_of_surface(env, surface)
                .map_err(SurfaceError::Window)?,
            surroundings: Box::new(read_surroundings(env, view)?),
            device: DeviceWorker::installed().map_err(SurfaceError::Device)?,
            input_method,
            host_activity,
        })
    })
}

// SAFETY: This uniquely exports NativeEntry.deviceSurfaceCreated with the JNI
// (JNIEnv, jobject, View, Surface) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceSurfaceCreated")]
pub extern "system" fn surface_created(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    view: JObject<'_>,
    surface: JObject<'_>,
) {
    boundary(&mut env, |env: &mut Env<'_>| {
        post_surface_created(env, &view, &surface, SurfaceKind::Main)
    });
}

// SAFETY: This uniquely exports NativeEntry.settingsSurfaceCreated with the JNI
// (JNIEnv, jobject, View, Surface) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_settingsSurfaceCreated")]
pub extern "system" fn settings_surface_created(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    view: JObject<'_>,
    surface: JObject<'_>,
) {
    boundary(&mut env, |env: &mut Env<'_>| {
        post_surface_created(env, &view, &surface, SurfaceKind::Settings)
    });
}

// SAFETY: This uniquely exports NativeEntry.deviceSurfaceChanged with the JNI
// (JNIEnv, jobject, View) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceSurfaceChanged")]
pub extern "system" fn surface_changed(mut env: EnvUnowned<'_>, _: JObject<'_>, view: JObject<'_>) {
    boundary(&mut env, |env: &mut Env<'_>| {
        post_for_view(env, &view, |env, global| {
            Ok(SurfaceCommand::Forward {
                view: global,
                input: SurfaceInput::Changed(Box::new(read_surroundings(env, &view)?)),
            })
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.deviceSurfaceDestroyed with the JNI
// (JNIEnv, jobject, View) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceSurfaceDestroyed")]
pub extern "system" fn surface_destroyed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    view: JObject<'_>,
) {
    boundary(&mut env, |env: &mut Env<'_>| {
        post_for_view(env, &view, |_env, global| {
            Ok(SurfaceCommand::Destroyed {
                view: global,
                pending: PendingDestroy::enter(),
            })
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.deviceViewDetached with the JNI
// (JNIEnv, jobject, View) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceViewDetached")]
pub extern "system" fn view_detached(mut env: EnvUnowned<'_>, _: JObject<'_>, view: JObject<'_>) {
    boundary(&mut env, |env: &mut Env<'_>| {
        post_for_view(env, &view, |_env, global| {
            Ok(SurfaceCommand::Detached(global))
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.deviceTouched with the JNI
// (JNIEnv, jobject, View, MotionEvent) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceTouched")]
pub extern "system" fn touched(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    view: JObject<'_>,
    event: JObject<'_>,
) {
    boundary(&mut env, |env: &mut Env<'_>| {
        if PENDING_DESTROYS.load(Ordering::Acquire) > 0 {
            return Ok(());
        }
        let motion = lavashell_aosp::motion_event_of(env, &event)
            .map_err(|error| EntryError::Process(SurfaceError::Motion(error)))?;
        let Some(motion) = motion else {
            return Ok(());
        };
        post_for_view(env, &view, |_env, global| {
            Ok(SurfaceCommand::Forward {
                view: global,
                input: SurfaceInput::Touched(motion),
            })
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.deviceBackPressed with the JNI
// (JNIEnv, jobject, View) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceBackPressed")]
pub extern "system" fn back_pressed(mut env: EnvUnowned<'_>, _: JObject<'_>, view: JObject<'_>) {
    boundary(&mut env, |env: &mut Env<'_>| {
        post_for_view(env, &view, |_env, global| {
            Ok(SurfaceCommand::Forward {
                view: global,
                input: SurfaceInput::BackPressed,
            })
        })
    });
}
