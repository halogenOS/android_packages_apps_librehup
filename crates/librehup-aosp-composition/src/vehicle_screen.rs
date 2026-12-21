// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use lavashell_aosp::HostLink;
use lavashell_core::prelude::{NumberError, Size, StreamImage, Ui, View};
use lavashell_runtime::{App, view_messages};
use librehup_aap_control::VehicleDescription;
use librehup_aosp_host::{LOG_TAG, Priority, log_warning, write_log};
use librehup_aosp_screen::{
    ClockReading, ContextFacts, MessagesHandoff, ScreenName, local_clock, run_in_window,
};
use librehup_aosp_templated_app_host::HostNotice;
use librehup_card_surfaces::{HostedWindowContents, ShownWindows};
use librehup_hosted_windows::{ShownField, TouchPhase, WindowTouch};
use librehup_projection_api::{SessionId, ShellKey, UnlockKey};
use librehup_screens_taskbar::ShownTrack;
use librehup_screens_theme::VehicleLook;
use librehup_screens_vehicle::{HostedWindowFrames, Projection, VehicleCalls};
use librehup_settings_core::{
    AppAccessPolicy, DeviceStatus, IntegrationsStatus, LayoutError, Settings, SettingsWatch,
    ThemedIconsReport,
};
use librehup_shell_model::{ActivityName, HostedApp, ProviderId, ShellWindow, WindowRequest};
use librehup_templated_apps::TemplatedAppId;
use librehup_vehicle_data::{VehicleDataSubscriber, VehicleDataWatch};

use crate::encoder_run::{FrameCounter, RunMessage};
use crate::file_keeper::Kept;
use crate::hosted_activities::ActivityHosting;
use crate::inbox::Inbox;
use crate::safe_mode_screen::SafeModeCounter;
use crate::session_files::KeptFiles;
use crate::session_keys::fallback_media_action;
use crate::templated_app_hosting::TemplatedAppsOnScreen;
use crate::vehicle_frame_timing::{RedrawTrigger, ScreenTimerSchedule, TimerTick, WakeReport};
use crate::vehicle_view::{AppSources, SettingsStart, VehicleView};
use crate::vehicle_windows::{ListedWindows, WindowFit};
use crate::words::Words;
use crate::worker::{TemplatedAppMessage, WorkerMessage};
use crate::{VehicleScreenFailure, VehicleVideoError};

pub(crate) enum VehicleChange {
    Video(Projection),
    NowPlaying(Option<ShownTrack>),
    Key(ShellKey),
    Look(Box<VehicleLook>),
    DeviceStatus(DeviceStatus),
    ThemedIcons(ThemedIconsReport),
    Integrations(IntegrationsStatus),
    AppAccess(AppAccessPolicy),
    SessionLocked(bool),
    VehicleDescription(VehicleDescription),
    OpenProjectedApp(ProviderId),
    UnlockKey(UnlockKey),
    Offered(ListedWindows),
    WindowRequests(Vec<WindowRequest<ProviderId>>),
    WindowFrame {
        window: ShellWindow<HostedApp>,
        frame: Option<StreamImage>,
    },
    ActivityEnded(ActivityName),
    ActivityForegrounded {
        activity: ActivityName,
        top_package: String,
    },
    TemplatedApps(Box<TemplatedAppsOnScreen>),
    TemplatedAppMapFrame {
        app: TemplatedAppId,
        frame: Option<StreamImage>,
    },
    TemplatedAppNotice(HostNotice),
    TextField {
        window: ShellWindow<HostedApp>,
        field: Option<ShownField>,
    },
    AdvanceTimers,
    Redraw,
}

impl VehicleChange {
    const fn kind(&self) -> &'static str {
        match self {
            Self::Video(_) => "the change of the video",
            Self::NowPlaying(_) => "the change of the playing track",
            Self::Key(_) => "a key",
            Self::Look(_) => "the change of the look",
            Self::DeviceStatus(_) => "the change of the device status",
            Self::ThemedIcons(_) => "the change of the themed icons",
            Self::Integrations(_) => "the change of the integrations",
            Self::AppAccess(_) => "the change of the app access",
            Self::SessionLocked(_) => "the change of the session lock",
            Self::VehicleDescription(_) => "the vehicle description",
            Self::OpenProjectedApp(_) => "opening a projected app",
            Self::UnlockKey(_) => "an unlock key",
            Self::Offered(_) => "the offered windows",
            Self::WindowRequests(_) => "the window requests",
            Self::WindowFrame { .. } => "a frame of a hosted window",
            Self::ActivityEnded(_) => "the end of a hosted activity",
            Self::ActivityForegrounded { .. } => "a hosted activity coming to the front",
            Self::TemplatedApps(_) => "the change of the templated apps",
            Self::TemplatedAppMapFrame { .. } => "a frame of a templated app map",
            Self::TemplatedAppNotice(_) => "a notice of a templated app",
            Self::TextField { .. } => "the change of a text field",
            Self::AdvanceTimers => "advancing the timers",
            Self::Redraw => "a redraw",
        }
    }
}

