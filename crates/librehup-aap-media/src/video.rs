// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_protocol::{ChannelId, Message, Offer, Outbox, Service};
use librehup_aap_registry::{ServiceCommand, ServiceEvent};
use prost::Message as _;

use crate::display::Display;
use crate::stream::{Configuration, MediaError, Stage, Stream, Writability};
use crate::video_error::{NoVideoSink, VideoError};
use crate::wire::{
    self, CONFIG, Channel, Output, UPDATE_UI_CONFIG_REPLY, UPDATE_UI_CONFIG_REQUEST,
    UpdateUiConfig, VIDEO_FOCUS, VIDEO_FOCUS_REQUEST, VideoConfiguration, VideoFocus,
    VideoFocusRequest,
};
use crate::{VideoCodec, VideoOffer};

const VIDEO_SESSION: i32 = 0;
const INITIAL_FOCUS_WAIT: Duration = Duration::from_millis(1_000);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VideoFocusMode {
    Projected,
    Native,
    NativeTransient,
    ProjectedWithoutInput,
    Unknown(i32),
}

impl VideoFocusMode {
    const fn from_wire(value: i32) -> Self {
        match value {
            1 => Self::Projected,
            2 => Self::Native,
            3 => Self::NativeTransient,
            4 => Self::ProjectedWithoutInput,
            value => Self::Unknown(value),
        }
    }

    const fn wire_value(self) -> i32 {
        match self {
            Self::Projected => 1,
            Self::Native => 2,
            Self::NativeTransient => 3,
            Self::ProjectedWithoutInput => 4,
            Self::Unknown(value) => value,
        }
    }

