// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use lavashell_core::frame::FrameDemand;
use librehup_aap_control::VehicleDescription;
use librehup_aosp_host::{LOG_TAG, Priority, WorkerStopped, log_warning, worker_result, write_log};
use librehup_aosp_hosted_apps::PlatformWindows;
use librehup_aosp_screen::{BoundedThread, JoinOutcome, SystemLookChange, spawn_bounded};
use librehup_aosp_templated_app_host::{HostNotice, TemplatedAppsLink};
use librehup_aosppriv_hosted_activities::{
    DisplayActivityForegrounded, DisplayEmptied, FieldReport,
};
use librehup_cause_chain::CauseChain;
use librehup_hosted_apps::WindowTextField;
use librehup_hosted_windows::{FieldId, FieldRequest, WindowTouch};
use librehup_media_core::MediaAction;
use librehup_ndk_encoder::EncoderEvent;
use librehup_projection_api::{SessionId, UnlockKey, UnlockPromptState};
use librehup_screens_taskbar::ShownTrack;
use librehup_settings_core::{
    AppAccessPolicy, DeviceStatusChange, DisplaySettings, IntegrationsStatus,
};
use librehup_shell_model::{ActivityName, HostedApp, ProviderId, ShellWindow, WindowRequest};
use librehup_vehicle_data::VehicleDataSubscriber;
use librehup_vehicle_video::{RunInput, RunStart};

use crate::VehicleVideoError;
use crate::encoder_recovery::EncoderGeneration;
use crate::hosted_activities::ActivityHosting;
use crate::inbox::Inbox;
use crate::offered_windows::OfferedWindows;
use crate::run::Run;
use crate::session_files::KeptFiles;
use crate::templated_app_hosting::TemplatedAppsShown;
use crate::vehicle_services::Commander;
use crate::vehicle_windows::WindowFit;
use crate::video_encoding::OfferEncoders;
use crate::worker::WorkerMessage;

pub(crate) enum RunMessage {
    Input(RunInput),
    NowPlaying(Option<ShownTrack>),
    Offered(OfferedWindows),
    TemplatedApps(Box<TemplatedAppsShown>),
    TemplatedAppNotices(Vec<HostNotice>),
    WindowRequests(Vec<WindowRequest<ProviderId>>),
    WindowTouch {
        window: ShellWindow<HostedApp>,
        touch: WindowTouch,
    },
    Back(ShellWindow<HostedApp>),
    Fit(WindowFit),
    WindowFrameReady(ShellWindow<HostedApp>),
    DisplayEmptied(DisplayEmptied),
    DisplayActivityForegrounded(DisplayActivityForegrounded),
    DiscardParkedActivity(ActivityName),
    FieldShown(FieldReport),
    ProjectedField(WindowTextField),
    EditField {
        window: ShellWindow<HostedApp>,
        field: FieldId,
        request: FieldRequest,
    },
    Settings(DisplaySettings),
    Integrations(IntegrationsStatus),
    AppAccess(AppAccessPolicy),
    SessionLocked(bool),
    VehicleDescription(VehicleDescription),
    OpenProjectedApp(ProviderId),
    UnlockKey(UnlockKey),
    UnlockPrompt(UnlockPromptState),
    FallbackMediaKey(MediaAction),
    SystemLook(SystemLookChange),
    VehicleData,
    DeviceStatus(DeviceStatusChange),
    FrameDemand {
        generation: EncoderGeneration,
        demand: FrameDemand,
    },
    ScreenWakeAt(Option<Instant>),
    Encoded {
        generation: EncoderGeneration,
        event: EncoderEvent,
    },
    ScreenEnded,
    End,
}

#[derive(Clone, Default)]
pub(crate) struct FrameCounter(Arc<AtomicU64>);

impl FrameCounter {
    pub(crate) fn increment(&self) {
        let next = self.0.load(Ordering::Relaxed).saturating_add(1);
        self.0.store(next, Ordering::Relaxed);
    }

    pub(crate) fn add(&self, delta: u64) -> u64 {
        let next = self.0.load(Ordering::Relaxed).saturating_add(delta);
        self.0.store(next, Ordering::Relaxed);
        next
    }

