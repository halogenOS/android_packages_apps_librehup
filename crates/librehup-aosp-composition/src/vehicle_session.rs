// SPDX-License-Identifier: GPL-3.0-only
use std::time::{Duration, Instant};

use librehup_aap_control::VehicleDescription;
use librehup_aap_driver::DriverEvent;
use librehup_aap_media::{VideoEvent, Writability};
use librehup_aosp_host::{LOG_TAG, Priority, log_warning, write_log};
use librehup_aosp_hosted_apps::PlatformWindows;
use librehup_aosp_screen::SystemLookChange;
use librehup_aosp_templated_app_host::{HostNotice, TemplatedAppsLink};
use librehup_aosppriv_hosted_activities::{
    DisplayActivityForegrounded, DisplayEmptied, FieldReport,
};
use librehup_hosted_apps::{AppBinder, HostedApps, WindowTextField};
use librehup_projection_api::{ProjectionMode, SessionId, UnlockKey};
use librehup_screens_taskbar::ShownTrack;
use librehup_settings_core::{AppAccessPolicy, DeviceStatusChange, IntegrationsStatus};
use librehup_shell_model::{ProviderId, WindowRequest};
use librehup_vehicle_data::VehicleDataSubscriber;
use librehup_vehicle_video::{RunChange, RunId, RunInput, RunPlanner, RunStart, VehicleDisplay};

use crate::VehicleVideoError;
use crate::app_identities::AppIdentities;
use crate::encoder_run::{
    EncoderRun, FrameCounter, NormalRunContext, RunContext, RunMode, VIDEO_STOP_TIMEOUT,
    VideoStopOutcome, VideoThread,
};
use crate::hosted_activities::ActivityHosting;
use crate::inbox::Inbox;
use crate::offered_windows::OfferedWindows;
use crate::session_files::{KeptFiles, SessionFiles};
use crate::templated_app_hosting::{TemplatedAppsChange, TemplatedAppsShown};
use crate::vehicle_services::Commander;
use crate::video_encoding::OfferEncoders;
use crate::worker::WorkerMessage;

struct PendingStart {
    start: RunStart,
    window_requests: Vec<WindowRequest<ProviderId>>,
    text_fields: Vec<WindowTextField>,
    templated_app_notices: Vec<HostNotice>,
}

impl PendingStart {
    const fn new(start: RunStart) -> Self {
        Self {
            start,
            window_requests: Vec::new(),
            text_fields: Vec::new(),
            templated_app_notices: Vec::new(),
        }
    }
}

enum RunSlot {
    Idle,
    Running {
        id: RunId,
        run: EncoderRun,
    },
    Stopping {
        id: RunId,
        thread: VideoThread,
        deadline: Instant,
        pending_start: Option<Box<PendingStart>>,
    },
}

pub(crate) struct RetiringRun {
    id: SessionId,
    run: RunId,
    deadline: Instant,
    thread: Option<VideoThread>,
    files: Option<SessionFiles>,
}

impl RetiringRun {
    pub(crate) fn matches(&self, id: SessionId, run: RunId) -> bool {
        self.id == id && self.run == run
    }

    pub(crate) const fn deadline(&self) -> Instant {
        self.deadline
    }

    pub(crate) fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(VideoThread::is_finished)
    }

    pub(crate) fn finish(mut self) {
        self.finish_within(VIDEO_STOP_TIMEOUT);
    }

    pub(crate) fn finish_timed_out(mut self) {
        self.finish_within(Duration::ZERO);
    }

    fn finish_within(&mut self, timeout: Duration) {
        let files = self.files.take();
        if let Some(thread) = self.thread.take() {
            match thread.join_or_reap_keeping(timeout, files) {
                VideoStopOutcome::Finished | VideoStopOutcome::TimedOut => {}
            }
        } else {
            drop(files);
        }
    }
}

