// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::thread::{self, JoinHandle};

use librehup_aosp_host::{WorkerStopped, worker_result};
use librehup_aosp_permissions::current_abilities;
use librehup_aosp_playback_capture::{
    AnsweredScreen, AskId, AudioPath, CaptureAction, CaptureEnd, CaptureFlow, CaptureRecord,
    ConsentError, ConsentFollowUp, ConsentScreen, EndedCapture, OpenedScreen, PlaybackCapture,
    ProjectionAnswer, ProjectionConsent, ReadSize, ScreenHandle, capture_format, post_offer,
    remove_offer, restore_media_volume,
};
use librehup_aospcustom_direct_outputs::{DirectOutputs, OutputDeviceName, direct_outputs_api};
use librehup_aosppriv_audio_policy::{PlaybackReport, Reroute, rerouted_activity};
use librehup_hosted_audio::{
    Capture, CaptureActivity, PcmFormat, VehicleAudioChannel, VehicleFormat,
};
use librehup_language::Language;
use librehup_media_core::MediaAction;
use librehup_projection_api::SessionId;
use librehup_vehicle_memory::VehicleName;

use crate::PlaybackCaptureFailure;
use crate::audio_thread::AudioThread;
use crate::inbox::Inbox;
use crate::media_volume_file::MediaVolumeFile;
use crate::no_longer_asked_file::{NoLongerAskedError, NoLongerAskedFile};
use crate::storage::StorageError;
use crate::words::{Words, device_words};
use crate::worker::WorkerMessage;

pub(crate) enum ConsentOutcome {
    Answered(ProjectionAnswer),
    Failed(ConsentError<NoLongerAskedError>),
    Stopped,
}

pub(crate) struct CaptureStores {
    media_volume: MediaVolumeFile,
    no_longer_asked: NoLongerAskedFile,
}

impl CaptureStores {
    pub(crate) fn locate() -> Result<Self, StorageError> {
        Ok(Self {
            media_volume: MediaVolumeFile::locate()?,
            no_longer_asked: NoLongerAskedFile::locate()?,
        })
    }
}

pub(crate) struct OtherAppsAudio {
    flow: CaptureFlow<SessionId>,
    stores: Option<CaptureStores>,
    askers: BTreeMap<AskId, Asker>,
    consent: Option<ProjectionConsent>,
    running: Option<PlaybackCapture<MediaVolumeFile>>,
    direct_outputs: BTreeMap<VehicleAudioChannel, DirectOutputs>,
    reroutes: BTreeMap<VehicleAudioChannel, Reroute>,
    vehicle_name: Option<(SessionId, VehicleName)>,
    worker: Inbox<WorkerMessage>,
}

struct Asker {
    screen: ScreenHandle,
    thread: JoinHandle<()>,
}

impl OtherAppsAudio {
    pub(crate) fn new(worker: Inbox<WorkerMessage>) -> Self {
        Self {
            flow: CaptureFlow::default(),
            stores: None,
            askers: BTreeMap::new(),
            consent: None,
            running: None,
            direct_outputs: BTreeMap::new(),
            reroutes: BTreeMap::new(),
            vehicle_name: None,
            worker,
        }
    }

    pub(crate) fn vehicle_started(
        &mut self,
        session: SessionId,
        vehicle_name: Option<VehicleName>,
    ) {
        self.vehicle_name = vehicle_name.map(|name| (session, name));
    }

    pub(crate) fn launched(
        &mut self,
        stores: Result<CaptureStores, StorageError>,
        audio: &AudioThread,
    ) {
        match stores {
            Ok(stores) => self.open_stores(stores),
            Err(error) => self.report(PlaybackCaptureFailure::LocateFiles(error)),
        }
        let actions = self.flow.launched();
        self.carry_out(actions, audio);
    }

    pub(crate) fn vehicle_channel_ready(
        &mut self,
        session: SessionId,
        channel: VehicleAudioChannel,
        vehicle: VehicleFormat,
        audio: &AudioThread,
    ) {
        match current_audio_path() {
            Ok(path) => {
                let actions = self
                    .flow
                    .vehicle_channel_ready(session, channel, vehicle, path);
                self.carry_out(actions, audio);
            }
            Err(failure) => self.report(failure),
        }
    }

