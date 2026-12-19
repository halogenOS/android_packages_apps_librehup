// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, BTreeSet};
use std::num::{NonZeroUsize, TryFromIntError};
use std::sync::mpsc::{Receiver, RecvError, RecvTimeoutError};
use std::thread::{self, JoinHandle};

use librehup_aap_session::Command;
use librehup_aosp_host::clock::monotonic_now;
use librehup_aosp_host::{Reply, worker_result};
use librehup_aosp_hosted_apps::PlatformBinder;
use librehup_aosp_hosted_audio::{
    AppAudioCall, MappedRing, PlatformAudio, observe, ring_memory, system_page_size,
};
use librehup_aospcustom_direct_outputs::{DeviceOutputs, MappedOutputEvent};
use librehup_audio_convert::{ResamplerUnaddressable, VehicleFormatConverter};
use librehup_hosted_apps::{BindingId, HostedApps, Link};
use librehup_hosted_audio::{
    AudioCall, Capture, CaptureActivity, CaptureRefusal, CapturedAudioDropped, PcmFormat,
    RingMemory, Source, StreamFailure, StreamId, VehicleAudioChannel,
};
use librehup_projection_api::SessionId;
use librehup_vehicle_audio::{AudioPort, HostedAudioRelay, VehicleAudioUpdate};

use crate::inbox::{Inbox, WorkerStopped};
use crate::vehicle_services::Commander;
use crate::worker::WorkerMessage;
use crate::{HostedAudioFailure, InstallError, PlaybackCaptureFailure};

type Relay = HostedAudioRelay<MappedRing, VehicleFormatConverter, VehiclePort>;

enum AudioMessage {
    App(AppAudioCall),
    Vehicle {
        session: SessionId,
        update: VehicleAudioUpdate,
    },
    Apps(BTreeSet<BindingId>),
    Connected {
        session: SessionId,
        port: VehiclePort,
    },
    Disconnected(SessionId, Reply<()>),
    Capture {
        channel: VehicleAudioChannel,
        format: PcmFormat,
        chunk_bytes: NonZeroUsize,
        activity: CaptureActivity,
        reply: Reply<Result<Capture, CaptureRefusal>>,
    },
    CaptureStopped {
        channel: VehicleAudioChannel,
        stream: StreamId,
    },
    CaptureActive {
        channel: VehicleAudioChannel,
        stream: StreamId,
        active: bool,
    },
    ResumeCapture(SessionId),
    DirectOutput(MappedOutputEvent),
}

pub(crate) struct AudioThread {
    messages: Inbox<AudioMessage>,
    worker: Inbox<WorkerMessage>,
    _thread: JoinHandle<()>,
}

impl AudioThread {
    pub(crate) fn start(worker: Inbox<WorkerMessage>) -> Result<Self, InstallError> {
        let memory = ring_memory(system_page_size().ok_or(InstallError::NoPageSize)?);
        let (messages, received) = Inbox::new();
        let calls = messages.clone();
        observe(move |call| calls.post(AudioMessage::App(call))).map_err(InstallError::Observer)?;
        let outputs = messages.clone();
        librehup_aospcustom_direct_outputs::observe(move |event| {
            outputs.post(AudioMessage::DirectOutput(event));
        })
        .map_err(InstallError::Observer)?;
        let stopped = worker.clone();
        let thread = thread::Builder::new()
            .name("hosted-audio".to_owned())
            .spawn(move || {
                let failure = match worker_result(|| run(&received, memory, &stopped)) {
                    Ok(Ok(())) => return,
                    Ok(Err(error)) => HostedAudioFailure::Clock(error),
                    Err(_) => HostedAudioFailure::Stopped,
                };
                stopped.post(WorkerMessage::HostedAudioFailed(failure));
            })
            .map_err(InstallError::StartAudio)?;
        Ok(Self {
            messages,
            worker,
            _thread: thread,
        })
    }

    pub(crate) fn connect(
        &self,
        session: SessionId,
        commands: Commander,
        binder: &PlatformBinder,
    ) -> Result<(), HostedAudioFailure> {
        let platform = PlatformAudio::new(binder).map_err(HostedAudioFailure::Platform)?;
        let port = VehiclePort {
            commands,
            platform,
            worker: self.worker.clone(),
        };
        self.messages
            .post(AudioMessage::Connected { session, port });
        Ok(())
    }

    pub(crate) fn disconnect(&self, session: SessionId) {
        let _stopped_thread_tells_the_apps_nothing = self
            .messages
            .ask(|done| AudioMessage::Disconnected(session, done));
    }

    pub(crate) fn capture(
        &self,
        channel: VehicleAudioChannel,
        format: PcmFormat,
        chunk_bytes: NonZeroUsize,
        activity: CaptureActivity,
    ) -> Result<Result<Capture, CaptureRefusal>, WorkerStopped> {
        self.messages.ask(|reply| AudioMessage::Capture {
            channel,
            format,
            chunk_bytes,
            activity,
            reply,
        })
    }

    pub(crate) fn close_capture(&self, channel: VehicleAudioChannel, stream: StreamId) {
        self.messages
            .post(AudioMessage::CaptureStopped { channel, stream });
    }