#[derive(Clone, Copy)]
struct StageClock {
    id: SessionId,
    frame: Duration,
}

impl StageClock {
    fn time<T>(self, stage: &'static str, run: impl FnOnce() -> T) -> T {
        let started = Instant::now();
        let ran = run();
        let took = started.elapsed();
        if took > self.frame {
            let message = format!(
                "the vehicle screen of session {} spent {took:?} on {stage}, longer than one frame \
                 ({:?})",
                self.id.as_u64(),
                self.frame,
            );
            if let Err(error) = write_log(Priority::Warning, LOG_TAG, &message) {
                log_warning("cannot write the slow stage of the vehicle screen", &error);
            }
        }
        ran
    }
}

pub(crate) const VEHICLE_SCREEN: ScreenName = ScreenName::new("vehicle-screen");

struct VehicleDataPublished;

pub(crate) struct VehicleScreenStart {
    pub(crate) id: SessionId,
    pub(crate) projection: Projection,
    pub(crate) settings: Settings,
    pub(crate) files: KeptFiles,
    pub(crate) app_access: AppAccessPolicy,
    pub(crate) session_locked: bool,
    pub(crate) vehicle_description: Option<VehicleDescription>,
    pub(crate) themed_icons: ThemedIconsReport,
    pub(crate) integrations: IntegrationsStatus,
    pub(crate) vehicle_data: VehicleDataSubscriber,
    pub(crate) clock: ClockReading,
    pub(crate) offered: Option<ListedWindows>,
    pub(crate) activities: Option<ActivityHosting>,
    pub(crate) templated_apps: Option<TemplatedAppsOnScreen>,
    pub(crate) now_playing: Option<ShownTrack>,
    pub(crate) facts: ContextFacts,
    pub(crate) look: VehicleLook,
    pub(crate) worker: Inbox<WorkerMessage>,
    pub(crate) events: Inbox<RunMessage>,
    pub(crate) view_frames_drawn: FrameCounter,
    pub(crate) frame_interval: Duration,
}

pub(crate) struct SafeModeScreenStart {
    pub(crate) id: SessionId,
    pub(crate) worker: Inbox<WorkerMessage>,
    pub(crate) events: Inbox<RunMessage>,
    pub(crate) view_frames_drawn: FrameCounter,
    pub(crate) words: &'static Words,
}

pub(crate) fn run_safe_mode_screen(
    link: HostLink,
    start: SafeModeScreenStart,
    handoff: MessagesHandoff<VehicleChange>,
) -> Result<(), VehicleVideoError> {
    let events = start.events.clone();
    let ran = show_safe_mode(link, start, handoff);
    events.post(RunMessage::ScreenEnded);
    ran
}

fn show_safe_mode(
    link: HostLink,
    start: SafeModeScreenStart,
    handoff: MessagesHandoff<VehicleChange>,
) -> Result<(), VehicleVideoError> {
    let SafeModeScreenStart {
        id,
        worker,
        view_frames_drawn,
        words,
        ..
    } = start;
    let counter = SafeModeCounter::new(words);
    let redraw = RedrawTrigger::new();
    let redraw_on_compose = redraw.clone();
    let compose = move |ui: &mut Ui| {
        counter.compose(ui, &redraw_on_compose);
    };
    let failures = ScreenFailures { id, worker };
    let app = handoff
        .hand(App::new(), move |change| {
            if matches!(change, VehicleChange::Redraw) {
                redraw.request();
            }
        })
        .view_observer(move |_, _, _, _| {
            view_frames_drawn.increment();
        })
        .failure_observer(move |_, failure| {
            failures.report(VehicleScreenFailure::Part(failure));
        });
    run_in_window(
        link,
        VEHICLE_SCREEN,
        "vehicle screen (safe mode)",
        app,
        compose,
    )
    .map_err(VehicleVideoError::Run)
}

