// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::NonZeroU32;
use std::ops::ControlFlow;
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::time::{Duration, Instant};

use lavashell_aosp::{AospHost, AppFrames, HostConfiguration, HostScreen};
use lavashell_core::frame::{FrameDemand as HostFrameDemand, FrameDueTimes};
use lavashell_core::platform::AnimationSpeed;
use lavashell_core::prelude::InputTime;
use lavashell_runtime::view_messages;
use librehup_aap_media::{Size, VideoCodec, VideoCommand, VideoOffer, Writability};
use librehup_aap_session::Command;
use librehup_aosp_host::{LOG_TAG, Priority, log_warning, with_application, write_log};
use librehup_aosp_screen::{
    ContextFacts, ScreenFinish, ScreenMessages, ScreenRun, ScreenSendError, SystemLookChange,
    local_clock, read_context_facts,
};
use librehup_aosp_templated_app_host::{
    HostNotice, LatchedMaps, SessionToken, TemplatedAppMaps, TemplatedAppsLink,
};
use librehup_aosppriv_hosted_activities::{
    ActivityWindows, DisplayActivityForegrounded, DisplayEmptied, FieldReport,
};
use librehup_card_surfaces::{FenceWaiterError, LatchedWindows};
use librehup_cause_chain::CauseChain;
use librehup_hosted_apps::WindowTextField;
use librehup_hosted_windows::{FieldId, FieldRequest, WindowTouch};
use librehup_language::Language;
use librehup_ndk_encoder::{
    ChosenEncoder, Encoder, EncoderError, EncoderEvent, EncoderOutput, EncoderSettings,
    InputSurface, StartedEncoder, StartupFrameError, StartupFrameRect, encode_startup_frame,
};
use librehup_projection_api::{PixelSize, SessionId, UnlockPromptState, VehicleVideo};
use librehup_screens_theme::VehicleLook;
use librehup_screens_vehicle::Projection;
use librehup_settings_core::{DeviceStatusChange, DisplaySettings};
use librehup_shell_model::{ActivityName, HostedApp, ProviderId, ShellWindow, WindowRequest};
use librehup_templated_apps::{MapViewport, TemplatedAppId};
use librehup_vehicle_data::VehicleDataWatch;
use librehup_vehicle_video::{
    DrawError, EncodedOutput, Flow, FrameSchedule, KeyFrameReason, Next, RunFormat, RunId,
    RunInput, RunLoop, RunPort, RunStart, Sent, StartupFrameEncoder, StartupFrameOutcome,
    StartupFrameSink, StreamPlan, emit_startup_frame,
};

use crate::device_following::DeviceFollowing;
use crate::encoder_recovery::{EncoderGeneration, EncoderRecovery};
use crate::encoder_run::{FrameCounter, NormalRunContext, RunContext, RunEnd, RunMessage, RunMode};
use crate::hosted_activities::ActivityHosting;
use crate::inbox::Inbox;
use crate::offered_windows::OfferedWindows;
use crate::templated_app_hosting::TemplatedAppsShown;
use crate::vehicle_frame_timing::{
    WakeSchedule, apply_frame_demand, encoder_frame_due_times, handle_window_frame_ready,
};
use crate::vehicle_host::{VehicleDisplay, convert_vehicle_touch};
use crate::vehicle_look::{LookSources, OpenedLook, read_safe_host_configuration};
use crate::vehicle_screen::{
    SafeModeScreenStart, VEHICLE_SCREEN, VehicleChange, VehicleScreenStart, run_safe_mode_screen,
    run_vehicle_screen,
};
use crate::vehicle_services::{CommandFailure, Commander};
use crate::vehicle_windows::{VehicleWindows, WindowFit, WindowHosts, screen_values};
use crate::video_encoding::encoder_settings;
use crate::words::{Words, device_words};
use crate::worker::{AppAccessMessage, TemplatedAppMessage, WorkerMessage};
use crate::{VehicleScreenFailure, VehicleVideoError};

pub(crate) struct Run {
    rules: RunLoop,
    screen_wake: WakeSchedule,
    encoder_recovery: EncoderRecovery,
    port: Port,
}

impl Run {
    pub(crate) fn start(
        start: RunStart,
        context: RunContext,
        events: Inbox<RunMessage>,
    ) -> Result<Option<Self>, VehicleVideoError> {
        let view_frames_drawn = FrameCounter::default();
        let initial_generation = EncoderGeneration::default();
        let Some(PreparedEncoder {
            plan,
            chosen,
            settings,
            mut schedule,
            encoder,
            input,
            telemetry,
            startup,
        }) = prepare_encoder(
            &start,
            &context,
            &events,
            initial_generation,
            view_frames_drawn.clone(),
        )?
        else {
            return Ok(None);
        };
        let projection =
            Projection::new(start.video.clone()).map_err(VehicleVideoError::Density)?;
        let (started_screen, normal) = start_mode_screen(
            &projection,
            plan.frames_per_second,
            &mut schedule,
            input,
            ModeScreenInit {
                id: context.id,
                worker: context.worker.clone(),
                vehicle_data: context.vehicle_data,
                events: events.clone(),
                encoder_generation: initial_generation,
                view_frames_drawn,
                epoch: context.epoch,
                mode: context.mode,
            },
        )?;
        let StartedScreen {
            run,
            frames,
            due_times,
            changes,
        } = started_screen;
        telemetry.log_started(
            start.format.codec,
            start.format.frame,
            plan.frames_per_second,
            settings.bits_per_second,
        );
        let rules = start_rules(schedule, startup, plan);
        let mut started = Self {
            rules,
            screen_wake: WakeSchedule::default(),
            encoder_recovery: EncoderRecovery::new(Instant::now()),
            port: Port {
                id: context.id,
                run_id: start.run,
                telemetry,
                worker: context.worker,
                commands: context.commands,
                run,
                frames,
                changes,
                video: start.video,
                projection,
                frames_per_second: plan.frames_per_second,
                encoder: Some(encoder),
                encoder_generation: initial_generation,
                chosen,
                encoder_settings: settings,
                due_times,
                events,
                normal,
                epoch: context.epoch,
            },
        };
        started.port.show_video_to_templated_apps();
        Ok(Some(started))
    }

    pub(crate) fn drive(mut self, received: &Receiver<RunMessage>) -> RunEnd {
        let driven = self.render(received);
        if self.port.normal.is_some() {
            self.port
                .worker
                .post(WorkerMessage::AppAccess(AppAccessMessage::UnlockPrompt {
                    id: self.port.id,
                    run: self.port.run_id,
                    state: UnlockPromptState::Inactive,
                }));
            self.port.close_windows();
            self.port.close_templated_app_maps();
        }
        let Port {
            run,
            encoder,
            telemetry,
            mut normal,
            ..
        } = self.port;
        if let Some(normal) = normal.as_deref_mut() {
            drop(normal.vehicle_look_watch.take());
        }
        let shown = finish_vehicle_screen(run);
        let stopped = encoder.and_then(|encoder| {
            encoder
                .stop()
                .err()
                .filter(|error| !error.is_reclaimed())
                .map(VehicleVideoError::StopEncoder)
        });
        drop(normal);
        let failures: Vec<VehicleVideoError> = (driven.err().into_iter())
            .chain(shown.and_then(|ran| ran).err())
            .chain(stopped)
            .collect();
        telemetry.log_exited(&failures);
        RunEnd { failures }
    }

