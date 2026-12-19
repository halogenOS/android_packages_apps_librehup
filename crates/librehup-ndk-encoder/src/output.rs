// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::time::Duration;

use librehup_aap_media::VideoCommand;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct BufferFlags {
    codec_configuration: bool,
    end_of_stream: bool,
    key_frame: bool,
}

impl BufferFlags {
    #[must_use]
    pub const fn new(codec_configuration: bool, end_of_stream: bool) -> Self {
        Self {
            codec_configuration,
            end_of_stream,
            key_frame: false,
        }
    }

    #[must_use]
    pub const fn with_key_frame(self) -> Self {
        Self {
            key_frame: true,
            ..self
        }
    }

    #[must_use]
    pub const fn is_key_frame(self) -> bool {
        self.key_frame
    }
}

#[cfg(any(target_os = "android", test))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct BufferMetadata {
    pub(crate) offset: i32,
    pub(crate) size: i32,
    pub(crate) presentation_time_us: i64,
    pub(crate) flags: u32,
}

#[cfg(any(target_os = "android", test))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct BufferFlagMasks {
    pub(crate) codec_configuration: u32,
    pub(crate) end_of_stream: u32,
    pub(crate) key_frame: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EncodedBuffer {
    pub flags: BufferFlags,
    pub presentation_time_us: i64,
    pub bytes: Vec<u8>,
}

impl EncodedBuffer {
    #[cfg(any(target_os = "android", test))]
    pub(crate) fn from_raw(
        metadata: BufferMetadata,
        available: &[u8],
        masks: BufferFlagMasks,
    ) -> Result<Self, OutputBufferError> {
        let offset = usize::try_from(metadata.offset)
            .map_err(|_| OutputBufferError::NegativeOffset(metadata.offset))?;
        let size = usize::try_from(metadata.size)
            .map_err(|_| OutputBufferError::NegativeSize(metadata.size))?;
        let bytes = copy_range(offset, size, available)?;
        Ok(Self {
            flags: BufferFlags {
                codec_configuration: metadata.flags & masks.codec_configuration != 0,
                end_of_stream: metadata.flags & masks.end_of_stream != 0,
                key_frame: metadata.flags & masks.key_frame != 0,
            },
            presentation_time_us: metadata.presentation_time_us,
            bytes,
        })
    }

    /// # Errors
    /// Rejects an unexpected end of stream, empty codec configuration and negative frame times.
    pub fn into_output(self) -> Result<Option<VideoCommand>, OutputError> {
        if self.flags.end_of_stream {
            return Err(OutputError::UnexpectedEndOfStream);
        }
        if self.flags.codec_configuration {
            if self.bytes.is_empty() {
                return Err(OutputError::EmptyCodecConfiguration);
            }
            return Ok(Some(VideoCommand::CodecConfiguration { bytes: self.bytes }));
        }
        if self.presentation_time_us < 0 {
            return Err(OutputError::NegativePresentationTime(
                self.presentation_time_us,
            ));
        }
        if self.bytes.is_empty() {
            return Ok(None);
        }
        let timestamp = Duration::from_micros(self.presentation_time_us.unsigned_abs());
        Ok(Some(VideoCommand::Frame {
            timestamp,
            bytes: self.bytes,
        }))
    }
}

#[cfg(any(target_os = "android", test))]
fn copy_range(offset: usize, size: usize, available: &[u8]) -> Result<Vec<u8>, OutputBufferError> {
    let end = offset
        .checked_add(size)
        .ok_or(OutputBufferError::RangeOverflow { offset, size })?;
    available
        .get(offset..end)
        .map(<[u8]>::to_vec)
        .ok_or(OutputBufferError::RangeExceedsBuffer {
            offset,
            size,
            available: available.len(),
        })
}

#[cfg(any(target_os = "android", test))]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum OutputBufferError {
    #[cfg(target_os = "android")]
    Unavailable,
    NegativeOffset(i32),
    NegativeSize(i32),
    RangeOverflow {
        offset: usize,
        size: usize,
    },
    RangeExceedsBuffer {
        offset: usize,
        size: usize,
        available: usize,
    },
}