pub(crate) fn run_vehicle_screen(
    link: HostLink,
    start: VehicleScreenStart,
    handoff: MessagesHandoff<VehicleChange>,
) -> Result<(), VehicleVideoError> {
    let events = start.events.clone();
    let ran = show(link, start, handoff);
    events.post(RunMessage::ScreenEnded);
    ran
}

fn show(
    link: HostLink,
    start: VehicleScreenStart,
    handoff: MessagesHandoff<VehicleChange>,
) -> Result<(), VehicleVideoError> {
    let VehicleScreenStart {
        id,
        projection,
        settings,
        files,
        app_access,
        session_locked,
        vehicle_description,
        themed_icons,
        integrations,
        vehicle_data,
        clock,
        offered,
        activities,
        templated_apps,
        now_playing,
        facts,
        look,
        worker,
        events,
        view_frames_drawn,
        frame_interval,
    } = start;
    let stages = StageClock {
        id,
        frame: frame_interval,
    };
    let settings_file = files.settings;
    let vehicle = VehicleView::new(
        projection,
        SettingsStart {
            settings,
            themed_icons,
            integrations,
            on_refused: Box::new(report_refusal(id, &worker)),
            on_integration: Box::new(worker.poster(WorkerMessage::Integration)),
        },
        AppSources {
            vehicle_data: vehicle_data.clone(),
            cards_on_home: files.cards_on_home,
            home_apps: files.home_apps,
            activities: (activities.as_ref()).map_or_else(Vec::new, ActivityHosting::launchable),
        },
        clock.time_of_day,
        &facts,
        look,
        vehicle_calls(id, &worker, &events),
    )?;
    let settings_watch = keep_settings(&vehicle, settings_file, &events);
    let (redraw, compose) = build_compose(vehicle.composition(), stages);
    let configured = facts.configure(App::new(), &vehicle.theme());
    let mut shown_templated_apps = ShownTemplatedAppsReport::new(id, worker.clone());
    let failures = ScreenFailures { id, worker };
    let mut fit = FitReport {
        frames: vehicle.hosted_window_frames(),
        reported: None,
        events: events.clone(),
        failures: failures.clone(),
    };
    let part_failures = failures.clone();
    let mut first = ShownVehicle::new(vehicle, clock.until_next_minute, redraw, events, failures);
    first.apply_initial(
        offered,
        templated_apps,
        now_playing,
        app_access,
        session_locked,
        vehicle_description,
    );
    first.sync_timer_deadline(true);
    let shown = Rc::new(RefCell::new(first));
    let applying = Rc::clone(&shown);
    let mut app = handoff.hand(configured, move |change| {
        let kind = change.kind();
        stages.time(kind, || applying.borrow_mut().apply(change));
    });
    let vehicle_data_watch = follow_vehicle_data(&mut app, &shown, &vehicle_data);
    let shown_apps = shown.borrow().vehicle.shown_templated_apps();
    let app = app
        .view_observer(move |_, _, _, drawn| {
            view_frames_drawn.increment();
            stages.time("following a drawn frame", || {
                let mut shown = shown.borrow_mut();
                shown.follow_drawn(drawn, &mut fit);
                shown_apps.with(|apps| shown_templated_apps.report(apps));
                shown.sync_timer_deadline(false);
            });
        })
        .failure_observer(move |_, failure| {
            part_failures.report(VehicleScreenFailure::Part(failure));
        });
    let ran = run_in_window(link, VEHICLE_SCREEN, "vehicle screen", app, compose);
    drop((vehicle_data_watch, settings_watch));
    ran.map_err(VehicleVideoError::Run)
}

impl ShownVehicle {
    fn new(
        vehicle: VehicleView,
        until_next_minute: Duration,
        redraw: RedrawTrigger,
        events: Inbox<RunMessage>,
        failures: ScreenFailures,
    ) -> Self {
        Self {
            vehicle,
            contents: HostedWindowContents::default(),
            offered: Vec::new(),
            opened: Vec::new(),
            timers: ScreenTimerSchedule::new(Instant::now(), until_next_minute),
            redraw,
            events,
            failures,
        }
    }
}

fn build_compose(
    mut vehicle_compose: impl FnMut(&mut Ui),
    stages: StageClock,
) -> (RedrawTrigger, impl FnMut(&mut Ui)) {
    let redraw = RedrawTrigger::new();
    let redraw_on_compose = redraw.clone();
    let compose = move |ui: &mut Ui| {
        redraw_on_compose.track();
        stages.time("composing", || vehicle_compose(ui));
    };
    (redraw, compose)
}

