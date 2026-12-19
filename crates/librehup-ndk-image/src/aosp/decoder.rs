// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error;
use std::ffi::c_int;
use std::fmt::{self, Display, Formatter};
use std::marker::PhantomData;
use std::num::{NonZeroU32, TryFromIntError};
use std::ptr;

use super::{DATA_SPACE, ImageError, PIXEL_FORMAT, Pixels};
use crate::square::{Rect, Size, Square};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DecoderStatus {
    Incomplete,
    Error,
    InvalidConversion,
    InvalidScale,
    BadParameter,
    InvalidInput,
    SeekError,
    InternalError,
    UnsupportedFormat,
    Finished,
    InvalidState,
    Other(c_int),
}

impl DecoderStatus {
    fn check(status: c_int) -> Result<(), Self> {
        match status {
            ndk_sys::ANDROID_IMAGE_DECODER_SUCCESS => Ok(()),
            ndk_sys::ANDROID_IMAGE_DECODER_INCOMPLETE => Err(Self::Incomplete),
            ndk_sys::ANDROID_IMAGE_DECODER_ERROR => Err(Self::Error),
            ndk_sys::ANDROID_IMAGE_DECODER_INVALID_CONVERSION => Err(Self::InvalidConversion),
            ndk_sys::ANDROID_IMAGE_DECODER_INVALID_SCALE => Err(Self::InvalidScale),
            ndk_sys::ANDROID_IMAGE_DECODER_BAD_PARAMETER => Err(Self::BadParameter),
            ndk_sys::ANDROID_IMAGE_DECODER_INVALID_INPUT => Err(Self::InvalidInput),
            ndk_sys::ANDROID_IMAGE_DECODER_SEEK_ERROR => Err(Self::SeekError),
            ndk_sys::ANDROID_IMAGE_DECODER_INTERNAL_ERROR => Err(Self::InternalError),
            ndk_sys::ANDROID_IMAGE_DECODER_UNSUPPORTED_FORMAT => Err(Self::UnsupportedFormat),
            ndk_sys::ANDROID_IMAGE_DECODER_FINISHED => Err(Self::Finished),
            ndk_sys::ANDROID_IMAGE_DECODER_INVALID_STATE => Err(Self::InvalidState),
            other => Err(Self::Other(other)),
        }
    }
}

impl Display for DecoderStatus {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Incomplete => formatter.write_str("the data of the picture ends early"),
            Self::Error => {
                formatter.write_str("the data of the picture has an error after its first lines")
            }
            Self::InvalidConversion => {
                formatter.write_str("the picture cannot be converted as requested")
            }
            Self::InvalidScale => {
                formatter.write_str("the requested size of the picture is invalid")
            }
            Self::BadParameter => formatter.write_str("a parameter of the call is invalid"),
            Self::InvalidInput => formatter.write_str("the data of the picture is invalid"),
            Self::SeekError => formatter.write_str("the decoder failed to seek in the picture"),
            Self::InternalError => formatter.write_str("the decoder failed internally"),
            Self::UnsupportedFormat => {
                formatter.write_str("the format of the picture is not supported")
            }
            Self::Finished => formatter.write_str("the picture has no more frames"),
            Self::InvalidState => {
                formatter.write_str("the decoder is in a state that does not allow the call")
            }
            Self::Other(status) => write!(
                formatter,
                "the decoder returned the unknown status {status}"
            ),
        }
    }
}

impl Error for DecoderStatus {}

pub(super) struct Decoder<'image> {
    raw: *mut ndk_sys::AImageDecoder,
    image: PhantomData<&'image [u8]>,
}

impl<'image> Decoder<'image> {
    pub(super) fn from_buffer(image: &'image [u8]) -> Result<Self, ImageError> {
        let mut raw = ptr::null_mut();
        // SAFETY: `image` is `image.len()` bytes that live as long as the decoder, as the platform
        // requires of the buffer. `raw` is a place for one pointer, set by the platform when it
        // returns success.
        let status = unsafe {
            ndk_sys::AImageDecoder_createFromBuffer(
                image.as_ptr().cast(),
                image.len(),
                &raw mut raw,
            )
        };
        DecoderStatus::check(status).map_err(ImageError::Open)?;
        Ok(Self {
            raw,
            image: PhantomData,
        })
    }