impl Drop for RetiringRun {
    fn drop(&mut self) {
        self.finish_within(VIDEO_STOP_TIMEOUT);
    }
}

pub(crate) struct VehicleSession {
    id: SessionId,
    mode: ProjectionMode,
    commands: Commander,
    worker: Inbox<WorkerMessage>,
    epoch: Instant,
    integrations: IntegrationsStatus,
    app_access: AppAccessPolicy,
    session_locked: bool,
    vehicle_description: Option<VehicleDescription>,
    windows: Option<PlatformWindows>,
    activities: Option<ActivityHosting>,
    offered: OfferedWindows,
    templated_apps: Option<TemplatedAppsShown>,
    templated_app_link: Option<TemplatedAppsLink>,
    vehicle_data: VehicleDataSubscriber,
    encoders: OfferEncoders,
    planner: RunPlanner,
    run: RunSlot,
    last_writability: Option<Writability>,
    credit_exhausted_logged: bool,
    acks_received: FrameCounter,
    ack_events_logged: u32,
    files: Option<SessionFiles>,
}

impl VehicleSession {
    pub(crate) fn new(
        id: SessionId,
        mode: ProjectionMode,
        commands: Commander,
        worker: Inbox<WorkerMessage>,
        vehicle_data: VehicleDataSubscriber,
        encoders: OfferEncoders,
    ) -> Self {
        Self {
            id,
            mode,
            commands,
            worker,
            epoch: Instant::now(),
            integrations: IntegrationsStatus::default(),
            app_access: AppAccessPolicy::default(),
            session_locked: false,
            vehicle_description: None,
            windows: None,
            activities: None,
            offered: OfferedWindows::default(),
            templated_apps: None,
            templated_app_link: None,
            vehicle_data,
            encoders,
            planner: RunPlanner::new(),
            run: RunSlot::Idle,
            last_writability: None,
            credit_exhausted_logged: false,
            acks_received: FrameCounter::default(),
            ack_events_logged: 0,
            files: None,
        }
    }

    pub(crate) fn host_windows(&mut self, windows: PlatformWindows) {
        self.windows = Some(windows);
    }

    pub(crate) fn host_activities(&mut self, hosting: ActivityHosting) {
        self.activities = Some(hosting);
    }

    pub(crate) fn vehicle_data(&self) -> VehicleDataSubscriber {
        self.vehicle_data.clone()
    }

    pub(crate) fn host_templated_apps(&mut self, link: TemplatedAppsLink) {
        self.templated_app_link = Some(link);
    }

    pub(crate) fn follow_templated_apps(&mut self, change: TemplatedAppsChange) {
        let TemplatedAppsChange { shown, notices } = change;
        let changed = self.templated_apps.as_ref() != Some(&shown);
        match &mut self.run {
            RunSlot::Running { run, .. } => {
                if changed {
                    run.show_templated_apps(shown.clone());
                }
                if !notices.is_empty() {
                    run.notify_templated_apps(notices);
                }
            }
            RunSlot::Stopping {
                pending_start: Some(pending),
                ..
            } => {
                pending.templated_app_notices.extend(notices);
            }
            RunSlot::Idle
            | RunSlot::Stopping {
                pending_start: None,
                ..
            } => drop(notices),
        }
        self.templated_apps = Some(shown);
    }

    pub(crate) fn follow_hosted<B: AppBinder>(
        &mut self,
        apps: &HostedApps<B>,
        identities: &AppIdentities,
        requests: Vec<WindowRequest<ProviderId>>,
        text_fields: Vec<WindowTextField>,
    ) {
        let earlier = self.offered.clone();
        self.offered.follow(apps, identities);
        match &mut self.run {
            RunSlot::Running { run, .. } => {
                if self.offered != earlier {
                    run.offer_windows(self.offered.clone());
                }
                if !requests.is_empty() {
                    run.request_windows(requests);
                }
                for shown in text_fields {
                    run.follow_projected_field(shown);
                }
            }
            RunSlot::Stopping {
                pending_start: Some(pending),
                ..
            } => {
                pending.window_requests.extend(requests);
                pending.text_fields.extend(text_fields);
            }
            RunSlot::Idle
            | RunSlot::Stopping {
                pending_start: None,
                ..
            } => drop((requests, text_fields)),
        }
    }