fn follow_vehicle_data(
    app: &mut App,
    shown: &Rc<RefCell<ShownVehicle>>,
    vehicle_data: &VehicleDataSubscriber,
) -> VehicleDataWatch {
    let wake_pending = Arc::new(AtomicBool::new(false));
    let (following, pending) = (Rc::clone(shown), Arc::clone(&wake_pending));
    let published = app.on_message(move |VehicleDataPublished| {
        pending.store(false, Ordering::Release);
        following.borrow().vehicle.follow_sources();
    });
    let watch = vehicle_data.on_publish(move || {
        if !wake_pending.swap(true, Ordering::AcqRel) {
            match published.send(VehicleDataPublished) {
                Ok(()) | Err(view_messages::Error::SendMessage(_)) => {}
            }
        }
    });
    shown.borrow().vehicle.follow_sources();
    watch
}

#[derive(Clone)]
struct ScreenFailures {
    id: SessionId,
    worker: Inbox<WorkerMessage>,
}

impl ScreenFailures {
    fn report(&self, failure: VehicleScreenFailure) {
        self.worker.post(WorkerMessage::VehicleScreenFailed {
            id: self.id,
            failure,
        });
    }
}

struct ShownVehicle {
    vehicle: VehicleView,
    contents: HostedWindowContents,
    offered: Vec<(ShellWindow<HostedApp>, Option<Size>)>,
    opened: Vec<ShellWindow<HostedApp>>,
    timers: ScreenTimerSchedule,
    redraw: RedrawTrigger,
    events: Inbox<RunMessage>,
    failures: ScreenFailures,
}

impl ShownVehicle {
    fn apply_initial(
        &mut self,
        offered: Option<ListedWindows>,
        templated_apps: Option<TemplatedAppsOnScreen>,
        now_playing: Option<ShownTrack>,
        app_access: AppAccessPolicy,
        session_locked: bool,
        vehicle_description: Option<VehicleDescription>,
    ) {
        if let Some(offered) = offered {
            self.apply(VehicleChange::Offered(offered));
        }
        if let Some(templated_apps) = templated_apps {
            self.apply(VehicleChange::TemplatedApps(Box::new(templated_apps)));
        }
        if let Some(description) = vehicle_description {
            self.apply(VehicleChange::VehicleDescription(description));
        }
        self.apply(VehicleChange::NowPlaying(now_playing));
        self.apply(VehicleChange::AppAccess(app_access));
        self.apply(VehicleChange::SessionLocked(session_locked));
    }