    fn render(&mut self, received: &Receiver<RunMessage>) -> Result<(), VehicleVideoError> {
        loop {
            match self.rules.deliver(&mut self.port) {
                Ok(Flow::Finish) => return Ok(()),
                Ok(Flow::Continue) => {}
                Err(error) if error.is_encoder_reclaimed() => {
                    self.handle_encoder_reclaimed(Instant::now())?;
                }
                Err(error) => return Err(error),
            }
            self.port.telemetry.maybe_log_heartbeat();
            let now = Instant::now();
            if self.screen_wake.take_due(now) {
                self.port.change(VehicleChange::AdvanceTimers);
            }
            if self.encoder_recovery.take_due(now) {
                self.recover_encoder(now)?;
            }
            let next = self
                .rules
                .next(self.port.epoch.elapsed())
                .map_err(VehicleVideoError::Timeline)?;
            let wait_cap = self.wait_cap(Instant::now());
            let message = match next {
                Next::DrawNow => match received.try_recv() {
                    Ok(message) => message,
                    Err(TryRecvError::Empty) => {
                        self.draw()?;
                        continue;
                    }
                    Err(TryRecvError::Disconnected) => return Ok(()),
                },
                Next::DrawAfter(remaining) => {
                    let wait = remaining.min(wait_cap);
                    match received.recv_timeout(wait) {
                        Ok(message) => message,
                        Err(RecvTimeoutError::Timeout) => continue,
                        Err(RecvTimeoutError::Disconnected) => return Ok(()),
                    }
                }
                Next::WaitForMessage => match received.recv_timeout(wait_cap) {
                    Ok(message) => message,
                    Err(RecvTimeoutError::Timeout) => continue,
                    Err(RecvTimeoutError::Disconnected) => return Ok(()),
                },
            };
            if self.handle_message(message)?.is_break() {
                return Ok(());
            }
        }
    }

    fn wait_cap(&self, now: Instant) -> Duration {
        let base = self
            .screen_wake
            .wait_cap(now, self.port.telemetry.until_heartbeat());
        match self.encoder_recovery.until_retry(now) {
            Some(retry) => base.min(retry),
            None => base,
        }
    }

    fn handle_message(
        &mut self,
        message: RunMessage,
    ) -> Result<ControlFlow<()>, VehicleVideoError> {
        match message {
            RunMessage::End | RunMessage::ScreenEnded => return Ok(ControlFlow::Break(())),
            RunMessage::Encoded { generation, event } => self.encoded(generation, &event)?,
            RunMessage::Input(input) => self.input(input)?,
            RunMessage::NowPlaying(now_playing) => {
                self.port.change(VehicleChange::NowPlaying(now_playing));
            }
            RunMessage::Offered(offered) => self.port.show_offered(offered),
            RunMessage::TemplatedApps(shown) => self.port.show_templated_apps(*shown),
            RunMessage::TemplatedAppNotices(notices) => {
                self.port.notify_templated_apps(notices);
            }
            RunMessage::WindowRequests(requests) => self.port.request_windows(requests),
            RunMessage::WindowTouch { window, touch } => {
                self.port.touch_window(&window, touch);
            }
            RunMessage::Back(window) => self.port.pass_back(&window),
            RunMessage::Fit(fit) => self.port.place_windows(&fit),
            RunMessage::WindowFrameReady(window) => self.window_frame_ready(window),
            RunMessage::DisplayEmptied(emptied) => self.port.end_activity(emptied),
            RunMessage::DisplayActivityForegrounded(foregrounded) => {
                self.port.foreground_activity(foregrounded);
            }
            RunMessage::DiscardParkedActivity(activity) => {
                self.port.discard_parked_activity(&activity);
            }
            RunMessage::FieldShown(report) => self.port.show_field(report),
            RunMessage::ProjectedField(shown) => self.port.show_projected_field(shown),
            RunMessage::EditField {
                window,
                field,
                request,
            } => self.port.edit_field(&window, field, request),
            RunMessage::Settings(settings) => {
                if let Some(normal) = self.port.normal.as_mut() {
                    normal.settings = settings;
                    self.port.show_look();
                }
            }
            RunMessage::Integrations(status) => {
                self.port.change(VehicleChange::Integrations(status));
            }
            RunMessage::AppAccess(policy) => {
                self.port.change(VehicleChange::AppAccess(policy));
            }
            RunMessage::SessionLocked(locked) => {
                self.port.change(VehicleChange::SessionLocked(locked));
            }
            RunMessage::VehicleDescription(description) => {
                self.port
                    .change(VehicleChange::VehicleDescription(description));
            }
            RunMessage::OpenProjectedApp(app) => {
                self.port.change(VehicleChange::OpenProjectedApp(app));
            }
            RunMessage::UnlockKey(key) => {
                self.port.change(VehicleChange::UnlockKey(key));
            }
            RunMessage::UnlockPrompt(state) => {
                self.port
                    .worker
                    .post(WorkerMessage::AppAccess(AppAccessMessage::UnlockPrompt {
                        id: self.port.id,
                        run: self.port.run_id,
                        state,
                    }));
            }
            RunMessage::FallbackMediaKey(action) => {
                self.port.worker.post(WorkerMessage::AppAccess(
                    AppAccessMessage::FallbackMediaKey {
                        id: self.port.id,
                        action,
                    },
                ));
            }
            RunMessage::SystemLook(change) => self.port.follow_system_look(change),
            RunMessage::VehicleData => self.port.follow_vehicle_look(),
            RunMessage::DeviceStatus(change) => self.port.follow_device_status(change),
            RunMessage::FrameDemand { generation, demand } => {
                if generation == self.port.encoder_generation {
                    apply_frame_demand(&mut self.rules, demand, || {
                        self.port.latch_windows();
                        self.port.latch_templated_app_maps();
                    });
                }
            }
            RunMessage::ScreenWakeAt(wake_at) => self.screen_wake.set(wake_at),
        }
        Ok(ControlFlow::Continue(()))
    }

    fn window_frame_ready(&mut self, window: ShellWindow<HostedApp>) {
        let is_map = TemplatedAppMaps::shows(&window);
        handle_window_frame_ready(
            &self.rules,
            &mut self.port,
            |port| port.wake_window(window),
            |port| {
                if is_map {
                    port.latch_templated_app_maps();
                } else {
                    port.latch_windows();
                }
            },
        );
    }