    pub(crate) fn capture_active(
        &self,
        channel: VehicleAudioChannel,
        stream: StreamId,
        active: bool,
    ) {
        self.messages.post(AudioMessage::CaptureActive {
            channel,
            stream,
            active,
        });
    }

    pub(crate) fn resume_capture(&self, session: SessionId) {
        self.messages.post(AudioMessage::ResumeCapture(session));
    }

    pub(crate) fn follow(&self, session: SessionId, update: VehicleAudioUpdate) {
        self.messages
            .post(AudioMessage::Vehicle { session, update });
    }

    pub(crate) fn follow_apps(&self, apps: &HostedApps<PlatformBinder>) {
        let attached = apps
            .apps()
            .filter_map(|(_, link)| match link {
                Link::Attached { binding, .. } => Some(*binding),
                Link::Binding(_)
                | Link::Attaching { .. }
                | Link::Restarting(_)
                | Link::Refused(_) => None,
            })
            .collect();
        self.messages.post(AudioMessage::Apps(attached));
    }
}

fn run(
    received: &Receiver<AudioMessage>,
    memory: RingMemory,
    worker: &Inbox<WorkerMessage>,
) -> Result<(), TryFromIntError> {
    let mut audio = Relay::new(memory);
    let mut outputs: BTreeMap<VehicleAudioChannel, DeviceOutputs<_>> = VehicleAudioChannel::ALL
        .into_iter()
        .map(|channel| (channel, DeviceOutputs::new()))
        .collect();
    loop {
        let deadline = outputs
            .values()
            .map(DeviceOutputs::deadline)
            .chain([audio.deadline()])
            .flatten()
            .min();
        let message = match deadline {
            Some(at) => match received.recv_timeout(at.saturating_sub(monotonic_now()?)) {
                Ok(message) => Some(message),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            },
            None => match received.recv() {
                Ok(message) => Some(message),
                Err(RecvError) => return Ok(()),
            },
        };
        let now = monotonic_now()?;
        let apps = VehicleAudioChannel::Media;
        match message {
            Some(AudioMessage::App(call)) => call.record(audio.audio(apps), now),
            Some(AudioMessage::Vehicle { session, update }) => audio.vehicle(session, update, now),
            Some(AudioMessage::Apps(attached)) => audio.audio(apps).follow(&attached, now),
            Some(AudioMessage::Connected { session, port }) => {
                match port.platform.attach_until_thread_ends() {
                    Ok(()) => audio.connect(session, port, now),
                    Err(error) => port.post(HostedAudioFailure::AttachThread(error)),
                }
            }
            Some(AudioMessage::Disconnected(session, done)) => {
                audio.disconnect(session, now);
                done.send(());
            }
            Some(AudioMessage::Capture {
                channel,
                format,
                chunk_bytes,
                activity,
                reply,
            }) => reply.send(
                audio
                    .audio(channel)
                    .capture(format, chunk_bytes, activity, now),
            ),
            Some(AudioMessage::CaptureStopped { channel, stream }) => {
                audio.audio(channel).close_capture(stream, now);
            }
            Some(AudioMessage::CaptureActive {
                channel,
                stream,
                active,
            }) => audio.audio(channel).capture_active(stream, active, now),
            Some(AudioMessage::ResumeCapture(session)) => audio.resume_capture(session, now),
            Some(AudioMessage::DirectOutput(event)) => {
                let channel = event.channel();
                if let Some(outputs) = outputs.get_mut(&channel)
                    && let Err(error) = event.record(outputs, audio.audio(channel), now)
                {
                    worker.post(WorkerMessage::PlaybackCaptureFailed(
                        PlaybackCaptureFailure::PlayDirectOutput(error),
                    ));
                }
            }
            None => {}
        }
        audio.run(now);
        for (channel, outputs) in &mut outputs {
            outputs.consume_due(audio.audio(*channel), now);
        }
    }
}

struct VehiclePort {
    commands: Commander,
    platform: PlatformAudio,
    worker: Inbox<WorkerMessage>,
}

impl VehiclePort {
    fn post(&self, failure: HostedAudioFailure) {
        self.worker.post(WorkerMessage::HostedAudioFailed(failure));
    }
}

impl AudioPort<ResamplerUnaddressable> for VehiclePort {
    fn command(&mut self, command: Command) -> bool {
        match self.commands.command(command) {
            Ok(_audio_has_no_video_to_report) => true,
            Err(error) if error.is_session_gone() => false,
            Err(error) => {
                self.post(HostedAudioFailure::Command(error));
                false
            }
        }
    }

    fn tell(&mut self, binding: BindingId, call: AudioCall) {
        if let Err(error) = self.platform.tell(binding, call) {
            self.post(HostedAudioFailure::Tell(error));
        }
    }

    fn report(&mut self, failure: StreamFailure<ResamplerUnaddressable>) {
        match failure.source {
            Source::DeviceOutput(_) => self.worker.post(WorkerMessage::PlaybackCaptureFailed(
                PlaybackCaptureFailure::DirectOutputStream(failure),
            )),
            Source::App(_) | Source::OtherDeviceApps => {
                self.post(HostedAudioFailure::Stream(failure));
            }
        }
    }

    fn report_dropped(&mut self, dropped: CapturedAudioDropped) {
        self.worker.post(WorkerMessage::PlaybackCaptureFailed(
            PlaybackCaptureFailure::Dropped(dropped),
        ));
    }
}