    pub(crate) fn follow(
        &mut self,
        event: &DriverEvent,
        now_playing: Option<&ShownTrack>,
    ) -> Vec<VehicleVideoError> {
        self.log_video_telemetry(event);
        self.follow_vehicle_description(event);
        let changes = self.planner.follow(event);
        self.apply(changes, now_playing)
    }

    fn follow_vehicle_description(&mut self, event: &DriverEvent) {
        let DriverEvent::Session(session_event) = event else {
            return;
        };
        let Some(description) = session_event.get::<VehicleDescription>() else {
            return;
        };
        let message = format!(
            "session {} vehicle description: driver_position={:?}, shows_clock={}, \
             shows_phone_signal={}, shows_battery_level={}",
            self.id.as_u64(),
            description.driver_position,
            description.receiver_status.shows_clock,
            description.receiver_status.shows_phone_signal,
            description.receiver_status.shows_battery_level,
        );
        if let Err(error) = write_log(Priority::Info, LOG_TAG, &message) {
            log_warning("cannot write vehicle description log", &error);
        }
        self.vehicle_description = Some(description.clone());
        if let Some(run) = self.active_run() {
            run.follow_vehicle_description(description.clone());
        }
    }

    fn log_video_telemetry(&mut self, event: &DriverEvent) {
        let DriverEvent::Session(session_event) = event else {
            return;
        };
        let Some(video_event) = session_event.get::<VideoEvent>() else {
            return;
        };
        match video_event {
            VideoEvent::FocusReported { mode, unsolicited } => {
                log_video_info(&format!(
                    "session {} video focus changed: {mode:?} (unsolicited={unsolicited:?})",
                    self.id.as_u64()
                ));
            }
            VideoEvent::WritabilityChanged(writability) => {
                let previous = self.last_writability.replace(*writability);
                let should_log = match (previous, *writability) {
                    (_, Writability::Stopped) => {
                        self.credit_exhausted_logged = false;
                        true
                    }
                    (None | Some(Writability::Stopped), Writability::CreditExhausted) => {
                        self.credit_exhausted_logged = true;
                        true
                    }
                    (None | Some(Writability::Stopped), _) => true,
                    (_, Writability::CreditExhausted) if !self.credit_exhausted_logged => {
                        self.credit_exhausted_logged = true;
                        true
                    }
                    _ => false,
                };
                if should_log {
                    log_video_info(&format!(
                        "session {} video writability changed: {previous:?} -> {writability:?}",
                        self.id.as_u64()
                    ));
                }
            }
            VideoEvent::FramesAcknowledged(count) => {
                let total = self.acks_received.add(u64::from(*count));
                if self.ack_events_logged < 5 {
                    self.ack_events_logged = self.ack_events_logged.saturating_add(1);
                    log_video_info(&format!(
                        "session {} received video ACK #{} (count={count}, total_acked={total})",
                        self.id.as_u64(),
                        self.ack_events_logged
                    ));
                }
            }
            VideoEvent::PacketNotSent(writability) => {
                log_video_info(&format!(
                    "session {} video packet not sent (writability={writability:?})",
                    self.id.as_u64()
                ));
            }
            VideoEvent::OpenRefused => {
                log_video_info(&format!(
                    "session {} video channel open refused by vehicle",
                    self.id.as_u64()
                ));
            }
            VideoEvent::DisplayChanged(display) => {
                log_video_info(&format!(
                    "session {} video display changed: {}x{}@{}fps (dpi={}, shown={:?})",
                    self.id.as_u64(),
                    display.frame.width,
                    display.frame.height,
                    display.frames_per_second.get(),
                    display.density,
                    display.shown
                ));
            }
            VideoEvent::UiConfigUpdateRejected(reason) => {
                log_video_info(&format!(
                    "session {} video UI config update rejected: {reason:?}",
                    self.id.as_u64()
                ));
            }
        }
    }

