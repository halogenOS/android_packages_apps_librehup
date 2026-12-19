// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::os::fd::OwnedFd;

use lavashell_core::image::ImageContent;
use lavashell_core::prelude::Image;
use librehup_ndk_image::{EncodedPicture, ImageError};

use crate::now_playing::{ArtFit, CoverReader};

pub(crate) struct PlatformCovers;

impl CoverReader for PlatformCovers {
    type Error = CoverError;

    fn picture(&mut self, image: OwnedFd) -> Result<Image, CoverError> {
        let EncodedPicture {
            bytes,
            width,
            height,
        } = librehup_ndk_image::read_picture(image).map_err(CoverError::Read)?;
        Ok(Image::encoded(bytes, width.get(), height.get()))
    }

    fn album_art(&mut self, picture: &Image, fit: ArtFit) -> Result<Option<Vec<u8>>, CoverError> {
        let ImageContent::EncodedFile(encoded) = picture.content() else {
            return Err(CoverError::NotEncodedFile);
        };
        librehup_ndk_image::encode_square_png(encoded, fit.side.get(), fit.room)
            .map_err(CoverError::Encode)
    }
}

#[derive(Debug)]
pub enum CoverError {
    Read(ImageError),
    Encode(ImageError),
    NotEncodedFile,
}

impl Display for CoverError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Read(_) => "cannot read the picture of the cover",
            Self::Encode(_) => "cannot encode the album art from the picture of the cover",
            Self::NotEncodedFile => {
                "the picture of the cover holds pixels instead of an encoded file"
            }
        })
    }
}

impl StdError for CoverError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Read(error) | Self::Encode(error) => Some(error),
            Self::NotEncodedFile => None,
        }
    }
}
