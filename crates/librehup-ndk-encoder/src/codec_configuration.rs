// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_media::{VideoCodec, VideoCommand};

#[derive(Debug)]
enum SentSource {
    Explicit(Vec<u8>),
    Inline(Vec<u8>),
}

impl SentSource {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Explicit(bytes) | Self::Inline(bytes) => bytes,
        }
    }
}

#[derive(Debug)]
pub(crate) struct SentCodecConfiguration {
    codec: VideoCodec,
    sent: Option<SentSource>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct FrameBeforeCodecConfiguration;

impl SentCodecConfiguration {
    pub(crate) const fn new(codec: VideoCodec) -> Self {
        Self { codec, sent: None }
    }

    pub(crate) fn admit(
        &mut self,
        command: VideoCommand,
        key_frame: bool,
    ) -> Result<Vec<VideoCommand>, FrameBeforeCodecConfiguration> {
        match command {
            VideoCommand::CodecConfiguration { bytes } => Ok(self
                .admit_configuration(SentSource::Explicit(bytes))
                .into_iter()
                .collect()),
            VideoCommand::Frame { timestamp, bytes } => {
                let mut commands = Vec::new();
                let accepts_inline = match self.sent {
                    None => true,
                    Some(SentSource::Inline(_)) => key_frame,
                    Some(SentSource::Explicit(_)) => false,
                };
                if accepts_inline
                    && let Some(inline) = extract_inline_configuration(self.codec, &bytes)
                    && let Some(config) = self.admit_configuration(SentSource::Inline(inline))
                {
                    commands.push(config);
                }
                if self.sent.is_none() {
                    return Err(FrameBeforeCodecConfiguration);
                }
                commands.push(VideoCommand::Frame { timestamp, bytes });
                Ok(commands)
            }
        }
    }

    fn admit_configuration(&mut self, source: SentSource) -> Option<VideoCommand> {
        if self.sent.as_ref().map(SentSource::bytes) == Some(source.bytes()) {
            if matches!(source, SentSource::Explicit(_)) {
                self.sent = Some(source);
            }
            return None;
        }
        let bytes = source.bytes().to_vec();
        self.sent = Some(source);
        Some(VideoCommand::CodecConfiguration { bytes })
    }
}

fn extract_inline_configuration(codec: VideoCodec, annex_b: &[u8]) -> Option<Vec<u8>> {
    let mut config = Vec::new();
    let mut video_params = false;
    let mut sequence_params = false;
    let mut picture_params = false;
    for (unit_with_start_code, payload) in AnnexBNalUnits::new(annex_b) {
        let Some(role) = classify_nal(codec, payload) else {
            continue;
        };
        match role {
            NalRole::Vps => {
                video_params = true;
                config.extend_from_slice(unit_with_start_code);
            }
            NalRole::Sps => {
                sequence_params = true;
                config.extend_from_slice(unit_with_start_code);
            }
            NalRole::Pps => {
                picture_params = true;
                config.extend_from_slice(unit_with_start_code);
            }
            NalRole::OtherNonVcl => {}
            NalRole::Vcl => break,
        }
    }
    let complete = match codec {
        VideoCodec::H264Baseline => sequence_params && picture_params,
        VideoCodec::H265 => video_params && sequence_params && picture_params,
    };
    complete.then_some(config)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum NalRole {
    Vps,
    Sps,
    Pps,
    OtherNonVcl,
    Vcl,
}

fn classify_nal(codec: VideoCodec, payload: &[u8]) -> Option<NalRole> {
    match codec {
        VideoCodec::H264Baseline => {
            let nal_type = *payload.first()? & 0x1F;
            Some(match nal_type {
                1..=5 => NalRole::Vcl,
                7 => NalRole::Sps,
                8 => NalRole::Pps,
                _ => NalRole::OtherNonVcl,
            })
        }
        VideoCodec::H265 => {
            if payload.len() < 2 {
                return None;
            }
            let nal_type = (payload[0] >> 1) & 0x3F;
            Some(match nal_type {
                0..=31 => NalRole::Vcl,
                32 => NalRole::Vps,
                33 => NalRole::Sps,
                34 => NalRole::Pps,
                _ => NalRole::OtherNonVcl,
            })
        }
    }
}

struct AnnexBNalUnits<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> AnnexBNalUnits<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        let offset = find_start_code(bytes, 0).map_or(bytes.len(), |(start, _)| start);
        Self { bytes, offset }
    }
}