    pub(super) fn picture_size(&self) -> Result<Size, ImageError> {
        // SAFETY: `self.raw` is a live decoder, which owns the header returned by it.
        let header = unsafe { ndk_sys::AImageDecoder_getHeaderInfo(self.raw) };
        // SAFETY: The header belongs to the live decoder and is only read.
        let width = unsafe { ndk_sys::AImageDecoderHeaderInfo_getWidth(header) };
        // SAFETY: The header belongs to the live decoder and is only read.
        let height = unsafe { ndk_sys::AImageDecoderHeaderInfo_getHeight(header) };
        Ok(Size {
            width: positive(width).map_err(ImageError::HeaderSize)?,
            height: positive(height).map_err(ImageError::HeaderSize)?,
        })
    }

    pub(super) fn decode(self, square: &Square) -> Result<Pixels, ImageError> {
        self.configure(square)?;
        // SAFETY: `self.raw` is a live decoder.
        let stride = unsafe { ndk_sys::AImageDecoder_getMinimumStride(self.raw) };
        let row_bytes = u32::try_from(stride).map_err(ImageError::Stride)?;
        let size = usize::try_from(u64::from(row_bytes) * u64::from(square.side.get()))
            .map_err(ImageError::BufferSize)?;
        let mut bytes = vec![0; size];
        // SAFETY: `self.raw` is a live decoder. `bytes` spans `size` bytes written by the call in
        // rows of `stride` bytes, as the size and crop set by `configure` define.
        let status = unsafe {
            ndk_sys::AImageDecoder_decodeImage(self.raw, bytes.as_mut_ptr().cast(), stride, size)
        };
        DecoderStatus::check(status).map_err(ImageError::Decode)?;
        Ok(Pixels {
            bytes,
            stride: row_bytes,
            side: square.side,
        })
    }

    fn configure(&self, square: &Square) -> Result<(), ImageError> {
        // SAFETY: `self.raw` is a live decoder.
        let format =
            unsafe { ndk_sys::AImageDecoder_setAndroidBitmapFormat(self.raw, PIXEL_FORMAT.into()) };
        DecoderStatus::check(format).map_err(ImageError::SetPixelFormat)?;
        // SAFETY: `self.raw` is a live decoder.
        let data_space =
            unsafe { ndk_sys::AImageDecoder_setDataSpace(self.raw, DATA_SPACE.into()) };
        DecoderStatus::check(data_space).map_err(ImageError::SetDataSpace)?;
        let Size { width, height } = square.scaled;
        let width = c_int::try_from(width.get()).map_err(ImageError::TargetSize)?;
        let height = c_int::try_from(height.get()).map_err(ImageError::TargetSize)?;
        // SAFETY: `self.raw` is a live decoder.
        let target = unsafe { ndk_sys::AImageDecoder_setTargetSize(self.raw, width, height) };
        DecoderStatus::check(target).map_err(ImageError::SetTargetSize)?;
        let crop = a_rect(square.crop).map_err(ImageError::CropRect)?;
        // SAFETY: `self.raw` is a live decoder. The platform requires the crop to lie inside the
        // target size that was set above, which `Square` ensures.
        let crop = unsafe { ndk_sys::AImageDecoder_setCrop(self.raw, crop) };
        DecoderStatus::check(crop).map_err(ImageError::SetCrop)
    }
}

impl Drop for Decoder<'_> {
    fn drop(&mut self) {
        // SAFETY: `self.raw` came from a successful create call, and nothing else deletes it.
        unsafe { ndk_sys::AImageDecoder_delete(self.raw) };
    }
}

fn positive(length: c_int) -> Result<NonZeroU32, TryFromIntError> {
    NonZeroU32::try_from(u32::try_from(length)?)
}

fn a_rect(rect: Rect) -> Result<ndk_sys::ARect, TryFromIntError> {
    Ok(ndk_sys::ARect {
        left: c_int::try_from(rect.left)?,
        top: c_int::try_from(rect.top)?,
        right: c_int::try_from(rect.right)?,
        bottom: c_int::try_from(rect.bottom)?,
    })
}