    pub(crate) fn display(&self) -> Option<VehicleDisplay> {
        self.planner.display()
    }

    pub(crate) fn run_ended(
        &mut self,
        run_id: RunId,
        now_playing: Option<&ShownTrack>,
    ) -> Option<VehicleVideoError> {
        match std::mem::replace(&mut self.run, RunSlot::Idle) {
            RunSlot::Stopping {
                id,
                thread,
                pending_start,
                ..
            } if id == run_id => {
                thread.join();
                pending_start.and_then(|pending| self.launch_pending(*pending, now_playing))
            }
            RunSlot::Running { id, run } if id == run_id => {
                run.into_ended_thread().join();
                let current = self.planner.run_failed(run_id);
                debug_assert!(current);
                None
            }
            other => {
                self.run = other;
                None
            }
        }
    }

    pub(crate) const fn next_stop_deadline(&self) -> Option<Instant> {
        match &self.run {
            RunSlot::Stopping { deadline, .. } => Some(*deadline),
            RunSlot::Idle | RunSlot::Running { .. } => None,
        }
    }

    pub(crate) fn reap_timed_out_stop(
        &mut self,
        now: Instant,
        now_playing: Option<&ShownTrack>,
    ) -> Vec<VehicleVideoError> {
        let due = matches!(
            &self.run,
            RunSlot::Stopping { deadline, .. } if now >= *deadline
        );
        if !due {
            return Vec::new();
        }
        let RunSlot::Stopping {
            thread,
            pending_start,
            ..
        } = std::mem::replace(&mut self.run, RunSlot::Idle)
        else {
            return Vec::new();
        };
        let mut failures = Vec::new();
        if thread.join_or_reap_keeping(Duration::ZERO, ()) == VideoStopOutcome::TimedOut {
            failures.push(VehicleVideoError::StopTimedOut(VIDEO_STOP_TIMEOUT));
        }
        if let Some(pending) = pending_start
            && let Some(error) = self.launch_pending(*pending, now_playing)
        {
            failures.push(error);
        }
        failures
    }

    pub(crate) fn retire(&mut self) -> Option<RetiringRun> {
        drop(self.planner.follow_session_end());
        match std::mem::replace(&mut self.run, RunSlot::Idle) {
            RunSlot::Idle => None,
            RunSlot::Running { id, run } => Some(RetiringRun {
                id: self.id,
                run: id,
                deadline: Instant::now() + VIDEO_STOP_TIMEOUT,
                thread: Some(run.begin_stop()),
                files: self.files.take(),
            }),
            RunSlot::Stopping {
                id,
                thread,
                deadline,
                ..
            } => Some(RetiringRun {
                id: self.id,
                run: id,
                deadline,
                thread: Some(thread),
                files: self.files.take(),
            }),
        }
    }

    pub(crate) fn show(&self, now_playing: Option<&ShownTrack>) {
        if let Some(run) = self.active_run() {
            run.show(now_playing.cloned());
        }
    }

    pub(crate) fn follow_system_look(&self, change: SystemLookChange) {
        if let Some(run) = self.active_run() {
            run.follow_system_look(change);
        }
    }

    pub(crate) fn follow_device_status(&self, change: DeviceStatusChange) {
        if let Some(run) = self.active_run() {
            run.follow_device_status(change);
        }
    }

    pub(crate) fn follow_integrations(&mut self, status: IntegrationsStatus) {
        self.integrations = status;
        if let Some(run) = self.active_run() {
            run.follow_integrations(status);
        }
    }

