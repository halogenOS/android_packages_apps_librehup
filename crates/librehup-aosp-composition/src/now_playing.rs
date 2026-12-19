// SPDX-License-Identifier: GPL-3.0-only
use std::io;
use std::num::NonZeroU32;
use std::os::fd::OwnedFd;
use std::sync::Arc;

use lavashell_core::prelude::Image;
use librehup_aap_playback::{AlbumArt, Playback};
use librehup_media_core::{Cover, CoverId, CoverImage, NowPlaying, Picture};
use librehup_media_sessions::SessionKey;
use librehup_screens_taskbar::{MediaApp, ShownTrack};
use librehup_settings_core::{AppAccess, AppAccessPolicy};
use librehup_shell_model::ProviderId;

#[cfg(test)]
mod tests;

pub(crate) trait CoverReader {
    type Error;

    /// # Errors
    /// Returns the failure to read the picture.
    fn picture(&mut self, image: OwnedFd) -> Result<Image, Self::Error>;

    /// # Errors
    /// Returns the failure to encode the picture.
    fn album_art(&mut self, picture: &Image, fit: ArtFit) -> Result<Option<Vec<u8>>, Self::Error>;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ArtFit {
    pub(crate) side: NonZeroU32,
    pub(crate) room: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MadeArt {
    pub(crate) fit: ArtFit,
    pub(crate) encoded: Option<Vec<u8>>,
}

impl MadeArt {
    fn is_made_for(&self, fit: ArtFit) -> bool {
        self.fit.side == fit.side
            && fit.room <= self.fit.room
            && self
                .encoded
                .as_ref()
                .is_none_or(|png| png.len() <= fit.room)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ShownMedia<'a> {
    pub(crate) key: &'a SessionKey,
    pub(crate) playing: NowPlaying<'a>,
    pub(crate) app: MediaApp,
}

pub(crate) fn media_app_for_provider(
    provider: Option<&ProviderId>,
    app_access: &AppAccessPolicy,
) -> MediaApp {
    match provider {
        Some(provider) if app_access.access_of_provider(provider) != AppAccess::Hidden => {
            MediaApp::OpensFullScreen
        }
        Some(_) | None => MediaApp::StaysOnDevice,
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CoverKey {
    pub(crate) session: SessionKey,
    pub(crate) id: CoverId,
}

#[derive(Debug)]
pub(crate) struct CoverRequest {
    pub(crate) cover: CoverKey,
    pub(crate) source: CoverSource,
    pub(crate) fit: Option<ArtFit>,
}

#[derive(Debug)]
pub(crate) enum CoverSource {
    Descriptor(OwnedFd),
    Picture(Image),
}

#[derive(Debug)]
pub(crate) struct MadeCover<E> {
    pub(crate) cover: CoverKey,
    pub(crate) pictures: Pictures,
    pub(crate) failures: Vec<E>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Pictures {
    pub(crate) picture: Option<Image>,
    pub(crate) album_art: Option<MadeArt>,
}

pub(crate) fn make<R: CoverReader>(reader: &mut R, request: CoverRequest) -> MadeCover<R::Error> {
    let mut failures = Vec::new();
    let picture = match request.source {
        CoverSource::Descriptor(image) => collect(reader.picture(image), &mut failures),
        CoverSource::Picture(picture) => Some(picture),
    };
    let album_art = request.fit.map(|fit| MadeArt {
        fit,
        encoded: picture
            .as_ref()
            .and_then(|picture| collect(reader.album_art(picture, fit), &mut failures))
            .flatten(),
    });
    MadeCover {
        cover: request.cover,
        pictures: Pictures { picture, album_art },
        failures,
    }
}

pub(crate) struct Shown {
    pub(crate) taskbar: Option<ShownTrack>,
    pub(crate) album_art: Option<AlbumArt>,
    pub(crate) request: Option<Result<CoverRequest, io::Error>>,
}

#[derive(Default)]
pub(crate) struct Covers {
    shown: Option<ShownCover>,
    app_icon: Option<AppIcon>,
}

pub(crate) struct AppIcon {
    picture: Picture,
    image: Image,
}

impl AppIcon {
    pub(crate) fn of(earlier: Option<Self>, picture: &Picture) -> Self {
        match earlier {
            Some(icon) if icon.picture == *picture => icon,
            _ => Self {
                picture: picture.clone(),
                image: image_of(picture),
            },
        }
    }

    pub(crate) const fn image(&self) -> &Image {
        &self.image
    }
}

struct ShownCover {
    cover: CoverKey,
    made: Option<Pictures>,
    asked: Option<Asked>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct Asked {
    fit: Option<ArtFit>,
}

impl Covers {
    pub(crate) fn show(
        &mut self,
        media: Option<ShownMedia<'_>>,
        side: Option<NonZeroU32>,
    ) -> Shown {
        let playing = media.map_or(NowPlaying::NoMedia, |media| media.playing);
        let app = media.map_or(MediaApp::StaysOnDevice, |media| media.app);
        let fit = side.map(|side| ArtFit {
            side,
            room: Playback::album_art_room(playing),
        });
        let request = if let Some((key, cover)) =
            media.and_then(|media| Some((media.key, cover_of(media.playing)?)))
        {
            self.ask(key, cover, fit)
        } else {
            self.shown = None;
            None
        };
        let app_icon = self.app_icon(playing);
        let shown = self.shown.as_ref();
        Shown {
            taskbar: ShownTrack::of(
                playing,
                shown.and_then(|shown| shown.made.as_ref()?.picture.clone()),
                app_icon,
                app,
            ),
            album_art: shown
                .and_then(|shown| shown.album_art(fit)?.encoded.clone())
                .map(AlbumArt::new),
            request,
        }
    }

    pub(crate) fn made<E>(&mut self, made: MadeCover<E>) -> Vec<E> {
        if let Some(shown) = &mut self.shown
            && shown.cover == made.cover
        {
            let answered = Asked {
                fit: made.pictures.album_art.as_ref().map(|art| art.fit),
            };
            if shown.asked == Some(answered) {
                shown.asked = None;
            }
            shown.made = Some(made.pictures);
        }
        made.failures
    }

    fn app_icon(&mut self, playing: NowPlaying<'_>) -> Option<Image> {
        let NowPlaying::Loaded { source, .. } = playing else {
            return None;
        };
        let picture = source.icon.as_ref()?;
        let icon = AppIcon::of(self.app_icon.take(), picture);
        Some(self.app_icon.insert(icon).image.clone())
    }

    fn ask(
        &mut self,
        session: &SessionKey,
        cover: &Cover,
        fit: Option<ArtFit>,
    ) -> Option<Result<CoverRequest, io::Error>> {
        let key = CoverKey {
            session: session.clone(),
            id: cover.id,
        };
        let shown = match self.shown.take() {
            Some(shown) if shown.cover == key => self.shown.insert(shown),
            _ => self.shown.insert(ShownCover {
                cover: key,
                made: None,
                asked: None,
            }),
        };
        let asked = Asked { fit };
        if !shown.misses(fit) || shown.asked == Some(asked) {
            return None;
        }
        let source = match shown.made.as_ref().and_then(|made| made.picture.clone()) {
            Some(picture) => CoverSource::Picture(picture),
            None => match &cover.image {
                CoverImage::Descriptor(image) => match image.try_clone() {
                    Ok(image) => CoverSource::Descriptor(image),
                    Err(error) => {
                        shown.made = Some(Pictures::default());
                        return Some(Err(error));
                    }
                },
                CoverImage::Picture(picture) => CoverSource::Picture(image_of(picture)),
            },
        };
        shown.asked = Some(asked);
        Some(Ok(CoverRequest {
            cover: shown.cover.clone(),
            source,
            fit,
        }))
    }
}

impl ShownCover {
    fn album_art(&self, fit: Option<ArtFit>) -> Option<&MadeArt> {
        let fit = fit?;
        (self.made.as_ref()?.album_art.as_ref()).filter(|art| art.is_made_for(fit))
    }

    fn misses(&self, fit: Option<ArtFit>) -> bool {
        match &self.made {
            None => true,
            Some(Pictures { picture: None, .. }) => false,
            Some(Pictures {
                picture: Some(_), ..
            }) => fit.is_some() && self.album_art(fit).is_none(),
        }
    }
}

pub(crate) fn image_of(picture: &Picture) -> Image {
    Image::encoded(
        Arc::clone(picture.encoded()),
        picture.width().get(),
        picture.height().get(),
    )
}

fn cover_of(playing: NowPlaying<'_>) -> Option<&Cover> {
    match playing {
        NowPlaying::Loaded { media, .. } => media.cover.as_ref(),
        NowPlaying::NoMedia => None,
    }
}

fn collect<T, E>(result: Result<T, E>, failures: &mut Vec<E>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(failure) => {
            failures.push(failure);
            None
        }
    }
}