    fn encoded(
        &mut self,
        generation: EncoderGeneration,
        event: &EncoderEvent,
    ) -> Result<(), VehicleVideoError> {
        if generation != self.port.encoder_generation {
            return Ok(());
        }
        let Some(encoder) = self.port.encoder.as_mut() else {
            return Ok(());
        };
        let outputs = match encoder.output(event) {
            Ok(outputs) => outputs,
            Err(error) if error.is_reclaimed() => {
                self.handle_encoder_reclaimed(Instant::now())?;
                return Ok(());
            }
            Err(error) => return Err(VehicleVideoError::ReadEncoder(error)),
        };
        for output in outputs {
            if matches!(output.command, VideoCommand::Frame { .. }) {
                self.encoder_recovery.on_frame_encoded();
            }
            self.port.telemetry.log_encoded(&output);
            match self.rules.encoded(
                EncodedOutput {
                    command: output.command,
                    key_frame: output.key_frame,
                },
                &mut self.port,
            ) {
                Ok(()) => {}
                Err(error) if error.is_encoder_reclaimed() => {
                    self.handle_encoder_reclaimed(Instant::now())?;
                    return Ok(());
                }
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    fn handle_encoder_reclaimed(&mut self, now: Instant) -> Result<(), VehicleVideoError> {
        let Some(dead) = self.port.encoder.take() else {
            return Ok(());
        };
        write_video_warning(&format!(
            "session {} run {} video encoder was reclaimed; replacing encoder surface while \
             keeping hosted windows open",
            self.port.id.as_u64(),
            self.port.run_id.as_u64()
        ));
        self.port.run.surface_destroyed();
        if let Err(error) = dead.stop()
            && !error.is_reclaimed()
        {
            write_video_warning(&format!(
                "session {} run {} failed to stop reclaimed video encoder: {}",
                self.port.id.as_u64(),
                self.port.run_id.as_u64(),
                CauseChain(&error)
            ));
        }
        self.port.encoder_generation = self.port.encoder_generation.next();
        self.rules.encoder_lost();
        let delay = self.encoder_recovery.on_reclaimed(now);
        if self.encoder_recovery.take_due(now) {
            self.recover_encoder(now)?;
        } else {
            write_video_warning(&format!(
                "session {} run {} delaying video encoder recovery retry by {} ms",
                self.port.id.as_u64(),
                self.port.run_id.as_u64(),
                delay.as_millis()
            ));
        }
        Ok(())
    }

    fn recover_encoder(&mut self, now: Instant) -> Result<(), VehicleVideoError> {
        let generation = self.port.encoder_generation;
        match start_encoder(
            &self.port.chosen,
            &self.port.encoder_settings,
            self.port.id,
            &self.port.worker,
            &self.port.events,
            generation,
        ) {
            Ok((encoder, input)) => {
                self.port.run.app_timed_surface_created(
                    input.into_native_window(),
                    self.port.due_times,
                    self.port
                        .events
                        .poster(move |demand| RunMessage::FrameDemand { generation, demand }),
                );
                self.port.encoder = Some(encoder);
                self.encoder_recovery.on_started(now);
                self.rules.encoder_restored();
                self.port.request_redraw();
                write_video_info(&format!(
                    "session {} run {} video encoder recovered",
                    self.port.id.as_u64(),
                    self.port.run_id.as_u64()
                ));
                Ok(())
            }
            Err(error) if error.is_recoverable_start_failure() => {
                self.port.encoder_generation = self.port.encoder_generation.next();
                let retry_in = self.encoder_recovery.on_start_failed(now);
                write_video_warning(&format!(
                    "session {} run {} failed to recover video encoder (retrying in {} ms): {}",
                    self.port.id.as_u64(),
                    self.port.run_id.as_u64(),
                    retry_in.as_millis(),
                    CauseChain(&error)
                ));
                Ok(())
            }
            Err(error) => Err(VehicleVideoError::StartEncoder(error)),
        }
    }

    fn input(&mut self, input: RunInput) -> Result<(), VehicleVideoError> {
        match input {
            RunInput::Video(video) => self.port.show_video(video)?,
            RunInput::Writability(writability) => {
                self.port.telemetry.set_writability(writability);
                self.rules.set_writability(writability);
            }
            RunInput::Key(key) => self.port.change(VehicleChange::Key(key)),
            RunInput::Touch(touch) => {
                let time = InputTime(self.port.epoch.elapsed());
                match convert_vehicle_touch(touch, &self.port.video, time) {
                    Ok(motion) => self.port.run.screen().motion(motion),
                    Err(error) => self.port.report(VehicleScreenFailure::Touch(error)),
                }
            }
        }
        Ok(())
    }

    fn draw(&mut self) -> Result<(), VehicleVideoError> {
        self.rules
            .draw(self.port.epoch.elapsed(), &mut self.port)
            .map_err(|error| match error {
                DrawError::Timeline(error) => VehicleVideoError::Timeline(error),
                DrawError::Port(error) => error,
            })
    }
}

struct ModeScreenInit {
    id: SessionId,
    worker: Inbox<WorkerMessage>,
    vehicle_data: librehup_vehicle_data::VehicleDataSubscriber,
    events: Inbox<RunMessage>,
    encoder_generation: EncoderGeneration,
    view_frames_drawn: FrameCounter,
    epoch: Instant,
    mode: RunMode,
}

fn start_mode_screen(
    projection: &Projection,
    frames_per_second: NonZeroU32,
    schedule: &mut FrameSchedule,
    input: InputSurface,
    init: ModeScreenInit,
) -> Result<(StartedScreen, Option<Box<NormalPort>>), VehicleVideoError> {
    let generation = init.encoder_generation;
    let on_frame_demand = init
        .events
        .poster(move |demand| RunMessage::FrameDemand { generation, demand });
    match init.mode {
        RunMode::Safe => {
            let words = match device_words() {
                Ok(words) => words,
                Err(error) => {
                    log_warning(
                        "cannot read device language for safe mode screen; using fallback",
                        &error,
                    );
                    Words::of(Language::FALLBACK)
                }
            };
            let started_screen = start_safe_mode(
                projection,
                frames_per_second,
                schedule,
                init.epoch,
                input,
                on_frame_demand,
                SafeModeScreenStart {
                    id: init.id,
                    worker: init.worker,
                    events: init.events,
                    view_frames_drawn: init.view_frames_drawn,
                    words,
                },
            )?;
            Ok((started_screen, None))
        }
        RunMode::Normal(normal_context) => {
            let (started_screen, normal) = start_normal_mode(
                projection,
                frames_per_second,
                schedule,
                init.epoch,
                input,
                on_frame_demand,
                NormalScreenInit {
                    id: init.id,
                    worker: init.worker,
                    vehicle_data: init.vehicle_data,
                    events: init.events,
                    view_frames_drawn: init.view_frames_drawn,
                    normal: *normal_context,
                },
            )?;
            Ok((started_screen, Some(Box::new(normal))))
        }
    }
}

struct NormalScreenInit {
    id: SessionId,
    worker: Inbox<WorkerMessage>,
    vehicle_data: librehup_vehicle_data::VehicleDataSubscriber,
    events: Inbox<RunMessage>,
    view_frames_drawn: FrameCounter,
    normal: NormalRunContext,
}

fn start_safe_mode(
    projection: &Projection,
    frames_per_second: NonZeroU32,
    schedule: &mut FrameSchedule,
    epoch: Instant,
    input: InputSurface,
    on_frame_demand: impl Fn(HostFrameDemand) + Send + 'static,
    screen_start: SafeModeScreenStart,
) -> Result<StartedScreen, VehicleVideoError> {
    let configuration = read_safe_host_configuration()?;
    let host_start = start_vehicle_host(
        projection,
        frames_per_second,
        configuration,
        AnimationSpeed::Off,
        schedule,
        epoch,
    )?;
    start_safe_mode_screen(host_start, input, on_frame_demand, screen_start)
}

fn start_normal_mode(
    projection: &Projection,
    frames_per_second: NonZeroU32,
    schedule: &mut FrameSchedule,
    epoch: Instant,
    input: InputSurface,
    on_frame_demand: impl Fn(HostFrameDemand) + Send + 'static,
    init: NormalScreenInit,
) -> Result<(StartedScreen, NormalPort), VehicleVideoError> {
    let NormalScreenInit {
        id,
        worker,
        vehicle_data,
        events,
        view_frames_drawn,
        normal: normal_context,
    } = init;
    let env = read_screen_environment(id, &worker, &vehicle_data, &normal_context.files)?;
    let host_start = start_vehicle_host(
        projection,
        frames_per_second,
        env.configuration.clone(),
        env.facts.animation_speed,
        schedule,
        epoch,
    )?;
    let (hosts, activities) = window_hosts(id, &worker, &normal_context, frames_per_second);
    let mut windows = open_windows(hosts, &env.facts, &env.look, &host_start.host, &events)
        .map_err(VehicleVideoError::StartWindowStreams)?;
    let offered = (windows.as_mut()).map(|windows| windows.show(normal_context.offered));
    let templated_app_maps =
        open_templated_app_maps(normal_context.templated_app_link, &host_start.host, &events)
            .map_err(VehicleVideoError::StartTemplatedAppMaps)?;
    let (templated_apps, wanted_maps) = TemplatedAppsShown::split(normal_context.templated_apps);
    let vehicle_look_watch = watch_vehicle_look(&vehicle_data, &events);
    let started_screen = start_vehicle_screen(
        host_start,
        input,
        on_frame_demand,
        VehicleScreenStart {
            id,
            projection: projection.clone(),
            settings: env.settings_current.clone(),
            files: normal_context.files,
            app_access: normal_context.app_access,
            session_locked: normal_context.session_locked,
            vehicle_description: normal_context.vehicle_description,
            themed_icons: env.look_sources.themed_icons(),
            integrations: normal_context.integrations,
            vehicle_data,
            clock: env.clock,
            offered,
            activities,
            templated_apps,
            now_playing: normal_context.now_playing,
            facts: env.facts,
            look: env.look.clone(),
            worker: worker.clone(),
            events,
            view_frames_drawn,
            frame_interval: Duration::from_secs(1) / frames_per_second.get(),
        },
    )?;
    let normal = NormalPort {
        settings: env.settings_current.display().clone(),
        windows,
        templated_app_maps,
        wanted_maps,
        look_sources: env.look_sources,
        vehicle_look_watch: Some(vehicle_look_watch),
        look: env.look,
        configuration: env.configuration,
        device: DeviceFollowing::open(id, &worker),
    };
    Ok((started_screen, normal))
}

struct ScreenEnvironment {
    facts: ContextFacts,
    settings_current: librehup_settings_core::Settings,
    look_sources: LookSources,
    look: VehicleLook,
    clock: librehup_aosp_screen::ClockReading,
    configuration: HostConfiguration,
}

fn read_screen_environment(
    id: SessionId,
    worker: &Inbox<WorkerMessage>,
    vehicle_data: &librehup_vehicle_data::VehicleDataSubscriber,
    files: &crate::session_files::KeptFiles,
) -> Result<ScreenEnvironment, VehicleVideoError> {
    let facts = with_application(read_context_facts).map_err(VehicleVideoError::Facts)?;
    let settings_current = files.settings.current();
    let look_sources = open_look(id, worker, vehicle_data.clone())?;
    let look = look_sources.look(settings_current.display());
    let clock = local_clock().map_err(VehicleVideoError::Clock)?;
    let configuration = look_sources.host_configuration(&look);
    Ok(ScreenEnvironment {
        facts,
        settings_current,
        look_sources,
        look,
        clock,
        configuration,
    })
}

fn watch_vehicle_look(
    vehicle_data: &librehup_vehicle_data::VehicleDataSubscriber,
    events: &Inbox<RunMessage>,
) -> VehicleDataWatch {
    let look_events = events.clone();
    vehicle_data.on_publish(move || {
        look_events.post(RunMessage::VehicleData);
    })
}

fn open_templated_app_maps(
    link: Option<TemplatedAppsLink>,
    host: &AospHost,
    events: &Inbox<RunMessage>,
) -> Result<Option<TemplatedAppMaps>, FenceWaiterError> {
    link.map(|link| {
        let woken = events.clone();
        TemplatedAppMaps::new(link, host.clone(), move |window| {
            woken.post(RunMessage::WindowFrameReady(window.clone()));
        })
    })
    .transpose()
}

fn open_windows(
    hosts: Option<WindowHosts>,
    facts: &ContextFacts,
    look: &VehicleLook,
    host: &AospHost,
    events: &Inbox<RunMessage>,
) -> Result<Option<VehicleWindows>, FenceWaiterError> {
    hosts
        .map(|hosts| {
            let woken = events.clone();
            let on_frame = move |window: &ShellWindow<HostedApp>| {
                woken.post(RunMessage::WindowFrameReady(window.clone()));
            };
            VehicleWindows::new(
                hosts,
                screen_values(facts, &look.theme()),
                host.clone(),
                on_frame,
            )
        })
        .transpose()
}

fn window_hosts(
    id: SessionId,
    worker: &Inbox<WorkerMessage>,
    normal: &NormalRunContext,
    frames_per_second: NonZeroU32,
) -> (Option<WindowHosts>, Option<ActivityHosting>) {
    let activity_windows =
        match (normal.activities.as_ref()).map(|_| ActivityWindows::new(frames_per_second)) {
            Some(Ok(windows)) => Some(windows),
            Some(Err(error)) => {
                report_failure(id, worker, VehicleScreenFailure::ActivityWindows(error));
                None
            }
            None => None,
        };
    let hosts = WindowHosts::of(normal.windows.clone(), activity_windows);
    let activities = (hosts.as_ref())
        .filter(|hosts| hosts.hosts_activities())
        .and_then(|_| normal.activities.clone());
    (hosts, activities)
}

fn open_look(
    id: SessionId,
    worker: &Inbox<WorkerMessage>,
    vehicle_data: librehup_vehicle_data::VehicleDataSubscriber,
) -> Result<LookSources, VehicleVideoError> {
    let OpenedLook {
        sources,
        unanswered,
    } = LookSources::open(vehicle_data)?;
    if let Some(failure) = unanswered {
        report_failure(id, worker, failure);
    }
    Ok(sources)
}

struct PreparedEncoder {
    plan: StreamPlan,
    chosen: ChosenEncoder,
    settings: EncoderSettings,
    schedule: FrameSchedule,
    encoder: Encoder,
    input: InputSurface,
    telemetry: VideoTelemetry,
    startup: StartupEmission,
}

fn prepare_encoder(
    start: &RunStart,
    context: &RunContext,
    events: &Inbox<RunMessage>,
    generation: EncoderGeneration,
    view_frames_drawn: FrameCounter,
) -> Result<Option<PreparedEncoder>, VehicleVideoError> {
    let RunFormat {
        codec,
        frame,
        frames_per_second,
    } = start.format;
    let size = Size {
        width: frame.width,
        height: frame.height,
    };
    let offer = VideoOffer {
        codec,
        frame: size,
        frames_per_second,
    };
    let plan = StreamPlan::choose(offer).map_err(VehicleVideoError::Stream)?;
    let settings = encoder_settings(plan, size);
    let chosen = (context.encoders.chosen_for(offer))
        .ok_or(VehicleVideoError::Unsupported { codec, frame })?;
    let mut schedule = FrameSchedule::new(plan.frames_per_second, context.epoch.elapsed())
        .map_err(VehicleVideoError::Timeline)?;
    let mut telemetry = VideoTelemetry::new(
        context.id,
        start.run,
        start.writability,
        view_frames_drawn,
        context.acks_received.clone(),
    );
    let Some(startup) = emit_startup_video_frame(
        start,
        chosen,
        &settings,
        &mut schedule,
        context,
        &mut telemetry,
    )?
    else {
        return Ok(None);
    };
    let (encoder, input) = start_encoder(
        chosen,
        &settings,
        context.id,
        &context.worker,
        events,
        generation,
    )
    .map_err(VehicleVideoError::StartEncoder)?;
    Ok(Some(PreparedEncoder {
        plan,
        chosen: chosen.clone(),
        settings,
        schedule,
        encoder,
        input,
        telemetry,
        startup,
    }))
}

struct StartupEmission {
    writability: Writability,
    pending: Vec<EncodedOutput>,
}

fn emit_startup_video_frame(
    start: &RunStart,
    chosen: &ChosenEncoder,
    settings: &EncoderSettings,
    schedule: &mut FrameSchedule,
    context: &RunContext,
    telemetry: &mut VideoTelemetry,
) -> Result<Option<StartupEmission>, VehicleVideoError> {
    let timestamp = schedule
        .begin_frame(context.epoch.elapsed())
        .map_err(VehicleVideoError::Timeline)?;
    let label = match device_words() {
        Ok(words) => words.waiting_for_video,
        Err(error) => {
            log_warning(
                "cannot read device language for startup video frame; using fallback language",
                &error,
            );
            Words::of(Language::FALLBACK).waiting_for_video
        }
    };
    let shown = start.video.shown();
    let mut encoder = AospStartupEncoder {
        chosen,
        settings,
        shown: StartupFrameRect {
            left: shown.left,
            top: shown.top,
            width: shown.width,
            height: shown.height,
        },
        dpi: start.video.dpi(),
        label,
    };
    let mut sink = AospStartupSink {
        commands: &context.commands,
        telemetry,
    };
    match emit_startup_frame(start.writability, timestamp, &mut encoder, &mut sink) {
        Err(error) => {
            log_warning(
                "cannot send startup video frame; continuing with main renderer",
                &error,
            );
            Ok(Some(StartupEmission {
                writability: start.writability,
                pending: Vec::new(),
            }))
        }
        Ok(StartupFrameOutcome::Skipped) => Ok(Some(StartupEmission {
            writability: start.writability,
            pending: Vec::new(),
        })),
        Ok(StartupFrameOutcome::FailedToEncode(error)) => {
            log_warning(
                "cannot emit startup video frame; continuing with main renderer",
                &error,
            );
            Ok(Some(StartupEmission {
                writability: start.writability,
                pending: Vec::new(),
            }))
        }
        Ok(StartupFrameOutcome::SessionEnded) => {
            write_video_info(&format!(
                "session {} run {} ended while sending startup video frame",
                context.id.as_u64(),
                start.run.as_u64()
            ));
            Ok(None)
        }
        Ok(StartupFrameOutcome::Emitted {
            sent_packets,
            writability,
            pending,
        }) => {
            write_video_info(&format!(
                "session {} run {} emitted startup video frame (sent_packets={sent_packets}, \
                 pending_packets={}, writability={writability:?})",
                context.id.as_u64(),
                start.run.as_u64(),
                pending.len()
            ));
            Ok(Some(StartupEmission {
                writability,
                pending,
            }))
        }
    }
}

struct AospStartupEncoder<'a> {
    chosen: &'a ChosenEncoder,
    settings: &'a EncoderSettings,
    shown: StartupFrameRect,
    dpi: NonZeroU32,
    label: &'a str,
}

impl StartupFrameEncoder for AospStartupEncoder<'_> {
    type Error = StartupFrameError;

    fn encode_startup_frame(
        &mut self,
        timestamp: Duration,
    ) -> Result<Vec<EncodedOutput>, Self::Error> {
        let outputs = encode_startup_frame(
            self.chosen,
            self.settings,
            self.shown,
            self.dpi,
            self.label,
            timestamp,
        )?;
        Ok(outputs
            .into_iter()
            .map(|output| EncodedOutput {
                command: output.command,
                key_frame: output.key_frame,
            })
            .collect())
    }
}

struct AospStartupSink<'a> {
    commands: &'a Commander,
    telemetry: &'a mut VideoTelemetry,
}