    pub(crate) fn vehicle_channel_ended(
        &mut self,
        session: SessionId,
        channel: VehicleAudioChannel,
        audio: &AudioThread,
    ) {
        let actions = self.flow.vehicle_channel_ended(session, channel);
        self.carry_out(actions, audio);
    }

    pub(crate) fn vehicle_ended(&mut self, session: SessionId, audio: &AudioThread) {
        if self
            .vehicle_name
            .as_ref()
            .is_some_and(|(active, _)| *active == session)
        {
            self.vehicle_name = None;
        }
        let actions = self.flow.vehicle_ended(session);
        self.carry_out(actions, audio);
    }

    pub(crate) fn media_requested(
        &self,
        session: SessionId,
        wanted: MediaAction,
        audio: &AudioThread,
    ) {
        let media = VehicleAudioChannel::Media;
        let plays_other_apps = self.running.is_some()
            || self.reroutes.contains_key(&media)
            || self.direct_outputs.contains_key(&media);
        if plays_other_apps && matches!(wanted, MediaAction::Play | MediaAction::PlayPause) {
            audio.resume_capture(session);
        }
    }

    pub(crate) fn playback_reported(&mut self, report: PlaybackReport, audio: &AudioThread) {
        for reroute in self.reroutes.values_mut() {
            if let Some(active) = reroute.follow(report) {
                audio.capture_active(reroute.channel(), reroute.stream(), active);
            }
        }
    }

    pub(crate) fn consent_opened(&mut self, screen: ConsentScreen, audio: &AudioThread) {
        match self.flow.consent_opened() {
            OpenedScreen::Ask(ask) => match self.ask(ask, screen) {
                Ok(asker) => self.askers.extend([(ask, asker)]),
                Err(failure) => {
                    self.flow.consent_failed(ask);
                    self.report(failure);
                }
            },
            OpenedScreen::Close(actions) => {
                drop(screen);
                self.carry_out(actions, audio);
            }
        }
    }

    pub(crate) fn consent_answered(
        &mut self,
        ask: AskId,
        screen: ConsentScreen,
        outcome: ConsentOutcome,
        audio: &AudioThread,
    ) {
        if let Some(asker) = self.askers.remove(&ask)
            && asker.thread.join().is_err()
        {
            self.report(PlaybackCaptureFailure::AskingStopped);
        }
        match outcome {
            ConsentOutcome::Answered(answer) => {
                let ConsentFollowUp {
                    screen: answered,
                    actions,
                } = self.flow.consent_answered(ask, answer.answer());
                self.consent = match answer {
                    ProjectionAnswer::Given(consent)
                        if actions.contains(&CaptureAction::StartCapture) =>
                    {
                        Some(consent)
                    }
                    ProjectionAnswer::Given(_) | ProjectionAnswer::Refused(_) => None,
                };
                self.carry_out(actions, audio);
                match answered {
                    AnsweredScreen::Close => drop(screen),
                    AnsweredScreen::OpenAppSettings => self.reported(
                        screen
                            .handle()
                            .open_app_settings()
                            .map_err(PlaybackCaptureFailure::OpenAppSettings),
                    ),
                }
            }
            ConsentOutcome::Failed(error) => {
                self.flow.consent_failed(ask);
                self.report(PlaybackCaptureFailure::Consent(error));
            }
            ConsentOutcome::Stopped => {
                self.flow.consent_failed(ask);
                self.report(PlaybackCaptureFailure::AskingStopped);
            }
        }
    }

    pub(crate) fn capture_ended(&mut self, ended: EndedCapture, audio: &AudioThread) {
        let EndedCapture { stream, end } = ended;
        if let CaptureEnd::Java(error) = end {
            self.report(PlaybackCaptureFailure::Read(error));
        }
        let actions = self.flow.capture_ended(stream);
        self.carry_out(actions, audio);
    }

    pub(crate) fn reroute_ended(
        &mut self,
        channel: VehicleAudioChannel,
        ended: EndedCapture,
        audio: &AudioThread,
    ) {
        let EndedCapture { stream, end } = ended;
        if self
            .reroutes
            .get(&channel)
            .is_none_or(|reroute| reroute.stream() != stream)
        {
            return;
        }
        self.stop_reroute(channel, audio);
        self.flow.diversion_ended(channel);
        if !matches!(end, CaptureEnd::StreamEnded(_)) {
            self.report(PlaybackCaptureFailure::RerouteEnded { channel, end });
        }
    }