impl<'a> Iterator for AnnexBNalUnits<'a> {
    type Item = (&'a [u8], &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        let (start, prefix_len) = find_start_code(self.bytes, self.offset)?;
        let payload_start = start + prefix_len;
        let end = find_start_code(self.bytes, payload_start)
            .map_or(self.bytes.len(), |(next_start, _)| next_start);
        self.offset = end;
        Some((&self.bytes[start..end], &self.bytes[payload_start..end]))
    }
}

fn find_start_code(bytes: &[u8], from: usize) -> Option<(usize, usize)> {
    let mut index = from;
    while index + 2 < bytes.len() {
        if bytes[index] == 0 && bytes[index + 1] == 0 {
            if bytes[index + 2] == 1 {
                return Some((index, 3));
            }
            if index + 3 < bytes.len() && bytes[index + 2] == 0 && bytes[index + 3] == 1 {
                return Some((index, 4));
            }
        }
        index += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use librehup_aap_media::{VideoCodec, VideoCommand};

    use super::{FrameBeforeCodecConfiguration, SentCodecConfiguration};

    fn configuration(bytes: &[u8]) -> VideoCommand {
        VideoCommand::CodecConfiguration {
            bytes: bytes.to_vec(),
        }
    }

    fn frame(bytes: &[u8]) -> VideoCommand {
        VideoCommand::Frame {
            timestamp: Duration::from_millis(16),
            bytes: bytes.to_vec(),
        }
    }

    #[test]
    fn a_frame_without_inline_headers_before_any_codec_configuration_is_refused() {
        let mut sent = SentCodecConfiguration::new(VideoCodec::H264Baseline);

        assert_eq!(
            sent.admit(frame(&[0, 0, 0, 1, 0x65, 0x88]), true),
            Err(FrameBeforeCodecConfiguration)
        );
    }

    #[test]
    fn the_first_codec_configuration_is_sent_and_lets_frames_follow() {
        let mut sent = SentCodecConfiguration::new(VideoCodec::H264Baseline);

        assert_eq!(
            sent.admit(configuration(&[1, 2]), false),
            Ok(vec![configuration(&[1, 2])])
        );
        assert_eq!(
            sent.admit(frame(&[0, 0, 0, 1, 0x65]), true),
            Ok(vec![frame(&[0, 0, 0, 1, 0x65])])
        );
    }

    #[test]
    fn a_codec_configuration_equal_to_the_sent_one_is_not_sent_again() {
        let mut sent = SentCodecConfiguration::new(VideoCodec::H264Baseline);
        assert_eq!(
            sent.admit(configuration(&[1, 2]), false),
            Ok(vec![configuration(&[1, 2])])
        );

        assert_eq!(sent.admit(configuration(&[1, 2]), false), Ok(Vec::new()));
    }

    #[test]
    fn a_changed_codec_configuration_is_sent() {
        let mut sent = SentCodecConfiguration::new(VideoCodec::H264Baseline);
        assert_eq!(
            sent.admit(configuration(&[1, 2]), false),
            Ok(vec![configuration(&[1, 2])])
        );

        assert_eq!(
            sent.admit(configuration(&[3, 4]), false),
            Ok(vec![configuration(&[3, 4])])
        );
        assert_eq!(
            sent.admit(configuration(&[1, 2]), false),
            Ok(vec![configuration(&[1, 2])])
        );
    }

    #[test]
    fn does_not_reemit_inline_configuration_after_explicit_codec_configuration() {
        let mut sent = SentCodecConfiguration::new(VideoCodec::H264Baseline);
        let explicit = [
            0, 0, 0, 1, 0x67, 0x42, 0, 0, 0, 1, 0x68, 0xCE, 0, 0, 0, 1, 0x06, 0x05,
        ];
        assert_eq!(
            sent.admit(configuration(&explicit), false),
            Ok(vec![configuration(&explicit)])
        );
        let idr = [
            0, 0, 1, 0x67, 0x42, 0, 0, 1, 0x68, 0xCE, 0, 0, 1, 0x65, 0x88,
        ];

        assert_eq!(sent.admit(frame(&idr), true), Ok(vec![frame(&idr)]));
    }

    #[test]
    fn extracts_h264_sps_and_pps_prepended_to_the_first_key_frame() {
        let mut sent = SentCodecConfiguration::new(VideoCodec::H264Baseline);
        let sps_pps = [0, 0, 0, 1, 0x67, 0x42, 0x00, 0x1F, 0, 0, 0, 1, 0x68, 0xCE];
        let mut idr = sps_pps.to_vec();
        idr.extend_from_slice(&[0, 0, 0, 1, 0x65, 0x88, 0x84]);

        assert_eq!(
            sent.admit(frame(&idr), true),
            Ok(vec![configuration(&sps_pps), frame(&idr)])
        );
        assert_eq!(sent.admit(frame(&idr), true), Ok(vec![frame(&idr)]));
        let p_frame = [0, 0, 0, 1, 0x41, 0x9A];
        assert_eq!(
            sent.admit(frame(&p_frame), false),
            Ok(vec![frame(&p_frame)])
        );
    }

    #[test]
    fn extracts_h264_inline_headers_with_three_byte_start_codes_and_leading_aud() {
        let mut sent = SentCodecConfiguration::new(VideoCodec::H264Baseline);
        let sps_pps = [0, 0, 1, 0x67, 0x42, 0, 0, 1, 0x68, 0xCE];
        let mut idr = vec![0, 0, 1, 0x09, 0x10];
        idr.extend_from_slice(&sps_pps);
        idr.extend_from_slice(&[0, 0, 1, 0x65, 0x88]);

        assert_eq!(
            sent.admit(frame(&idr), true),
            Ok(vec![configuration(&sps_pps), frame(&idr)])
        );
    }

    #[test]
    fn extracts_h265_vps_sps_and_pps_prepended_to_the_first_key_frame() {
        let mut sent = SentCodecConfiguration::new(VideoCodec::H265);
        let vps_sps_pps = [
            0, 0, 0, 1, 0x40, 0x01, 0x0C, 0, 0, 0, 1, 0x42, 0x01, 0x01, 0, 0, 0, 1, 0x44, 0x01,
            0xC1,
        ];
        let mut idr = vps_sps_pps.to_vec();
        idr.extend_from_slice(&[0, 0, 0, 1, 0x26, 0x01, 0xAF]);

        assert_eq!(
            sent.admit(frame(&idr), true),
            Ok(vec![configuration(&vps_sps_pps), frame(&idr)])
        );
        assert_eq!(sent.admit(frame(&idr), true), Ok(vec![frame(&idr)]));
    }

    #[test]
    fn rejects_first_h265_key_frame_without_vps() {
        let mut sent = SentCodecConfiguration::new(VideoCodec::H265);
        let without_vps = [
            0, 0, 0, 1, 0x42, 0x01, 0x01, 0, 0, 0, 1, 0x44, 0x01, 0xC1, 0, 0, 0, 1, 0x26, 0x01,
            0xAF,
        ];

        assert_eq!(
            sent.admit(frame(&without_vps), true),
            Err(FrameBeforeCodecConfiguration)
        );
    }

    #[test]
    fn skips_empty_nal_unit_before_inline_headers() {
        let mut sent = SentCodecConfiguration::new(VideoCodec::H264Baseline);
        let sps_pps = [0, 0, 0, 1, 0x67, 0x42, 0, 0, 0, 1, 0x68, 0xCE];
        let mut idr = vec![0, 0, 1];
        idr.extend_from_slice(&sps_pps);
        idr.extend_from_slice(&[0, 0, 0, 1, 0x65, 0x88]);

        assert_eq!(
            sent.admit(frame(&idr), true),
            Ok(vec![configuration(&sps_pps), frame(&idr)])
        );
    }

    #[test]
    fn rejects_first_key_frame_with_only_sps_and_no_pps() {
        let mut sent = SentCodecConfiguration::new(VideoCodec::H264Baseline);
        let incomplete = [0, 0, 0, 1, 0x67, 0x42, 0, 0, 0, 1, 0x65, 0x88];

        assert_eq!(
            sent.admit(frame(&incomplete), true),
            Err(FrameBeforeCodecConfiguration)
        );
    }
}