impl StartupFrameSink for AospStartupSink<'_> {
    type Error = CommandFailure;

    fn send(&mut self, command: VideoCommand) -> Result<Sent, Self::Error> {
        let packet = sent_packet(&command);
        match self.commands.command(Command::new(command)) {
            Ok(reply) => {
                self.telemetry.log_sent(packet, reply.video);
                Ok(Sent::Writability(reply.video))
            }
            Err(error) if error.is_session_gone() => Ok(Sent::SessionEnded),
            Err(error) => Err(error),
        }
    }
}

struct VehicleHostStart {
    host: AospHost,
    screen: HostScreen,
    frames: AppFrames,
    due_times: FrameDueTimes,
}

fn start_vehicle_host(
    projection: &Projection,
    frames_per_second: NonZeroU32,
    configuration: HostConfiguration,
    animation_speed: AnimationSpeed,
    schedule: &mut FrameSchedule,
    epoch: Instant,
) -> Result<VehicleHostStart, VehicleVideoError> {
    let shown = VehicleDisplay::new(projection, frames_per_second)
        .map_err(VehicleVideoError::LayoutSize)?;
    let first_frame = schedule
        .begin_frame(epoch.elapsed())
        .map_err(VehicleVideoError::Timeline)?;
    let due_times =
        encoder_frame_due_times(schedule, first_frame).map_err(VehicleVideoError::FrameInterval)?;
    let (host, screen, frames) = shown.start_host(configuration, animation_speed, epoch);
    Ok(VehicleHostStart {
        host,
        screen,
        frames,
        due_times,
    })
}