    pub(crate) fn follow_app_access(&mut self, policy: AppAccessPolicy) {
        self.app_access = policy.clone();
        if let Some(run) = self.active_run() {
            run.follow_app_access(policy);
        }
    }

    pub(crate) fn follow_session_locked(&mut self, locked: bool) {
        self.session_locked = locked;
        if let Some(run) = self.active_run() {
            run.follow_session_locked(locked);
        }
    }

    pub(crate) fn request_open_projected_app(&self, app: ProviderId) {
        if let Some(run) = self.active_run() {
            run.request_open_projected_app(app);
        }
    }

    pub(crate) fn request_open_templated_app(&self, app: librehup_templated_apps::TemplatedAppId) {
        if let Some(run) = self.active_run() {
            run.notify_templated_apps(vec![HostNotice::OpenApp(app)]);
        }
    }

    pub(crate) fn follow_unlock_key(&self, key: UnlockKey) {
        if let Some(run) = self.active_run() {
            run.follow_unlock_key(key);
        }
    }

    pub(crate) const fn active_run_id(&self) -> Option<RunId> {
        match &self.run {
            RunSlot::Running { id, .. } => Some(*id),
            RunSlot::Idle | RunSlot::Stopping { .. } => None,
        }
    }

    pub(crate) fn follow_emptied_display(&self, emptied: DisplayEmptied) {
        if let Some(run) = self.active_run() {
            run.follow_emptied_display(emptied);
        }
    }

    pub(crate) fn follow_foregrounded_activity(&self, foregrounded: DisplayActivityForegrounded) {
        if let Some(run) = self.active_run() {
            run.follow_foregrounded_activity(foregrounded);
        }
    }

    pub(crate) fn follow_field(&self, report: FieldReport) {
        if let Some(run) = self.active_run() {
            run.follow_field(report);
        }
    }

    pub(crate) fn end(&mut self) -> Vec<VehicleVideoError> {
        let changes = self.planner.follow_session_end();
        self.apply(changes, None)
    }

    fn active_run(&self) -> Option<&EncoderRun> {
        match &self.run {
            RunSlot::Running { run, .. } => Some(run),
            RunSlot::Idle | RunSlot::Stopping { .. } => None,
        }
    }

    fn apply(
        &mut self,
        changes: Vec<RunChange>,
        now_playing: Option<&ShownTrack>,
    ) -> Vec<VehicleVideoError> {
        let mut failures = Vec::new();
        for change in changes {
            match change {
                RunChange::Start(start) => failures.extend(self.start_run(start, now_playing)),
                RunChange::Stop => self.stop_run(),
                RunChange::Forward(input) => match &mut self.run {
                    RunSlot::Running { run, .. } => run.post(input),
                    RunSlot::Stopping {
                        pending_start: Some(pending),
                        ..
                    } => match input {
                        RunInput::Video(video) => pending.start.video = video,
                        RunInput::Writability(writability) => {
                            pending.start.writability = writability;
                        }
                        RunInput::Touch(_) | RunInput::Key(_) => {}
                    },
                    RunSlot::Idle
                    | RunSlot::Stopping {
                        pending_start: None,
                        ..
                    } => {}
                },
                RunChange::CannotStart(reason) => {
                    failures.push(VehicleVideoError::Unstartable(reason));
                }
            }
        }
        failures
    }

    fn start_run(
        &mut self,
        start: RunStart,
        now_playing: Option<&ShownTrack>,
    ) -> Option<VehicleVideoError> {
        match &mut self.run {
            RunSlot::Idle => self.launch_run(start, now_playing),
            RunSlot::Stopping { pending_start, .. } => {
                *pending_start = Some(Box::new(PendingStart::new(start)));
                None
            }
            RunSlot::Running { .. } => {
                self.stop_run();
                if let RunSlot::Stopping { pending_start, .. } = &mut self.run {
                    *pending_start = Some(Box::new(PendingStart::new(start)));
                }
                None
            }
        }
    }