    #[must_use]
    pub const fn holds_focus(self) -> Option<bool> {
        match self {
            Self::Projected | Self::ProjectedWithoutInput => Some(true),
            Self::Native | Self::NativeTransient => Some(false),
            Self::Unknown(_) => None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VideoCommand {
    Frame { timestamp: Duration, bytes: Vec<u8> },
    CodecConfiguration { bytes: Vec<u8> },
}

impl ServiceCommand for VideoCommand {
    const SERVICE: &'static str = "video sink";
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UiConfigRejection {
    MissingUiConfig,
    BeforeVideoConfiguration,
    ThemeChange,
    Undecodable,
    OutsideFrame,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VideoEvent {
    OpenRefused,
    DisplayChanged(Display),
    FocusReported {
        mode: VideoFocusMode,
        unsolicited: Option<bool>,
    },
    WritabilityChanged(Writability),
    FramesAcknowledged(u32),
    PacketNotSent(Writability),
    UiConfigUpdateRejected(UiConfigRejection),
}

impl ServiceEvent for VideoEvent {}

#[derive(Clone, Copy)]
enum Focus {
    Unreported,
    Held,
    Lost,
}

impl Focus {
    const fn held(self) -> bool {
        matches!(self, Self::Held)
    }
}

#[derive(Clone, Copy)]
enum FocusWait {
    Inactive,
    NeedsClock,
    Waiting(Duration),
}

pub struct VideoSink {
    channel: ChannelId,
    output: Output,
    codec: VideoCodec,
    stream: Stream,
    focus: Focus,
    focus_wait: FocusWait,
    display: Option<Display>,
    pending_ui_replies: usize,
}

impl VideoSink {
    /// # Errors
    /// Returns an error when no main display offers a codec whose every offer is encodable.
    pub fn select(
        offers: &[Offer],
        encodable: &[VideoOffer],
    ) -> Result<(ChannelId, Self), NoVideoSink> {
        offers
            .iter()
            .find_map(|offer| {
                let output = Channel::decode(offer.record.as_slice()).ok()?.output?;
                if !matches!(output.display_type, None | Some(0)) {
                    return None;
                }
                let offered: Vec<VideoOffer> = (output.video.iter())
                    .filter_map(|configuration| offered(&output, configuration))
                    .collect();
                let codec = VideoCodec::ALL
                    .into_iter()
                    .filter(|codec| {
                        let mut of_codec = (offered.iter())
                            .filter(|offer| offer.codec == *codec)
                            .peekable();
                        of_codec.peek().is_some() && of_codec.all(|offer| encodable.contains(offer))
                    })
                    .max_by_key(|codec| codec.rank())?;
                Some((
                    offer.channel,
                    Self {
                        channel: offer.channel,
                        output,
                        codec,
                        stream: Stream::new(VIDEO_SESSION),
                        focus: Focus::Unreported,
                        focus_wait: FocusWait::Inactive,
                        display: None,
                        pending_ui_replies: 0,
                    },
                ))
            })
            .ok_or(NoVideoSink)
    }

    #[must_use]
    pub const fn channel(&self) -> ChannelId {
        self.channel
    }

    #[must_use]
    pub fn display_id(&self) -> u32 {
        self.output.display_id.unwrap_or_default()
    }

    #[must_use]
    pub const fn codec(&self) -> VideoCodec {
        self.codec
    }

    #[must_use]
    pub const fn display(&self) -> Option<&Display> {
        self.display.as_ref()
    }

    #[must_use]
    pub fn writability(&self) -> Writability {
        self.stream.writability(self.focus.held())
    }

    fn emit_writability(&mut self, before: Writability, out: &mut Outbox<VideoEvent>) {
        let after = self.writability();
        if before != after {
            out.emit(VideoEvent::WritabilityChanged(after));
        }
    }

    fn selected_configuration(&self) -> Option<&VideoConfiguration> {
        self.output
            .video
            .get(usize::try_from(self.stream.configuration()).ok()?)
    }

    fn configure(&mut self, body: &[u8], out: &mut Outbox<VideoEvent>) -> Result<(), VideoError> {
        let (window, indices) = match self.stream.configuration_from(body)? {
            Configuration::Wait => return Ok(()),
            Configuration::Accept { window, indices } => (window, indices),
        };
        let configuration = indices
            .into_iter()
            .find(|&index| {
                let Ok(index) = usize::try_from(index) else {
                    return false;
                };
                self.output.video.get(index).is_some_and(|configuration| {
                    offered(&self.output, configuration)
                        .is_some_and(|offer| offer.codec == self.codec)
                })
            })
            .ok_or(MediaError::NoAcceptedConfiguration)?;
        self.stream.accept(window, configuration);
        let display = self
            .selected_configuration()
            .and_then(|configuration| Display::from_configuration(self.display_id(), configuration))
            .ok_or(MediaError::NoAcceptedConfiguration)?;
        self.display = Some(display.clone());
        out.emit(VideoEvent::DisplayChanged(display));
        self.focus_wait = FocusWait::NeedsClock;
        self.follow_focus(out);
        let before = self.writability();
        let _started = self.stream.start_if_ready(self.focus.held(), out);
        self.emit_writability(before, out);
        Ok(())
    }

    fn follow_focus(&mut self, out: &mut Outbox<VideoEvent>) {
        if matches!(self.focus_wait, FocusWait::Inactive) {
            return;
        }
        match self.focus {
            Focus::Held => self.focus_wait = FocusWait::Inactive,
            Focus::Lost => self.request_focus(out),
            Focus::Unreported => {}
        }
    }

    fn request_focus(&mut self, out: &mut Outbox<VideoEvent>) {
        self.focus_wait = FocusWait::Inactive;
        out.send(
            VIDEO_FOCUS_REQUEST,
            VideoFocusRequest {
                mode: VideoFocusMode::Projected.wire_value(),
            }
            .encode_to_vec(),
        );
    }

    fn focus_report(
        &mut self,
        body: &[u8],
        out: &mut Outbox<VideoEvent>,
    ) -> Result<(), VideoError> {
        let report = VideoFocus::decode(body).map_err(VideoError::DecodeFocus)?;
        let mode = VideoFocusMode::from_wire(report.mode);
        out.emit(VideoEvent::FocusReported {
            mode,
            unsolicited: report.unsolicited,
        });
        let Some(held) = mode.holds_focus() else {
            return Ok(());
        };
        let before = self.writability();
        self.focus = if held { Focus::Held } else { Focus::Lost };
        self.follow_focus(out);
        let _started = self.stream.start_if_ready(self.focus.held(), out);
        self.emit_writability(before, out);
        Ok(())
    }

    fn send(
        &mut self,
        timestamp: Option<Duration>,
        bytes: &[u8],
        out: &mut Outbox<VideoEvent>,
    ) -> Result<(), VideoError> {
        let before = self.writability();
        if !self
            .stream
            .send_media(self.focus.held(), timestamp, bytes, out)?
        {
            out.emit(VideoEvent::PacketNotSent(before));
            return Ok(());
        }
        self.emit_writability(before, out);
        if timestamp.is_some() {
            self.send_ui_replies(out);
        }
        Ok(())
    }

    fn send_ui_replies(&mut self, out: &mut Outbox<VideoEvent>) {
        if self.pending_ui_replies == 0 {
            return;
        }
        let reply = UpdateUiConfig {
            ui_config: self
                .selected_configuration()
                .and_then(|configuration| configuration.ui_config.clone()),
        }
        .encode_to_vec();
        let count = std::mem::take(&mut self.pending_ui_replies);
        for _ in 0..count {
            out.send(UPDATE_UI_CONFIG_REPLY, reply.clone());
        }
    }

    fn update_ui(&mut self, body: &[u8], out: &mut Outbox<VideoEvent>) -> Result<(), VideoError> {
        let Ok(request) = UpdateUiConfig::decode(body) else {
            out.emit(VideoEvent::UiConfigUpdateRejected(
                UiConfigRejection::Undecodable,
            ));
            return Ok(());
        };
        let Some(update) = request.ui_config else {
            Self::reject_ui(UiConfigRejection::MissingUiConfig, out);
            return Ok(());
        };
        if !matches!(self.stream.stage(), Stage::Ready | Stage::Started) {
            Self::reject_ui(UiConfigRejection::BeforeVideoConfiguration, out);
            return Ok(());
        }
        let applied_theme = self
            .selected_configuration()
            .and_then(|configuration| configuration.ui_config.as_ref())
            .and_then(|configuration| configuration.theme);
        if update.theme.is_some() && update.theme != applied_theme {
            Self::reject_ui(UiConfigRejection::ThemeChange, out);
            return Ok(());
        }
        let pending_ui_replies = self
            .pending_ui_replies
            .checked_add(1)
            .ok_or(VideoError::UiConfigReplyCountExhausted)?;
        let mut selected = self
            .selected_configuration()
            .cloned()
            .ok_or(MediaError::NoAcceptedConfiguration)?;
        let applied = selected.ui_config.get_or_insert_default();
        clear_if_sent(
            &mut applied.elements_shown_by_receiver,
            &update.elements_shown_by_receiver,
        );
        clear_if_sent(&mut applied.resize_actions, &update.resize_actions);
        clear_if_sent(&mut applied.cutouts, &update.cutouts);
        if let (Some(applied), Some(update)) = (&mut applied.blended_ui, &update.blended_ui) {
            clear_if_sent(&mut applied.native_elements, &update.native_elements);
        }
        applied
            .merge(update.encode_to_vec().as_slice())
            .map_err(VideoError::MergeUiConfig)?;
        let Some(display) = Display::from_configuration(self.display_id(), &selected) else {
            Self::reject_ui(UiConfigRejection::OutsideFrame, out);
            return Ok(());
        };
        let index = usize::try_from(self.stream.configuration())
            .map_err(|_| MediaError::NoAcceptedConfiguration)?;
        let Some(configuration) = self.output.video.get_mut(index) else {
            return Err(MediaError::NoAcceptedConfiguration.into());
        };
        *configuration = selected;
        self.display = Some(display.clone());
        self.pending_ui_replies = pending_ui_replies;
        out.emit(VideoEvent::DisplayChanged(display));
        Ok(())
    }

    fn reject_ui(reason: UiConfigRejection, out: &mut Outbox<VideoEvent>) {
        out.emit(VideoEvent::UiConfigUpdateRejected(reason));
    }
}

impl Service for VideoSink {
    type Command = VideoCommand;
    type Error = VideoError;
    type Event = VideoEvent;

    fn opened(&mut self, _now: Duration, out: &mut Outbox<Self::Event>) -> Result<(), Self::Error> {
        self.stream.opened(wire::codec_value(self.codec), out)?;
        Ok(())
    }

    fn refused(&mut self, out: &mut Outbox<Self::Event>) {
        self.stream.disable();
        out.emit(VideoEvent::OpenRefused);
    }

    fn receive(
        &mut self,
        message: &Message,
        _now: Duration,
        out: &mut Outbox<Self::Event>,
    ) -> Result<(), Self::Error> {
        match message.id() {
            CONFIG => self.configure(message.body(), out),
            VIDEO_FOCUS => self.focus_report(message.body(), out),
            UPDATE_UI_CONFIG_REQUEST => self.update_ui(message.body(), out),
            id if Stream::is_ack(id) => {
                let before = self.writability();
                let count = self.stream.acknowledge(message.body())?;
                if count > 0 {
                    out.emit(VideoEvent::FramesAcknowledged(count));
                }
                self.emit_writability(before, out);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn command(
        &mut self,
        command: Self::Command,
        _now: Duration,
        out: &mut Outbox<Self::Event>,
    ) -> Result<(), Self::Error> {
        match command {
            VideoCommand::Frame { timestamp, bytes } => self.send(Some(timestamp), &bytes, out),
            VideoCommand::CodecConfiguration { bytes } => self.send(None, &bytes, out),
        }
    }

    fn deadline(&self) -> Option<Duration> {
        match self.focus_wait {
            FocusWait::NeedsClock => Some(Duration::ZERO),
            FocusWait::Waiting(deadline) => Some(deadline),
            FocusWait::Inactive => None,
        }
    }

    fn advance(&mut self, now: Duration, out: &mut Outbox<Self::Event>) -> Result<(), Self::Error> {
        match self.focus_wait {
            FocusWait::NeedsClock => {
                let deadline = now
                    .checked_add(INITIAL_FOCUS_WAIT)
                    .ok_or(VideoError::FocusDeadlineExhausted)?;
                self.focus_wait = FocusWait::Waiting(deadline);
            }
            FocusWait::Waiting(deadline) if deadline <= now => self.request_focus(out),
            FocusWait::Inactive | FocusWait::Waiting(_) => {}
        }
        Ok(())
    }
}

fn offered(output: &Output, configuration: &VideoConfiguration) -> Option<VideoOffer> {
    let codec = wire::codec_of(configuration.codec.or(output.codec)?)?;
    let display =
        Display::from_configuration(output.display_id.unwrap_or_default(), configuration)?;
    Some(VideoOffer {
        codec,
        frame: display.frame,
        frames_per_second: display.frames_per_second,
    })
}

fn clear_if_sent<T>(applied: &mut Vec<T>, update: &[T]) {
    if !update.is_empty() {
        applied.clear();
    }
}