fn start_rules(schedule: FrameSchedule, startup: StartupEmission, plan: StreamPlan) -> RunLoop {
    let mut rules = RunLoop::new(
        schedule,
        startup.writability,
        Duration::from_secs(u64::from(plan.key_frame_interval_seconds)),
    );
    rules.seed_startup_output(startup.pending);
    rules
}

struct StartedScreen {
    run: ScreenRun<Result<(), VehicleVideoError>, VehicleChange>,
    frames: AppFrames,
    due_times: FrameDueTimes,
    changes: ScreenMessages<VehicleChange>,
}

fn start_safe_mode_screen(
    host_start: VehicleHostStart,
    input: InputSurface,
    on_frame_demand: impl Fn(HostFrameDemand) + Send + 'static,
    screen_start: SafeModeScreenStart,
) -> Result<StartedScreen, VehicleVideoError> {
    let window = input.into_native_window();
    let due_times = host_start.due_times;
    let (run, changes) = ScreenRun::start_app_timed(
        VEHICLE_SCREEN,
        host_start.host,
        host_start.screen,
        window,
        due_times,
        on_frame_demand,
        move |link, handoff| run_safe_mode_screen(link, screen_start, handoff),
    )
    .map_err(VehicleVideoError::StartScreen)?;
    Ok(StartedScreen {
        run,
        frames: host_start.frames,
        due_times,
        changes,
    })
}

fn start_vehicle_screen(
    host_start: VehicleHostStart,
    input: InputSurface,
    on_frame_demand: impl Fn(HostFrameDemand) + Send + 'static,
    screen_start: VehicleScreenStart,
) -> Result<StartedScreen, VehicleVideoError> {
    let window = input.into_native_window();
    let due_times = host_start.due_times;
    let (run, changes) = ScreenRun::start_app_timed(
        VEHICLE_SCREEN,
        host_start.host,
        host_start.screen,
        window,
        due_times,
        on_frame_demand,
        move |link, handoff| run_vehicle_screen(link, screen_start, handoff),
    )
    .map_err(VehicleVideoError::StartScreen)?;
    Ok(StartedScreen {
        run,
        frames: host_start.frames,
        due_times,
        changes,
    })
}

fn start_encoder(
    chosen: &ChosenEncoder,
    settings: &EncoderSettings,
    id: SessionId,
    worker: &Inbox<WorkerMessage>,
    events: &Inbox<RunMessage>,
    generation: EncoderGeneration,
) -> Result<(Encoder, InputSurface), EncoderError> {
    let encoder_events = events.clone();
    let StartedEncoder {
        encoder,
        input,
        refused,
    } = Encoder::start(chosen, settings, move |event| {
        encoder_events.post(RunMessage::Encoded { generation, event });
    })?;
    for refused in refused {
        report_failure(id, worker, VehicleScreenFailure::EncoderRefused(refused));
    }
    Ok((encoder, input))
}