    fn launch_pending(
        &mut self,
        pending: PendingStart,
        now_playing: Option<&ShownTrack>,
    ) -> Option<VehicleVideoError> {
        let PendingStart {
            start,
            window_requests,
            text_fields,
            templated_app_notices,
        } = pending;
        let failure = self.launch_run(start, now_playing);
        if failure.is_none()
            && let Some(run) = self.active_run()
        {
            if !window_requests.is_empty() {
                run.request_windows(window_requests);
            }
            for shown in text_fields {
                run.follow_projected_field(shown);
            }
            if !templated_app_notices.is_empty() {
                run.notify_templated_apps(templated_app_notices);
            }
        }
        failure
    }

    fn launch_run(
        &mut self,
        start: RunStart,
        now_playing: Option<&ShownTrack>,
    ) -> Option<VehicleVideoError> {
        let started = start.run;
        let acks_received = FrameCounter::default();
        let run = self.run_mode(now_playing).and_then(|mode| {
            EncoderRun::start(start, self.run_context(mode, acks_received.clone()))
        });
        match run {
            Ok(run) => {
                self.credit_exhausted_logged = false;
                self.acks_received = acks_received;
                self.ack_events_logged = 0;
                self.run = RunSlot::Running { id: started, run };
                None
            }
            Err(error) => {
                let current = self.planner.run_failed(started);
                debug_assert!(current);
                Some(error)
            }
        }
    }

    fn run_mode(&mut self, now_playing: Option<&ShownTrack>) -> Result<RunMode, VehicleVideoError> {
        match self.mode {
            ProjectionMode::Safe => Ok(RunMode::Safe),
            ProjectionMode::Normal => {
                let files = self.kept_files()?;
                Ok(RunMode::Normal(Box::new(NormalRunContext {
                    files,
                    app_access: self.app_access.clone(),
                    session_locked: self.session_locked,
                    vehicle_description: self.vehicle_description.clone(),
                    integrations: self.integrations,
                    now_playing: now_playing.cloned(),
                    windows: self.windows.clone(),
                    activities: self.activities.clone(),
                    offered: self.offered.clone(),
                    templated_apps: self.templated_apps.clone(),
                    templated_app_link: self.templated_app_link.clone(),
                })))
            }
        }
    }

    fn kept_files(&mut self) -> Result<KeptFiles, VehicleVideoError> {
        if let Some(files) = &self.files {
            return Ok(files.kept());
        }
        let files = self.files.insert(SessionFiles::open(&self.worker)?);
        Ok(files.kept())
    }

    fn run_context(&self, mode: RunMode, acks_received: FrameCounter) -> RunContext {
        RunContext {
            id: self.id,
            commands: self.commands.clone(),
            worker: self.worker.clone(),
            vehicle_data: self.vehicle_data.clone(),
            encoders: self.encoders.clone(),
            acks_received,
            epoch: self.epoch,
            mode,
        }
    }

    fn stop_run(&mut self) {
        match std::mem::replace(&mut self.run, RunSlot::Idle) {
            RunSlot::Idle => {}
            RunSlot::Running { id, run } => {
                self.run = RunSlot::Stopping {
                    id,
                    thread: run.begin_stop(),
                    deadline: Instant::now() + VIDEO_STOP_TIMEOUT,
                    pending_start: None,
                };
            }
            RunSlot::Stopping {
                id,
                thread,
                deadline,
                ..
            } => {
                self.run = RunSlot::Stopping {
                    id,
                    thread,
                    deadline,
                    pending_start: None,
                };
            }
        }
    }
}

impl Drop for VehicleSession {
    fn drop(&mut self) {
        if let Some(retiring) = self.retire() {
            retiring.finish();
        }
    }
}

fn log_video_info(message: &str) {
    if let Err(error) = write_log(Priority::Info, LOG_TAG, message) {
        log_warning("cannot write video telemetry log", &error);
    }
}