    fn register_direct_outputs(&mut self, channel: VehicleAudioChannel, vehicle: VehicleFormat) {
        drop(self.direct_outputs.remove(&channel));
        let mut language_error = None;
        let preferred = self.vehicle_name.as_ref().map(|(_, name)| name.as_str());
        let device_name = OutputDeviceName::new_or_fallback(preferred, || {
            let words = match device_words() {
                Ok(words) => words,
                Err(error) => {
                    language_error = Some(error);
                    Words::of(Language::FALLBACK)
                }
            };
            words.audio_output_device
        });
        if let Some(error) = language_error {
            self.report(PlaybackCaptureFailure::ReadDeviceNameLanguage(error));
        }
        let device_name = match device_name {
            Ok(name) => name,
            Err(error) => {
                self.report(PlaybackCaptureFailure::DirectOutputDeviceName(error));
                return;
            }
        };
        match DirectOutputs::register(vehicle, channel, &device_name) {
            Ok(registered) => {
                self.direct_outputs.extend([(channel, registered)]);
            }
            Err(error) => self.report(PlaybackCaptureFailure::RegisterDirectOutputs(error)),
        }
    }

    fn reroute(&mut self, channel: VehicleAudioChannel, audio: &AudioThread) {
        self.stop_reroute(channel, audio);
        let format = capture_format();
        match start_reroute(channel, format, audio, self.worker.clone()) {
            Ok(reroute) => {
                self.reroutes.extend([(channel, reroute)]);
            }
            Err(failure) => {
                self.flow.diversion_ended(channel);
                self.report(failure);
            }
        }
    }

    fn stop_reroute(&mut self, channel: VehicleAudioChannel, audio: &AudioThread) {
        if let Some(reroute) = self.reroutes.remove(&channel) {
            let stream = reroute.stream();
            drop(reroute);
            audio.close_capture(channel, stream);
        }
    }

    fn open_stores(&mut self, mut stores: CaptureStores) {
        if self.running.is_none() {
            self.reported(
                restore_media_volume(&mut stores.media_volume)
                    .map_err(PlaybackCaptureFailure::RestoreVolume),
            );
        }
        self.stores = Some(stores);
    }

    fn ask(&mut self, ask: AskId, screen: ConsentScreen) -> Result<Asker, PlaybackCaptureFailure> {
        let shared = screen
            .handle()
            .share()
            .map_err(PlaybackCaptureFailure::ShareScreen)?;
        let mut no_longer_asked = self.stores()?.no_longer_asked.clone();
        let answers = self.worker.clone();
        let thread = thread::Builder::new()
            .name("capture consent".into())
            .spawn(move || {
                let outcome = match worker_result(|| screen.ask(&mut no_longer_asked)) {
                    Ok(Ok(answer)) => ConsentOutcome::Answered(answer),
                    Ok(Err(error)) => ConsentOutcome::Failed(error),
                    Err(WorkerStopped) => ConsentOutcome::Stopped,
                };
                answers.post(WorkerMessage::CaptureConsentAnswered {
                    ask,
                    screen,
                    outcome,
                });
            })
            .map_err(PlaybackCaptureFailure::StartAsking)?;
        Ok(Asker {
            screen: shared,
            thread,
        })
    }

    fn carry_out(&mut self, actions: Vec<CaptureAction>, audio: &AudioThread) {
        for action in actions {
            match action {
                CaptureAction::ShowOffer => {
                    let shown = self.stores().and_then(|stores| {
                        post_offer(&mut stores.no_longer_asked)
                            .map_err(PlaybackCaptureFailure::ShowOffer)
                    });
                    self.reported(shown);
                }
                CaptureAction::RemoveOffer => {
                    self.reported(remove_offer().map_err(PlaybackCaptureFailure::RemoveOffer));
                }
                CaptureAction::CloseAskedScreen => {
                    for asker in self.askers.values() {
                        self.reported(
                            asker
                                .screen
                                .close()
                                .map_err(PlaybackCaptureFailure::CloseScreen),
                        );
                    }
                }
                CaptureAction::StartCapture => {
                    if let Some(consent) = self.consent.take() {
                        let actions = self.start(consent, audio);
                        self.carry_out(actions, audio);
                    }
                }
                CaptureAction::StopCapture(stream) => {
                    self.running = None;
                    audio.close_capture(VehicleAudioChannel::Media, stream);
                }
                CaptureAction::UseDirectOutputs { channel, vehicle } => {
                    self.register_direct_outputs(channel, vehicle);
                }
                CaptureAction::StopDirectOutputs(channel) => {
                    drop(self.direct_outputs.remove(&channel));
                }
                CaptureAction::Reroute(channel) => self.reroute(channel, audio),
                CaptureAction::StopReroute(channel) => self.stop_reroute(channel, audio),
            }
        }
    }