fn report_failure(id: SessionId, worker: &Inbox<WorkerMessage>, failure: VehicleScreenFailure) {
    worker.post(WorkerMessage::VehicleScreenFailed { id, failure });
}

struct NormalPort {
    settings: DisplaySettings,
    windows: Option<VehicleWindows>,
    templated_app_maps: Option<TemplatedAppMaps>,
    wanted_maps: BTreeMap<TemplatedAppId, SessionToken>,
    look_sources: LookSources,
    vehicle_look_watch: Option<VehicleDataWatch>,
    look: VehicleLook,
    configuration: HostConfiguration,
    device: DeviceFollowing,
}

struct Port {
    id: SessionId,
    run_id: RunId,
    telemetry: VideoTelemetry,
    worker: Inbox<WorkerMessage>,
    commands: Commander,
    run: ScreenRun<Result<(), VehicleVideoError>, VehicleChange>,
    frames: AppFrames,
    changes: ScreenMessages<VehicleChange>,
    video: VehicleVideo,
    projection: Projection,
    frames_per_second: NonZeroU32,
    encoder: Option<Encoder>,
    encoder_generation: EncoderGeneration,
    chosen: ChosenEncoder,
    encoder_settings: EncoderSettings,
    due_times: FrameDueTimes,
    events: Inbox<RunMessage>,
    normal: Option<Box<NormalPort>>,
    epoch: Instant,
}

impl Port {
    fn change(&self, change: VehicleChange) {
        match self.changes.send(change) {
            Ok(())
            | Err(
                ScreenSendError::NotTaken
                | ScreenSendError::Send(view_messages::Error::SendMessage(_)),
            ) => {}
        }
    }

    fn show_video(&mut self, video: VehicleVideo) -> Result<(), VehicleVideoError> {
        let projection = Projection::new(video.clone()).map_err(VehicleVideoError::Density)?;
        VehicleDisplay::new(&projection, self.frames_per_second)
            .map_err(VehicleVideoError::LayoutSize)?
            .show_on(self.run.screen());
        self.video = video;
        self.projection = projection.clone();
        if self.normal.is_some() {
            self.change(VehicleChange::Video(projection));
            self.show_video_to_templated_apps();
        }
        Ok(())
    }

    fn show_video_to_templated_apps(&mut self) {
        if self.normal.is_none() {
            return;
        }
        self.show_templated_app_maps();
        self.tell_vehicle_display();
    }

    fn tell_vehicle_display(&self) {
        let Some(normal) = self.normal.as_deref() else {
            return;
        };
        let scheme = normal.look.color_scheme();
        match self.projection.vehicle_display(scheme) {
            Some(display) => {
                let shown = TemplatedAppMessage::Display {
                    id: self.id,
                    display,
                };
                self.worker.post(WorkerMessage::TemplatedApps(shown));
            }
            None => self.report(VehicleScreenFailure::NoVehicleDisplay),
        }
    }

    fn show_templated_apps(&mut self, shown: TemplatedAppsShown) {
        let Some(normal) = self.normal.as_deref_mut() else {
            return;
        };
        let TemplatedAppsShown { on_screen, maps } = shown;
        normal.wanted_maps = maps;
        self.change(VehicleChange::TemplatedApps(Box::new(on_screen)));
        self.show_templated_app_maps();
    }

    fn notify_templated_apps(&self, notices: Vec<HostNotice>) {
        if self.normal.is_none() {
            return;
        }
        for notice in notices {
            self.change(VehicleChange::TemplatedAppNotice(notice));
        }
    }

    fn show_templated_app_maps(&mut self) {
        let Some(normal) = self.normal.as_deref_mut() else {
            return;
        };
        let Some(maps) = &mut normal.templated_app_maps else {
            return;
        };
        let viewport = map_viewport(&self.video);
        let (changed, failures) = maps.show(&normal.wanted_maps, viewport);
        for failure in failures {
            self.report(VehicleScreenFailure::TemplatedAppMapSurface(failure));
        }
        self.tell_templated_app_maps(changed);
    }

    fn tell_templated_app_maps(&self, changed: Vec<(TemplatedAppId, Option<MapViewport>)>) {
        if !changed.is_empty() {
            let id = self.id;
            let shown = TemplatedAppMessage::MapsShown { id, changed };
            self.worker.post(WorkerMessage::TemplatedApps(shown));
        }
    }

    fn latch_templated_app_maps(&mut self) {
        let Some(maps) = self
            .normal
            .as_deref_mut()
            .and_then(|normal| normal.templated_app_maps.as_mut())
        else {
            return;
        };
        let Ok(LatchedMaps { frames, failures }) = maps.latch() else {
            return;
        };
        for (app, frame) in frames {
            self.change(VehicleChange::TemplatedAppMapFrame { app, frame });
        }
        for failure in failures {
            self.report(VehicleScreenFailure::TemplatedAppMapStream(failure));
        }
    }

    fn close_templated_app_maps(&mut self) {
        let Some(normal) = self.normal.as_deref_mut() else {
            return;
        };
        let Some(maps) = normal.templated_app_maps.take() else {
            return;
        };
        let ended: Vec<_> = (normal.wanted_maps.keys())
            .map(|app| (app.clone(), None))
            .collect();
        for failure in maps.close() {
            self.report(VehicleScreenFailure::TemplatedAppMapSurface(failure));
        }
        self.tell_templated_app_maps(ended);
    }

    fn show_offered(&mut self, offered: OfferedWindows) {
        let Some(windows) = self
            .normal
            .as_deref_mut()
            .and_then(|normal| normal.windows.as_mut())
        else {
            return;
        };
        let listed = windows.show(offered);
        self.change(VehicleChange::Offered(listed));
    }

    fn request_windows(&self, requests: Vec<WindowRequest<ProviderId>>) {
        if self
            .normal
            .as_deref()
            .is_some_and(|normal| normal.windows.is_some())
        {
            self.change(VehicleChange::WindowRequests(requests));
        }
    }

    fn wake_window(&mut self, window: ShellWindow<HostedApp>) {
        let Some(normal) = self.normal.as_deref_mut() else {
            return;
        };
        if TemplatedAppMaps::shows(&window) {
            if let Some(maps) = &mut normal.templated_app_maps {
                maps.wake(window);
            }
        } else if let Some(windows) = &mut normal.windows {
            windows.wake(window);
        }
    }

    fn touch_window(&mut self, window: &ShellWindow<HostedApp>, touch: WindowTouch) {
        let failure = self
            .normal
            .as_deref_mut()
            .and_then(|normal| normal.windows.as_mut())
            .and_then(|windows| windows.touch(window, touch));
        if let Some(failure) = failure {
            self.report(failure);
        }
    }

    fn pass_back(&mut self, window: &ShellWindow<HostedApp>) {
        let failure = self
            .normal
            .as_deref_mut()
            .and_then(|normal| normal.windows.as_mut())
            .and_then(|windows| windows.back(window));
        if let Some(failure) = failure {
            self.report(failure);
        }
    }

    fn end_activity(&mut self, emptied: DisplayEmptied) {
        let ended = self
            .normal
            .as_deref_mut()
            .and_then(|normal| normal.windows.as_mut())
            .and_then(|windows| windows.activity_ended(emptied));
        if let Some(activity) = ended {
            self.change(VehicleChange::ActivityEnded(activity));
        }
    }

    fn foreground_activity(&self, foregrounded: DisplayActivityForegrounded) {
        let foregrounded = self
            .normal
            .as_deref()
            .and_then(|normal| normal.windows.as_ref())
            .and_then(|windows| windows.activity_foregrounded(foregrounded));
        if let Some((activity, top_package)) = foregrounded {
            self.change(VehicleChange::ActivityForegrounded {
                activity,
                top_package,
            });
        }
    }

