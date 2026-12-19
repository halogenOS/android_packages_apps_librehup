// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::io;
use std::num::{NonZeroU32, TryFromIntError};

use ndk::bitmap::BitmapCompressError;

use super::{DecoderStatus, LARGEST_PICTURE_BYTES, largest_picture_pixels};

#[derive(Debug)]
pub enum ImageError {
    Read(io::Error),
    TooLarge,
    TooManyPixels {
        width: NonZeroU32,
        height: NonZeroU32,
    },
    Open(DecoderStatus),
    HeaderSize(TryFromIntError),
    SetPixelFormat(DecoderStatus),
    SetDataSpace(DecoderStatus),
    TargetSize(TryFromIntError),
    SetTargetSize(DecoderStatus),
    CropRect(TryFromIntError),
    SetCrop(DecoderStatus),
    Stride(TryFromIntError),
    BufferSize(TryFromIntError),
    Decode(DecoderStatus),
    Compress(BitmapCompressError),
}

impl Display for ImageError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read(_) => formatter.write_str("cannot read the picture from its descriptor"),
            Self::TooLarge => write!(
                formatter,
                "the picture is larger than {LARGEST_PICTURE_BYTES} bytes"
            ),
            Self::TooManyPixels { width, height } => write!(
                formatter,
                "the picture of {width} by {height} pixels has more than {} pixels",
                largest_picture_pixels()
            ),
            Self::Open(_) => formatter.write_str("cannot create an image decoder for the picture"),
            Self::HeaderSize(_) => {
                formatter.write_str("the size in the header of the picture is out of range")
            }
            Self::SetPixelFormat(_) => {
                formatter.write_str("cannot set the pixel format of the image decoder")
            }
            Self::SetDataSpace(_) => {
                formatter.write_str("cannot set the data space of the image decoder")
            }
            Self::TargetSize(_) => {
                formatter.write_str("the scaled size of the picture is out of range")
            }
            Self::SetTargetSize(_) => formatter.write_str("cannot scale the picture"),
            Self::CropRect(_) => formatter.write_str("the crop of the picture is out of range"),
            Self::SetCrop(_) => formatter.write_str("cannot crop the picture"),
            Self::Stride(_) => {
                formatter.write_str("the row length of the decoded picture is out of range")
            }
            Self::BufferSize(_) => formatter
                .write_str("the decoded picture is too large for the memory of the process"),
            Self::Decode(_) => formatter.write_str("cannot decode the picture"),
            Self::Compress(_) => formatter.write_str("cannot compress the picture as PNG"),
        }
    }
}

impl Error for ImageError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Read(error) => Some(error),
            Self::TooLarge | Self::TooManyPixels { .. } => None,
            Self::Open(status)
            | Self::SetPixelFormat(status)
            | Self::SetDataSpace(status)
            | Self::SetTargetSize(status)
            | Self::SetCrop(status)
            | Self::Decode(status) => Some(status),
            Self::HeaderSize(error)
            | Self::TargetSize(error)
            | Self::CropRect(error)
            | Self::Stride(error)
            | Self::BufferSize(error) => Some(error),
            Self::Compress(error) => Some(error),
        }
    }
}