    fn apply(&mut self, change: VehicleChange) {
        let mut force_timer_report = false;
        match change {
            VehicleChange::Video(projection) => self.vehicle.set_projection(projection),
            VehicleChange::NowPlaying(now_playing) => self.vehicle.set_now_playing(now_playing),
            VehicleChange::Key(key) => self.vehicle.press_key(key),
            VehicleChange::Look(look) => self.vehicle.set_look(*look),
            VehicleChange::DeviceStatus(device) => self.vehicle.set_device_status(device),
            VehicleChange::ThemedIcons(report) => self.vehicle.set_themed_icons(report),
            VehicleChange::Integrations(status) => self.vehicle.set_integrations(status),
            VehicleChange::AppAccess(policy) => self.vehicle.set_app_access(policy),
            VehicleChange::SessionLocked(locked) => self.vehicle.set_session_locked(locked),
            VehicleChange::VehicleDescription(description) => {
                self.vehicle.set_vehicle_description(&description);
            }
            VehicleChange::OpenProjectedApp(provider) => {
                self.vehicle.open_projected_app(provider);
            }
            VehicleChange::UnlockKey(key) => {
                self.advance_timers(Instant::now());
                if !self.vehicle.is_session_locked() && !self.vehicle.press_unlock_key(key) {
                    self.events
                        .post(RunMessage::FallbackMediaKey(fallback_media_action(key)));
                }
            }
            VehicleChange::Offered(ListedWindows {
                shell,
                homes,
                windows,
                apps,
            }) => {
                self.offered = windows;
                self.show_contents();
                self.vehicle.set_shell(shell);
                self.vehicle.set_projected_apps(apps);
                self.vehicle.set_offered_homes(homes);
            }
            VehicleChange::WindowRequests(requests) => {
                for refused in self.vehicle.apply_window_requests(requests) {
                    self.failures
                        .report(VehicleScreenFailure::WindowRequest(refused));
                }
            }
            VehicleChange::WindowFrame { window, frame } => {
                self.contents.show_frame(&window, frame);
            }
            VehicleChange::TextField { window, field } => {
                self.vehicle.set_text_field(window, field);
            }
            VehicleChange::ActivityEnded(activity) => {
                if let Err(refused) = self.vehicle.end_activity(activity) {
                    self.failures
                        .report(VehicleScreenFailure::WindowRequest(refused));
                }
            }
            VehicleChange::ActivityForegrounded {
                activity,
                top_package,
            } => {
                self.vehicle.activity_foregrounded(activity, &top_package);
            }
            VehicleChange::TemplatedApps(on_screen) => {
                let TemplatedAppsOnScreen { catalog, images } = *on_screen;
                self.vehicle.set_templated_apps(catalog, images);
            }
            VehicleChange::TemplatedAppMapFrame { app, frame } => {
                self.vehicle.set_templated_app_map_frame(app, frame);
            }
            VehicleChange::TemplatedAppNotice(HostNotice::OpenApp(app)) => {
                self.vehicle.open_templated_app(app);
            }
            VehicleChange::TemplatedAppNotice(HostNotice::EndApp(app)) => {
                if let Err(refused) = self.vehicle.end_templated_app(app) {
                    self.failures
                        .report(VehicleScreenFailure::WindowRequest(refused));
                }
            }
            VehicleChange::AdvanceTimers => {
                self.advance_timers(Instant::now());
                force_timer_report = true;
            }
            VehicleChange::Redraw => self.redraw.request(),
        }
        self.sync_timer_deadline(force_timer_report);
    }

    fn advance_timers(&mut self, now: Instant) {
        let TimerTick {
            passed,
            clock_update,
        } = self.timers.advance(now, || {
            local_clock().map(|clock| (clock.time_of_day, clock.until_next_minute))
        });
        match clock_update {
            Some(Ok(time)) => self.vehicle.set_time(time),
            Some(Err(error)) => self.failures.report(VehicleScreenFailure::Clock(error)),
            None => {}
        }
        if !passed.is_zero() {
            self.vehicle.advance(passed);
        }
    }

    fn sync_timer_deadline(&mut self, force_report: bool) {
        if let WakeReport::Update(deadline) = self
            .timers
            .next_report(self.vehicle.next_advance(), force_report)
        {
            self.events.post(RunMessage::ScreenWakeAt(deadline));
        }
    }

    fn show_opened(&mut self, opened: Vec<ShellWindow<HostedApp>>) {
        self.opened = opened;
        self.show_contents();
    }

    fn follow_drawn(&mut self, drawn: &View, fit: &mut FitReport) {
        self.vehicle.follow_cards();
        self.vehicle.follow_home();
        if let Err(error) = self.vehicle.follow_keyboard() {
            self.failures
                .report(VehicleScreenFailure::KeyboardRoom(error));
        }
        if let Some(opened) = fit.report(drawn) {
            self.show_opened(opened);
        }
    }

    fn show_contents(&mut self) {
        let opened = self.opened.iter().map(|window| (window.clone(), None));
        let windows = self.offered.iter().cloned().chain(opened);
        let (events, failures) = (self.events.clone(), self.failures.clone());
        let press = self.vehicle.presser();
        let on_touch = move |window: &ShellWindow<HostedApp>, touch: WindowTouch| {
            if matches!(touch.phase, TouchPhase::Down)
                && let Err(refused) = press(window)
            {
                failures.report(VehicleScreenFailure::WindowRequest(refused));
            }
            let window = window.clone();
            events.post(RunMessage::WindowTouch { window, touch });
        };
        let ShownWindows { cards, windows } = self.contents.show(windows, on_touch);
        self.vehicle.show_contents(cards, windows);
    }
}

struct FitReport {
    frames: HostedWindowFrames,
    reported: Option<Result<WindowFit, NumberError>>,
    events: Inbox<RunMessage>,
    failures: ScreenFailures,
}