    fn discard_parked_activity(&mut self, activity: &ActivityName) {
        let failure = self
            .normal
            .as_deref_mut()
            .and_then(|normal| normal.windows.as_mut())
            .and_then(|windows| windows.discard_parked_activity(activity));
        if let Some(failure) = failure {
            self.report(failure);
        }
    }

    fn show_field(&self, report: FieldReport) {
        let display = report.display();
        let field = report.shows_field();
        let shown = self
            .normal
            .as_deref()
            .and_then(|normal| normal.windows.as_ref())
            .and_then(|windows| windows.field_shown(report));
        write_video_info(&format!(
            "a hosted activity on display {display} {} a text field, and {} window of the vehicle screen shows it",
            if field { "shows" } else { "hides" },
            if shown.is_some() { "a" } else { "no" },
        ));
        if let Some((window, field)) = shown {
            self.change(VehicleChange::TextField { window, field });
        }
    }

    fn show_projected_field(&self, shown: WindowTextField) {
        if self.normal.is_none() {
            return;
        }
        let window = shown.window.map_app(HostedApp::Projected);
        let field = shown.field;
        self.change(VehicleChange::TextField { window, field });
    }

    fn edit_field(&self, window: &ShellWindow<HostedApp>, field: FieldId, request: FieldRequest) {
        let failure = self
            .normal
            .as_deref()
            .and_then(|normal| normal.windows.as_ref())
            .and_then(|windows| windows.edit_field(window, field, request));
        if let Some(failure) = failure {
            self.report(failure);
        }
    }

    fn place_windows(&mut self, fit: &WindowFit) {
        let failures = self
            .normal
            .as_deref_mut()
            .and_then(|normal| normal.windows.as_mut())
            .map(|windows| windows.place(fit));
        for failure in failures.into_iter().flatten() {
            self.report(failure);
        }
    }

    fn latch_windows(&mut self) {
        let Some(windows) = self
            .normal
            .as_deref_mut()
            .and_then(|normal| normal.windows.as_mut())
        else {
            return;
        };
        let Ok(LatchedWindows { frames, failures }) = windows.latch() else {
            return;
        };
        for (window, frame) in frames {
            self.change(VehicleChange::WindowFrame { window, frame });
        }
        for failure in failures {
            self.report(VehicleScreenFailure::WindowStream(failure));
        }
    }

    fn close_windows(&mut self) {
        let closed = self
            .normal
            .as_deref_mut()
            .and_then(|normal| normal.windows.take())
            .map(VehicleWindows::close);
        for failure in closed.into_iter().flatten() {
            self.report(failure);
        }
    }

    fn follow_vehicle_look(&mut self) {
        if self
            .normal
            .as_deref_mut()
            .is_some_and(|normal| normal.look_sources.follow_vehicle())
        {
            self.show_look();
        }
    }

    fn follow_system_look(&mut self, change: SystemLookChange) {
        let Some(normal) = self.normal.as_deref_mut() else {
            return;
        };
        let failures = normal.look_sources.read_again(change);
        let themed_icons = (change == SystemLookChange::LauncherThemedIcons)
            .then(|| normal.look_sources.themed_icons());
        for failure in failures {
            self.report(failure);
        }
        if let Some(themed_icons) = themed_icons {
            self.change(VehicleChange::ThemedIcons(themed_icons));
        }
        self.show_look();
    }

    fn follow_device_status(&mut self, change: DeviceStatusChange) {
        let Some(normal) = self.normal.as_deref_mut() else {
            return;
        };
        let status = normal.device.follow(change);
        self.change(VehicleChange::DeviceStatus(status));
    }

    fn show_look(&mut self) {
        let Some(normal) = self.normal.as_deref_mut() else {
            return;
        };
        let look = normal.look_sources.look(&normal.settings);
        if look == normal.look {
            return;
        }
        let configuration = normal.look_sources.host_configuration(&look);
        if configuration != normal.configuration {
            self.run.host().configuration_changed(configuration.clone());
            normal.configuration = configuration;
        }
        let theme = look.theme();
        let failures = (normal.windows.as_mut()).map(|windows| windows.show_theme(&theme));
        normal.look = look.clone();
        for failure in failures.into_iter().flatten() {
            self.report(failure);
        }
        self.change(VehicleChange::Look(Box::new(look)));
        self.tell_vehicle_display();
    }

    fn report(&self, failure: VehicleScreenFailure) {
        report_failure(self.id, &self.worker, failure);
    }
}

impl RunPort for Port {
    type Error = VehicleVideoError;

    fn send(&mut self, command: VideoCommand) -> Result<Sent, VehicleVideoError> {
        let packet = sent_packet(&command);
        match self.commands.command(Command::new(command)) {
            Ok(reply) => {
                self.telemetry.log_sent(packet, reply.video);
                Ok(Sent::Writability(reply.video))
            }
            Err(error) if error.is_session_gone() => Ok(Sent::SessionEnded),
            Err(error) => Err(VehicleVideoError::Command(error)),
        }
    }

    fn draw(&mut self, _: Duration) -> Result<(), VehicleVideoError> {
        self.follow_vehicle_look();
        self.latch_windows();
        self.latch_templated_app_maps();
        self.telemetry.record_draw();
        self.frames.frame();
        Ok(())
    }

    fn request_key_frame(&mut self, reason: KeyFrameReason) -> Result<(), VehicleVideoError> {
        let Some(encoder) = &self.encoder else {
            return Ok(());
        };
        encoder
            .request_key_frame()
            .map_err(VehicleVideoError::RequestKeyFrame)?;
        self.telemetry.log_key_frame_requested(reason);
        Ok(())
    }

    fn request_redraw(&mut self) {
        self.change(VehicleChange::Redraw);
    }
}

const SCREEN_STOP_TIMEOUT: Duration = Duration::from_millis(250);

#[derive(Debug)]
struct VehicleScreenStopTimedOut {
    active_reapers: usize,
}

impl Display for VehicleScreenStopTimedOut {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "the vehicle screen thread did not exit within {} ms (active reapers: {})",
            SCREEN_STOP_TIMEOUT.as_millis(),
            self.active_reapers
        )
    }
}

impl StdError for VehicleScreenStopTimedOut {}

fn finish_vehicle_screen(
    run: ScreenRun<Result<(), VehicleVideoError>, VehicleChange>,
) -> Result<Result<(), VehicleVideoError>, VehicleVideoError> {
    let outcome =
        run.finish_bounded(
            SCREEN_STOP_TIMEOUT,
            "vehicle-screen-reaper",
            |result| match result {
                Ok(Ok(())) => {}
                Ok(Err(error)) => {
                    log_warning("the reaped vehicle screen ended with an error", &error);
                }
                Err(error) => {
                    log_warning("the reaped vehicle screen host failed", &error);
                }
            },
        );
    match outcome {
        ScreenFinish::Finished(result) => result.map_err(VehicleVideoError::Host),
        ScreenFinish::ReapedInBackground { active_reapers } => {
            log_warning(
                "the vehicle screen thread is blocked; reaping in background",
                &VehicleScreenStopTimedOut { active_reapers },
            );
            Err(VehicleVideoError::ScreenStopTimedOut(SCREEN_STOP_TIMEOUT))
        }
        ScreenFinish::ReaperLimitReached { active_reapers } => {
            log_warning(
                "the vehicle screen thread is blocked and background reaper limit was reached",
                &VehicleScreenStopTimedOut { active_reapers },
            );
            Err(VehicleVideoError::ScreenStopTimedOut(SCREEN_STOP_TIMEOUT))
        }
        ScreenFinish::ReaperStartFailed(error) => {
            log_warning(
                "the vehicle screen thread is blocked and its cleanup thread failed to start",
                &error,
            );
            Err(VehicleVideoError::ScreenStopTimedOut(SCREEN_STOP_TIMEOUT))
        }
    }
}