    pub(crate) fn count(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

pub(crate) struct NormalRunContext {
    pub(crate) files: KeptFiles,
    pub(crate) app_access: AppAccessPolicy,
    pub(crate) session_locked: bool,
    pub(crate) vehicle_description: Option<VehicleDescription>,
    pub(crate) integrations: IntegrationsStatus,
    pub(crate) now_playing: Option<ShownTrack>,
    pub(crate) windows: Option<PlatformWindows>,
    pub(crate) activities: Option<ActivityHosting>,
    pub(crate) offered: OfferedWindows,
    pub(crate) templated_apps: Option<TemplatedAppsShown>,
    pub(crate) templated_app_link: Option<TemplatedAppsLink>,
}

pub(crate) enum RunMode {
    Normal(Box<NormalRunContext>),
    Safe,
}

pub(crate) struct RunContext {
    pub(crate) id: SessionId,
    pub(crate) commands: Commander,
    pub(crate) worker: Inbox<WorkerMessage>,
    pub(crate) vehicle_data: VehicleDataSubscriber,
    pub(crate) encoders: OfferEncoders,
    pub(crate) acks_received: FrameCounter,
    pub(crate) epoch: Instant,
    pub(crate) mode: RunMode,
}

pub(crate) struct RunEnd {
    pub(crate) failures: Vec<VehicleVideoError>,
}

pub(crate) const VIDEO_STOP_TIMEOUT: Duration = Duration::from_millis(500);

pub(crate) struct EncoderRun {
    messages: Inbox<RunMessage>,
    thread: Option<BoundedThread<()>>,
}

impl EncoderRun {
    pub(crate) fn start(start: RunStart, context: RunContext) -> Result<Self, VehicleVideoError> {
        let (messages, received) = Inbox::new();
        let encoded = messages.clone();
        let thread = spawn_bounded("vehicle-video", move || {
            run(start, context, &received, encoded);
        })
        .map_err(VehicleVideoError::Start)?;
        Ok(Self {
            messages,
            thread: Some(thread),
        })
    }

    pub(crate) fn post(&self, input: RunInput) {
        self.messages.post(RunMessage::Input(input));
    }

    pub(crate) fn show(&self, now_playing: Option<ShownTrack>) {
        self.messages.post(RunMessage::NowPlaying(now_playing));
    }

    pub(crate) fn offer_windows(&self, offered: OfferedWindows) {
        self.messages.post(RunMessage::Offered(offered));
    }

    pub(crate) fn show_templated_apps(&self, shown: TemplatedAppsShown) {
        self.messages
            .post(RunMessage::TemplatedApps(Box::new(shown)));
    }

    pub(crate) fn notify_templated_apps(&self, notices: Vec<HostNotice>) {
        self.messages.post(RunMessage::TemplatedAppNotices(notices));
    }

    pub(crate) fn request_windows(&self, requests: Vec<WindowRequest<ProviderId>>) {
        self.messages.post(RunMessage::WindowRequests(requests));
    }

    pub(crate) fn follow_system_look(&self, change: SystemLookChange) {
        self.messages.post(RunMessage::SystemLook(change));
    }

    pub(crate) fn follow_device_status(&self, change: DeviceStatusChange) {
        self.messages.post(RunMessage::DeviceStatus(change));
    }

    pub(crate) fn follow_integrations(&self, status: IntegrationsStatus) {
        self.messages.post(RunMessage::Integrations(status));
    }

    pub(crate) fn follow_app_access(&self, policy: AppAccessPolicy) {
        self.messages.post(RunMessage::AppAccess(policy));
    }

    pub(crate) fn follow_session_locked(&self, locked: bool) {
        self.messages.post(RunMessage::SessionLocked(locked));
    }

    pub(crate) fn follow_vehicle_description(&self, description: VehicleDescription) {
        self.messages
            .post(RunMessage::VehicleDescription(description));
    }

    pub(crate) fn request_open_projected_app(&self, app: ProviderId) {
        self.messages.post(RunMessage::OpenProjectedApp(app));
    }

    pub(crate) fn follow_unlock_key(&self, key: UnlockKey) {
        self.messages.post(RunMessage::UnlockKey(key));
    }

    pub(crate) fn follow_emptied_display(&self, emptied: DisplayEmptied) {
        self.messages.post(RunMessage::DisplayEmptied(emptied));
    }

    pub(crate) fn follow_foregrounded_activity(&self, foregrounded: DisplayActivityForegrounded) {
        self.messages
            .post(RunMessage::DisplayActivityForegrounded(foregrounded));
    }

    pub(crate) fn follow_field(&self, report: FieldReport) {
        self.messages.post(RunMessage::FieldShown(report));
    }

    pub(crate) fn follow_projected_field(&self, shown: WindowTextField) {
        self.messages.post(RunMessage::ProjectedField(shown));
    }

    pub(crate) fn begin_stop(mut self) -> VideoThread {
        self.messages.post(RunMessage::End);
        VideoThread(self.thread.take())
    }

    pub(crate) fn into_ended_thread(mut self) -> VideoThread {
        VideoThread(self.thread.take())
    }
}

impl Drop for EncoderRun {
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            self.messages.post(RunMessage::End);
            join_video_thread_quiet(Some(thread), VIDEO_STOP_TIMEOUT, ());
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum VideoStopOutcome {
    Finished,
    TimedOut,
}

pub(crate) struct VideoThread(Option<BoundedThread<()>>);

impl VideoThread {
    pub(crate) fn is_finished(&self) -> bool {
        self.0.as_ref().is_none_or(BoundedThread::is_finished)
    }

    pub(crate) fn join(mut self) {
        join_video_thread_quiet(self.0.take(), VIDEO_STOP_TIMEOUT, ());
    }

    pub(crate) fn join_or_reap_keeping<R: Send + 'static>(
        mut self,
        timeout: Duration,
        keep_alive: R,
    ) -> VideoStopOutcome {
        join_video_thread(self.0.take(), timeout, keep_alive)
    }
}

impl Drop for VideoThread {
    fn drop(&mut self) {
        join_video_thread_quiet(self.0.take(), VIDEO_STOP_TIMEOUT, ());
    }
}

#[derive(Debug)]
struct VehicleVideoThreadPanicked(Option<String>);

impl Display for VehicleVideoThreadPanicked {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Some(message) => write!(formatter, "the vehicle video thread panicked: {message}"),
            None => formatter.write_str("the vehicle video thread panicked"),
        }
    }
}