impl FitReport {
    fn report(&mut self, drawn: &View) -> Option<Vec<ShellWindow<HostedApp>>> {
        let fit = (self.frames.frames_in(drawn)).map(|frames| WindowFit {
            frames,
            density_dpi: self.frames.density_dpi(),
        });
        if self.reported.as_ref() == Some(&fit) {
            return None;
        }
        let opened = match &fit {
            Ok(placed) => {
                let opened = opened_by_screen(placed);
                let earlier = (self.reported.as_ref()).and_then(|reported| reported.as_ref().ok());
                self.events.post(RunMessage::Fit(placed.clone()));
                earlier
                    .is_none_or(|earlier| opened_by_screen(earlier) != opened)
                    .then_some(opened)
            }
            Err(error) => {
                self.failures
                    .report(VehicleScreenFailure::WindowFrames(*error));
                None
            }
        };
        self.reported = Some(fit);
        opened
    }
}

fn report_refusal(id: SessionId, worker: &Inbox<WorkerMessage>) -> impl Fn(LayoutError) + 'static {
    let worker = worker.clone();
    move |refusal| {
        worker.post(WorkerMessage::VehicleScreenFailed {
            id,
            failure: VehicleScreenFailure::SettingsRefused(refusal),
        });
    }
}

struct ShownTemplatedAppsReport {
    id: SessionId,
    reported: BTreeSet<TemplatedAppId>,
    worker: Inbox<WorkerMessage>,
}

impl ShownTemplatedAppsReport {
    const fn new(id: SessionId, worker: Inbox<WorkerMessage>) -> Self {
        Self {
            id,
            reported: BTreeSet::new(),
            worker,
        }
    }

    fn report(&mut self, shown: &BTreeSet<TemplatedAppId>) {
        if *shown != self.reported {
            self.reported.clone_from(shown);
            let id = self.id;
            let shown = TemplatedAppMessage::Shown {
                id,
                apps: shown.clone(),
            };
            self.worker.post(WorkerMessage::TemplatedApps(shown));
        }
    }
}

fn keep_settings(
    vehicle: &VehicleView,
    kept: Kept<Settings>,
    events: &Inbox<RunMessage>,
) -> SettingsWatch {
    let events = events.clone();
    vehicle.settings_source().watch(move |settings| {
        kept.keep(settings);
        events.post(RunMessage::Settings(settings.display().clone()));
    })
}

fn vehicle_calls(
    id: SessionId,
    worker: &Inbox<WorkerMessage>,
    events: &Inbox<RunMessage>,
) -> VehicleCalls {
    let [taps, now_playing_opened, projected_opened] = [(); 3].map(|()| worker.clone());
    let [templated_app_used, templated_app_opened] = [(); 2].map(|()| worker.clone());
    let (backs, field_requests, unlock_prompts, discard_parked) = (
        events.clone(),
        events.clone(),
        events.clone(),
        events.clone(),
    );
    VehicleCalls {
        on_transport: Box::new(move |action| {
            taps.post(WorkerMessage::ControlShownMedia(action));
        }),
        on_back: Box::new(move |window| backs.post(RunMessage::Back(window))),
        on_open_now_playing: Box::new(move || {
            now_playing_opened.post(WorkerMessage::OpenNowPlaying(id));
        }),
        on_open_projected_app: Box::new(move |app| {
            projected_opened.post(WorkerMessage::OpenProjectedApp { id, app });
        }),
        on_templated_app: Box::new(move |app, interaction| {
            let used = TemplatedAppMessage::Interaction {
                id,
                app,
                interaction,
            };
            templated_app_used.post(WorkerMessage::TemplatedApps(used));
        }),
        on_open_templated_app: Box::new(move |app| {
            templated_app_opened.post(WorkerMessage::TemplatedApps(TemplatedAppMessage::Open {
                id,
                app,
            }));
        }),
        on_field_request: Box::new(move |window, field, request| {
            field_requests.post(RunMessage::EditField {
                window,
                field,
                request,
            });
        }),
        on_settings_refused: Box::new(report_refusal(id, worker)),
        on_unlock_prompt: Box::new(move |state| {
            unlock_prompts.post(RunMessage::UnlockPrompt(state));
        }),
        on_discard_parked_activity: Box::new(move |activity| {
            discard_parked.post(RunMessage::DiscardParkedActivity(activity));
        }),
    }
}

fn opened_by_screen(fit: &WindowFit) -> Vec<ShellWindow<HostedApp>> {
    (fit.frames.iter())
        .map(|frame| &frame.window)
        .filter(|window| {
            matches!(
                window,
                ShellWindow::Page { .. } | ShellWindow::Home(HostedApp::Activity(_))
            )
        })
        .cloned()
        .collect()
}