#[cfg(any(target_os = "android", test))]
impl Display for OutputBufferError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            #[cfg(target_os = "android")]
            Self::Unavailable => formatter.write_str("the encoded output buffer is not available"),
            Self::NegativeOffset(offset) => {
                write!(formatter, "the encoded buffer has negative offset {offset}")
            }
            Self::NegativeSize(size) => {
                write!(formatter, "the encoded buffer has negative size {size}")
            }
            Self::RangeOverflow { offset, size } => {
                write!(
                    formatter,
                    "encoded buffer range {offset} + {size} overflows"
                )
            }
            Self::RangeExceedsBuffer {
                offset,
                size,
                available,
            } => write!(
                formatter,
                "encoded buffer range {offset}..{} exceeds {available} bytes",
                offset.saturating_add(*size)
            ),
        }
    }
}

#[cfg(any(target_os = "android", test))]
impl StdError for OutputBufferError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutputError {
    UnexpectedEndOfStream,
    EmptyCodecConfiguration,
    NegativePresentationTime(i64),
}

impl Display for OutputError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnexpectedEndOfStream => {
                formatter.write_str("the video encoder ended the output stream")
            }
            Self::EmptyCodecConfiguration => {
                formatter.write_str("the video encoder emitted empty codec configuration")
            }
            Self::NegativePresentationTime(timestamp) => {
                write!(
                    formatter,
                    "the encoded frame has negative timestamp {timestamp}"
                )
            }
        }
    }
}

impl StdError for OutputError {}

#[cfg(test)]
mod tests {
    use super::{
        BufferFlagMasks, BufferFlags, BufferMetadata, EncodedBuffer, OutputBufferError, copy_range,
    };

    const CODEC_CONFIGURATION: u32 = 0b01;
    const END_OF_STREAM: u32 = 0b10;
    const KEY_FRAME: u32 = 0b100;

    fn masks() -> BufferFlagMasks {
        BufferFlagMasks {
            codec_configuration: CODEC_CONFIGURATION,
            end_of_stream: END_OF_STREAM,
            key_frame: KEY_FRAME,
        }
    }

    fn metadata(offset: i32, size: i32, flags: u32) -> BufferMetadata {
        BufferMetadata {
            offset,
            size,
            presentation_time_us: 42,
            flags,
        }
    }

    #[test]
    fn rejects_a_negative_offset() {
        assert_eq!(
            EncodedBuffer::from_raw(metadata(-1, 1, 0), &[1], masks()),
            Err(OutputBufferError::NegativeOffset(-1))
        );
    }

    #[test]
    fn rejects_a_negative_size() {
        assert_eq!(
            EncodedBuffer::from_raw(metadata(0, -1, 0), &[1], masks()),
            Err(OutputBufferError::NegativeSize(-1))
        );
    }

    #[test]
    fn rejects_an_overflowing_range() {
        assert_eq!(
            copy_range(usize::MAX, 1, &[]),
            Err(OutputBufferError::RangeOverflow {
                offset: usize::MAX,
                size: 1,
            })
        );
    }

    #[test]
    fn rejects_a_range_beyond_the_available_bytes() {
        assert_eq!(
            EncodedBuffer::from_raw(metadata(2, 3, 0), &[0; 4], masks()),
            Err(OutputBufferError::RangeExceedsBuffer {
                offset: 2,
                size: 3,
                available: 4,
            })
        );
    }

    #[test]
    fn copies_a_valid_non_zero_offset_range() {
        assert_eq!(
            EncodedBuffer::from_raw(metadata(1, 3, 0), &[0, 1, 2, 3, 4], masks()),
            Ok(EncodedBuffer {
                flags: BufferFlags::default(),
                presentation_time_us: 42,
                bytes: vec![1, 2, 3],
            })
        );
    }

    #[test]
    fn converts_the_codec_configuration_flag() {
        let Ok(buffer) =
            EncodedBuffer::from_raw(metadata(0, 1, CODEC_CONFIGURATION), &[1], masks())
        else {
            panic!("valid buffer was rejected");
        };

        assert_eq!(buffer.flags, BufferFlags::new(true, false));
    }

    #[test]
    fn converts_the_end_of_stream_flag() {
        let Ok(buffer) = EncodedBuffer::from_raw(metadata(0, 0, END_OF_STREAM), &[], masks())
        else {
            panic!("valid buffer was rejected");
        };

        assert_eq!(buffer.flags, BufferFlags::new(false, true));
    }

    #[test]
    fn converts_the_key_frame_flag() {
        let Ok(buffer) = EncodedBuffer::from_raw(metadata(0, 1, KEY_FRAME), &[1], masks()) else {
            panic!("valid buffer was rejected");
        };

        assert_eq!(buffer.flags, BufferFlags::default().with_key_frame());
        assert!(buffer.flags.is_key_frame());
    }
}
