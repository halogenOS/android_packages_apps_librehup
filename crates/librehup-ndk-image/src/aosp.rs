// SPDX-License-Identifier: GPL-3.0-only
use std::fs::File;
use std::io::Read;
use std::num::NonZeroU32;
use std::os::fd::OwnedFd;

use ndk::bitmap::{Bitmap, BitmapCompressFormat, BitmapFormat, BitmapInfo};
use ndk::data_space::DataSpace;

use crate::ladder::largest_fitting;
use crate::square::{Size, Square};
use decoder::Decoder;

mod decoder;
mod error;

pub use decoder::DecoderStatus;
pub use error::ImageError;

const PIXEL_FORMAT: BitmapFormat = BitmapFormat::RGBA_8888;
const DATA_SPACE: DataSpace = DataSpace::Srgb;

const PNG_QUALITY: i32 = 100;

const SMALLEST_SIDE: NonZeroU32 = match NonZeroU32::new(48) {
    Some(side) => side,
    None => panic!("the smallest side is zero"),
};

pub(crate) const LARGEST_PICTURE_BYTES: u64 = 16 << 20;
pub const LARGEST_PICTURE_SIDE: NonZeroU32 = match NonZeroU32::new(4096) {
    Some(side) => side,
    None => panic!("the largest side is zero"),
};

pub(crate) fn largest_picture_pixels() -> u64 {
    u64::from(LARGEST_PICTURE_SIDE.get()).pow(2)
}

struct Pixels {
    bytes: Vec<u8>,
    stride: u32,
    side: NonZeroU32,
}

pub struct EncodedPicture {
    pub bytes: Vec<u8>,
    pub width: NonZeroU32,
    pub height: NonZeroU32,
}

/// # Errors
/// Returns the failure to read the picture or the size in its header, and fails for a picture
/// too large to be shown.
pub fn read_picture(image: OwnedFd) -> Result<EncodedPicture, ImageError> {
    let mut bytes = Vec::new();
    let read = File::from(image)
        .take(LARGEST_PICTURE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(ImageError::Read)?;
    if u64::try_from(read).is_ok_and(|read| read > LARGEST_PICTURE_BYTES) {
        return Err(ImageError::TooLarge);
    }
    let Size { width, height } = Decoder::from_buffer(&bytes)?.picture_size()?;
    if u64::from(width.get()) * u64::from(height.get()) > largest_picture_pixels() {
        return Err(ImageError::TooManyPixels { width, height });
    }
    Ok(EncodedPicture {
        bytes,
        width,
        height,
    })
}

/// # Errors
/// Returns the failure to read, scale, decode or compress the picture.
pub fn encode_square_png(
    image: &[u8],
    side: u32,
    budget: usize,
) -> Result<Option<Vec<u8>>, ImageError> {
    let picture = Decoder::from_buffer(image)?.picture_size()?;
    let largest = side.min(picture.shorter_side().get());
    largest_fitting(largest, SMALLEST_SIDE, budget, |side| {
        square_png(image, picture, side)
    })
}

fn square_png(image: &[u8], picture: Size, side: NonZeroU32) -> Result<Vec<u8>, ImageError> {
    let square = Square::of(picture, side).map_err(ImageError::TargetSize)?;
    let pixels = Decoder::from_buffer(image)?.decode(&square)?;
    compress(&pixels)
}

fn compress(pixels: &Pixels) -> Result<Vec<u8>, ImageError> {
    let info = BitmapInfo::new(
        pixels.side.get(),
        pixels.side.get(),
        pixels.stride,
        PIXEL_FORMAT,
    );
    let mut png = Vec::new();
    // SAFETY: `pixels.bytes` contains `side` rows of `stride` bytes in the pixel format and data
    // space that `info` and the call describe, and it outlives the call.
    unsafe {
        Bitmap::compress_raw(
            &info,
            DATA_SPACE,
            pixels.bytes.as_ptr().cast(),
            BitmapCompressFormat::Png,
            PNG_QUALITY,
            |chunk| {
                png.extend_from_slice(chunk);
                Ok(())
            },
        )
    }
    .map_err(ImageError::Compress)?;
    Ok(png)
}