impl StdError for VehicleVideoThreadPanicked {}

#[derive(Debug)]
struct VehicleVideoStopTimedOut {
    timeout: Duration,
    active_reapers: usize,
}

impl Display for VehicleVideoStopTimedOut {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        if self.timeout.is_zero() {
            write!(
                formatter,
                "the vehicle video thread was still running at stop handoff (active reapers: {})",
                self.active_reapers
            )
        } else {
            write!(
                formatter,
                "the vehicle video thread did not exit within {} ms (active reapers: {})",
                self.timeout.as_millis(),
                self.active_reapers
            )
        }
    }
}

impl StdError for VehicleVideoStopTimedOut {}

fn join_video_thread_quiet<R: Send + 'static>(
    thread: Option<BoundedThread<()>>,
    timeout: Duration,
    keep_alive: R,
) {
    match join_video_thread(thread, timeout, keep_alive) {
        VideoStopOutcome::Finished | VideoStopOutcome::TimedOut => {}
    }
}

fn join_video_thread<R: Send + 'static>(
    thread: Option<BoundedThread<()>>,
    timeout: Duration,
    keep_alive: R,
) -> VideoStopOutcome {
    let Some(thread) = thread else {
        drop(keep_alive);
        return VideoStopOutcome::Finished;
    };
    let outcome = thread.join_or_reap(timeout, "video-reaper", move |result| {
        if let Err(message) = result {
            log_warning(
                "the reaped vehicle video thread did not stop cleanly",
                &VehicleVideoThreadPanicked(message),
            );
        }
        drop(keep_alive);
    });
    match outcome {
        JoinOutcome::Joined(()) => VideoStopOutcome::Finished,
        JoinOutcome::Panicked(message) => {
            log_warning(
                "the vehicle video thread did not stop cleanly",
                &VehicleVideoThreadPanicked(message),
            );
            VideoStopOutcome::Finished
        }
        JoinOutcome::ReapedInBackground { active_reapers } => {
            log_warning(
                "the vehicle video thread is blocked; reaping in background",
                &VehicleVideoStopTimedOut {
                    timeout,
                    active_reapers,
                },
            );
            VideoStopOutcome::TimedOut
        }
        JoinOutcome::ReaperLimitReached { active_reapers } => {
            log_warning(
                "the vehicle video thread is blocked and background reaper limit was reached",
                &VehicleVideoStopTimedOut {
                    timeout,
                    active_reapers,
                },
            );
            VideoStopOutcome::TimedOut
        }
        JoinOutcome::ReaperStartFailed(error) => {
            log_warning(
                "the vehicle video thread is blocked and its cleanup thread failed to start",
                &error,
            );
            VideoStopOutcome::TimedOut
        }
    }
}

fn run(
    start: RunStart,
    context: RunContext,
    received: &Receiver<RunMessage>,
    encoded: Inbox<RunMessage>,
) {
    let (id, worker, ended_run) = (context.id, context.worker.clone(), start.run);
    let ended = worker_result(|| match Run::start(start, context, encoded) {
        Ok(Some(run)) => run.drive(received),
        Ok(None) => RunEnd {
            failures: Vec::new(),
        },
        Err(error) => {
            let text = format!(
                "session {} run {} failed to start video run: {}",
                id.as_u64(),
                ended_run.as_u64(),
                CauseChain(&error)
            );
            if let Err(log_error) = write_log(Priority::Warning, LOG_TAG, &text) {
                log_warning("cannot write video run start failure log", &log_error);
            }
            RunEnd {
                failures: vec![error],
            }
        }
    });
    let failures = ended.map_or_else(
        |WorkerStopped| vec![VehicleVideoError::Stopped],
        |ended| ended.failures,
    );
    worker.post(WorkerMessage::VehicleRunEnded {
        id,
        run: ended_run,
        failures,
    });
}
