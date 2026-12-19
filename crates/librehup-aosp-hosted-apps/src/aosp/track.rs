// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::os::fd::{FromRawFd, OwnedFd};

use jni::objects::{JByteArray, JObject};
use jni::{Env, bind_java_type};
use librehup_hosted_apps::{SentMedia, SentProgress, SentState, SentTrack};
use librehup_media_core::{Cover, CoverId, CoverImage, MediaAction, PlaybackState};

use crate::aosp::constants;
use crate::aosp::optional_string;

bind_java_type! {
    ParcelFileDescriptor => android.os.ParcelFileDescriptor,
    methods {
        fn detach_fd() -> jint,
    },
}

bind_java_type! {
    ProgressParcel => org.halogenos.librehup.projected.contract.ProgressParcel,
    fields {
        duration_ms { sig = jlong, get = duration_ms },
        position_ms { sig = jlong, get = position_ms },
        position_at_elapsed_ms { sig = jlong, get = position_at_elapsed_ms },
        speed { sig = jfloat, get = speed },
    },
}

bind_java_type! {
    CoverParcel => org.halogenos.librehup.projected.contract.CoverParcel,
    type_map = {
        ParcelFileDescriptor => android.os.ParcelFileDescriptor,
    },
    fields {
        id { sig = jlong, get = id },
        image { sig = ParcelFileDescriptor, get = image },
    },
}

bind_java_type! {
    MediaParcel => org.halogenos.librehup.projected.contract.MediaParcel,
    type_map = {
        CoverParcel => org.halogenos.librehup.projected.contract.CoverParcel,
        ProgressParcel => org.halogenos.librehup.projected.contract.ProgressParcel,
    },
    fields {
        title { sig = JString, get = title },
        artist { sig = JString, get = artist },
        album { sig = JString, get = album },
        cover { sig = CoverParcel, get = cover },
        progress { sig = ProgressParcel, get = progress },
    },
}

bind_java_type! {
    TrackParcel => org.halogenos.librehup.projected.contract.TrackParcel,
    type_map = {
        MediaParcel => org.halogenos.librehup.projected.contract.MediaParcel,
    },
    fields {
        state { sig = jbyte, get = state },
        media { sig = MediaParcel, get = media },
        actions { sig = jbyte[], get = actions },
    },
}

pub(crate) fn read_track(env: &mut Env<'_>, track: &JObject<'_>) -> jni::errors::Result<SentTrack> {
    let track = env.as_cast::<TrackParcel>(track)?;
    let media = track.media(env)?;
    let actions = track.actions(env)?;
    Ok(SentTrack {
        state: sent_state(track.state(env)?),
        media: if media.is_null() {
            None
        } else {
            Some(read_media(env, &media)?)
        },
        actions: read_actions(env, &actions)?,
    })
}

fn read_media(env: &mut Env<'_>, media: &MediaParcel<'_>) -> jni::errors::Result<SentMedia> {
    let title = media.title(env)?;
    let artist = media.artist(env)?;
    let album = media.album(env)?;
    let cover = media.cover(env)?;
    let progress = media.progress(env)?;
    Ok(SentMedia {
        title: optional_string(env, &title)?,
        artist: optional_string(env, &artist)?,
        album: optional_string(env, &album)?,
        cover: if cover.is_null() {
            None
        } else {
            read_cover(env, &cover)?
        },
        progress: if progress.is_null() {
            None
        } else {
            Some(read_progress(env, &progress)?)
        },
    })
}

fn read_cover(env: &mut Env<'_>, cover: &CoverParcel<'_>) -> jni::errors::Result<Option<Cover>> {
    let image = cover.image(env)?;
    if image.is_null() {
        return Ok(None);
    }
    let descriptor = image.detach_fd(env)?;
    if descriptor < 0 {
        return Ok(None);
    }
    // SAFETY: detachFd hands the open descriptor over to the caller, and the
    // ParcelFileDescriptor no longer closes it, so only this OwnedFd closes it.
    let image = unsafe { OwnedFd::from_raw_fd(descriptor) };
    Ok(Some(Cover {
        id: CoverId::new(cover.id(env)?),
        image: CoverImage::Descriptor(image),
    }))
}

fn read_progress(
    env: &mut Env<'_>,
    progress: &ProgressParcel<'_>,
) -> jni::errors::Result<SentProgress> {
    Ok(SentProgress {
        duration_ms: progress.duration_ms(env)?,
        position_ms: progress.position_ms(env)?,
        taken_at_ms: progress.position_at_elapsed_ms(env)?,
        speed: progress.speed(env)?,
    })
}

fn read_actions(
    env: &mut Env<'_>,
    actions: &JByteArray<'_>,
) -> jni::errors::Result<BTreeSet<MediaAction>> {
    if actions.is_null() {
        return Ok(BTreeSet::new());
    }
    let mut codes = vec![0; actions.len(env)?];
    actions.get_region(env, 0, &mut codes)?;
    Ok(codes.into_iter().filter_map(media_action).collect())
}

const fn sent_state(code: i8) -> SentState {
    match code {
        constants::STATE_NO_MEDIA => SentState::NoMedia,
        constants::STATE_CONNECTING => SentState::Playback(PlaybackState::Connecting),
        constants::STATE_BUFFERING => SentState::Playback(PlaybackState::Buffering),
        constants::STATE_PLAYING => SentState::Playback(PlaybackState::Playing),
        constants::STATE_PAUSED => SentState::Playback(PlaybackState::Paused),
        constants::STATE_STOPPED => SentState::Playback(PlaybackState::Stopped),
        constants::STATE_SKIPPING_TO_PREVIOUS => {
            SentState::Playback(PlaybackState::SkippingToPrevious)
        }
        constants::STATE_SKIPPING_TO_NEXT => SentState::Playback(PlaybackState::SkippingToNext),
        constants::STATE_ERROR => SentState::Playback(PlaybackState::Error),
        _ => SentState::Unknown,
    }
}

const EVERY_ACTION: [MediaAction; 7] = [
    MediaAction::Play,
    MediaAction::Pause,
    MediaAction::PlayPause,
    MediaAction::SkipToNext,
    MediaAction::SkipToPrevious,
    MediaAction::FastForward,
    MediaAction::Rewind,
];

fn media_action(code: i8) -> Option<MediaAction> {
    EVERY_ACTION
        .into_iter()
        .find(|action| action_code(*action) == code)
}

pub(crate) const fn action_code(action: MediaAction) -> i8 {
    match action {
        MediaAction::Play => constants::ACTION_PLAY,
        MediaAction::Pause => constants::ACTION_PAUSE,
        MediaAction::PlayPause => constants::ACTION_PLAY_PAUSE,
        MediaAction::SkipToNext => constants::ACTION_SKIP_TO_NEXT,
        MediaAction::SkipToPrevious => constants::ACTION_SKIP_TO_PREVIOUS,
        MediaAction::FastForward => constants::ACTION_FAST_FORWARD,
        MediaAction::Rewind => constants::ACTION_REWIND,
    }
}