    fn start(&mut self, consent: ProjectionConsent, audio: &AudioThread) -> Vec<CaptureAction> {
        let (record, capture) = match open_capture(consent, audio) {
            Ok(opened) => opened,
            Err(failure) => {
                self.report(failure);
                return self.flow.capture_start_failed(None);
            }
        };
        let stream = capture.stream;
        let worker = self.worker.clone();
        let ended = move |ended| worker.post(WorkerMessage::CaptureEnded(ended));
        let started = self.stores().and_then(|stores| {
            record
                .start(capture, stores.media_volume.clone(), ended)
                .map_err(PlaybackCaptureFailure::Start)
        });
        match started {
            Ok(running) => {
                self.running = Some(running);
                self.flow.capture_started(stream)
            }
            Err(failure) => {
                self.report(failure);
                self.flow.capture_start_failed(Some(stream))
            }
        }
    }

    fn stores(&mut self) -> Result<&mut CaptureStores, PlaybackCaptureFailure> {
        self.stores
            .as_mut()
            .ok_or(PlaybackCaptureFailure::FilesNotLocated)
    }

    fn reported(&self, result: Result<(), PlaybackCaptureFailure>) {
        if let Err(failure) = result {
            self.report(failure);
        }
    }

    fn report(&self, failure: PlaybackCaptureFailure) {
        self.worker
            .post(WorkerMessage::PlaybackCaptureFailed(failure));
    }
}

fn current_audio_path() -> Result<AudioPath, PlaybackCaptureFailure> {
    let abilities = current_abilities().map_err(PlaybackCaptureFailure::AudioPath)?;
    AudioPath::choose(abilities, || {
        direct_outputs_api().map_err(PlaybackCaptureFailure::DirectOutputsApi)
    })
}

fn open_capture(
    consent: ProjectionConsent,
    audio: &AudioThread,
) -> Result<(CaptureRecord, Capture), PlaybackCaptureFailure> {
    let format = capture_format();
    let record = CaptureRecord::open(consent, format).map_err(PlaybackCaptureFailure::Open)?;
    let capture = open_stream(
        audio,
        VehicleAudioChannel::Media,
        format,
        record.chunk_bytes(),
        CaptureActivity::Continuous,
    )?;
    Ok((record, capture))
}

fn start_reroute(
    channel: VehicleAudioChannel,
    format: PcmFormat,
    audio: &AudioThread,
    worker: Inbox<WorkerMessage>,
) -> Result<Reroute, PlaybackCaptureFailure> {
    let read_size = ReadSize::packet(format).map_err(PlaybackCaptureFailure::RerouteReadSize)?;
    let capture = open_stream(
        audio,
        channel,
        format,
        read_size.chunk_bytes(),
        rerouted_activity(format),
    )?;
    let stream = capture.stream;
    let ended = move |ended| worker.post(WorkerMessage::RerouteEnded { channel, ended });
    Reroute::start(channel, format, read_size, capture, ended).map_err(|error| {
        audio.close_capture(channel, stream);
        PlaybackCaptureFailure::Reroute { channel, error }
    })
}

fn open_stream(
    audio: &AudioThread,
    channel: VehicleAudioChannel,
    format: PcmFormat,
    chunk_bytes: NonZeroUsize,
    activity: CaptureActivity,
) -> Result<Capture, PlaybackCaptureFailure> {
    audio
        .capture(channel, format, chunk_bytes, activity)
        .map_err(|_| PlaybackCaptureFailure::AudioStopped)?
        .map_err(PlaybackCaptureFailure::Refused)
}