const VIDEO_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(5);
const FIRST_ENCODED_FRAMES_TO_LOG: u64 = 10;

const fn sent_packet(command: &VideoCommand) -> SentPacket {
    match command {
        VideoCommand::Frame { timestamp, bytes } => SentPacket::Frame {
            timestamp: *timestamp,
            bytes: bytes.len(),
        },
        VideoCommand::CodecConfiguration { bytes } => {
            SentPacket::CodecConfiguration { bytes: bytes.len() }
        }
    }
}

#[derive(Clone, Copy)]
enum SentPacket {
    Frame { timestamp: Duration, bytes: usize },
    CodecConfiguration { bytes: usize },
}

struct VideoTelemetry {
    id: SessionId,
    run_id: RunId,
    writability: Writability,
    draws_requested: u64,
    view_frames_drawn: FrameCounter,
    encoded_frames: u64,
    sent_frames: u64,
    acks_received: FrameCounter,
    last_heartbeat: Instant,
}

impl VideoTelemetry {
    fn new(
        id: SessionId,
        run_id: RunId,
        writability: Writability,
        view_frames_drawn: FrameCounter,
        acks_received: FrameCounter,
    ) -> Self {
        Self {
            id,
            run_id,
            writability,
            draws_requested: 0,
            view_frames_drawn,
            encoded_frames: 0,
            sent_frames: 0,
            acks_received,
            last_heartbeat: Instant::now(),
        }
    }

    fn log_started(
        &self,
        codec: VideoCodec,
        frame: PixelSize,
        frames_per_second: NonZeroU32,
        bitrate: u32,
    ) {
        write_video_info(&format!(
            "session {} run {} started video encoder (codec={codec:?}, {}x{}@{}fps, \
             bitrate={bitrate})",
            self.id.as_u64(),
            self.run_id.as_u64(),
            frame.width,
            frame.height,
            frames_per_second.get()
        ));
    }

    fn log_encoded(&mut self, output: &EncoderOutput) {
        match &output.command {
            VideoCommand::CodecConfiguration { bytes } => {
                write_video_info(&format!(
                    "session {} run {} encoded video codec configuration ({} bytes, \
                     writability={:?})",
                    self.id.as_u64(),
                    self.run_id.as_u64(),
                    bytes.len(),
                    self.writability
                ));
            }
            VideoCommand::Frame { timestamp, bytes } => {
                self.encoded_frames = self.encoded_frames.saturating_add(1);
                if self.encoded_frames <= FIRST_ENCODED_FRAMES_TO_LOG || output.key_frame {
                    write_video_info(&format!(
                        "session {} run {} encoded video frame #{} ({} bytes, key_frame={}, \
                         pts={}us, writability={:?})",
                        self.id.as_u64(),
                        self.run_id.as_u64(),
                        self.encoded_frames,
                        bytes.len(),
                        output.key_frame,
                        timestamp.as_micros(),
                        self.writability
                    ));
                }
            }
        }
    }

    fn log_sent(&mut self, packet: SentPacket, writability: Writability) {
        self.writability = writability;
        match packet {
            SentPacket::CodecConfiguration { bytes } => {
                write_video_info(&format!(
                    "session {} run {} sent video codec configuration ({bytes} bytes, \
                     writability={writability:?})",
                    self.id.as_u64(),
                    self.run_id.as_u64()
                ));
            }
            SentPacket::Frame { timestamp, bytes } => {
                self.sent_frames = self.sent_frames.saturating_add(1);
                if self.sent_frames == 1 {
                    write_video_info(&format!(
                        "session {} run {} sent first encoded video frame ({bytes} bytes, \
                         pts={}us, writability={writability:?})",
                        self.id.as_u64(),
                        self.run_id.as_u64(),
                        timestamp.as_micros()
                    ));
                }
            }
        }
    }

    fn log_key_frame_requested(&self, reason: KeyFrameReason) {
        write_video_info(&format!(
            "session {} run {} requested encoder key frame (reason={reason:?})",
            self.id.as_u64(),
            self.run_id.as_u64()
        ));
    }

    const fn record_draw(&mut self) {
        self.draws_requested = self.draws_requested.saturating_add(1);
    }

    const fn set_writability(&mut self, writability: Writability) {
        self.writability = writability;
    }

    fn until_heartbeat(&self) -> Duration {
        VIDEO_HEARTBEAT_INTERVAL.saturating_sub(self.last_heartbeat.elapsed())
    }

    fn maybe_log_heartbeat(&mut self) {
        if self.last_heartbeat.elapsed() < VIDEO_HEARTBEAT_INTERVAL {
            return;
        }
        self.last_heartbeat = Instant::now();
        let view_frames_drawn = self.view_frames_drawn.count();
        write_video_info(&format!(
            "session {} run {} video heartbeat: draws_requested={}, view_frames_drawn={}, \
             encoded_frames={}, sent_frames={}, acks_received={}, writability={:?}",
            self.id.as_u64(),
            self.run_id.as_u64(),
            self.draws_requested,
            view_frames_drawn,
            self.encoded_frames,
            self.sent_frames,
            self.acks_received.count(),
            self.writability
        ));
        if self.writability == Writability::Writable
            && self.draws_requested > 0
            && view_frames_drawn == 0
        {
            write_video_warning(&format!(
                "session {} run {} video renderer produced no frames while writable \
                 (draws_requested={}, encoded_frames={}, sent_frames={})",
                self.id.as_u64(),
                self.run_id.as_u64(),
                self.draws_requested,
                self.encoded_frames,
                self.sent_frames
            ));
        }
    }

    fn log_exited(&self, failures: &[VehicleVideoError]) {
        let view_frames_drawn = self.view_frames_drawn.count();
        let status = if failures.is_empty() {
            "ok".to_owned()
        } else {
            failures
                .iter()
                .map(|failure| CauseChain(failure).to_string())
                .collect::<Vec<_>>()
                .join("; ")
        };
        if failures.is_empty() && self.draws_requested > 0 && view_frames_drawn == 0 {
            write_video_warning(&format!(
                "session {} run {} video run exited without any rendered view frames \
                 (draws_requested={}, encoded_frames={}, sent_frames={}, writability={:?})",
                self.id.as_u64(),
                self.run_id.as_u64(),
                self.draws_requested,
                self.encoded_frames,
                self.sent_frames,
                self.writability
            ));
        }
        write_video_info(&format!(
            "session {} run {} video run exited ({status}; draws_requested={}, \
             view_frames_drawn={view_frames_drawn}, encoded_frames={}, sent_frames={}, \
             acks_received={}, writability={:?})",
            self.id.as_u64(),
            self.run_id.as_u64(),
            self.draws_requested,
            self.encoded_frames,
            self.sent_frames,
            self.acks_received.count(),
            self.writability
        ));
    }
}

fn write_video_info(message: &str) {
    if let Err(error) = write_log(Priority::Info, LOG_TAG, message) {
        log_warning("cannot write video run log", &error);
    }
}

fn write_video_warning(message: &str) {
    if let Err(error) = write_log(Priority::Warning, LOG_TAG, message) {
        log_warning("cannot write video run warning log", &error);
    }
}

fn map_viewport(video: &VehicleVideo) -> MapViewport {
    let content = video.content();
    MapViewport {
        width: content.width,
        height: content.height,
        dpi: video.dpi().get(),
        visible_area: None,
    }
}
