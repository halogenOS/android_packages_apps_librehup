// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::time::Duration;

use jni::objects::JObject;
use jni::{Env, bind_java_type};
use librehup_media_core::{MediaAction, PlaybackState};
use librehup_media_sessions::{PlaybackPosition, SessionPlayback};

use crate::aosp::{catching, constants};

bind_java_type! {
    PlatformPlaybackState => android.media.session.PlaybackState,
    methods {
        fn get_state() -> jint,
        fn get_position() -> jlong,
        fn get_last_position_update_time() -> jlong,
        fn get_playback_speed() -> jfloat,
        fn get_actions() -> jlong,
    },
}

const OFFERED_BY_FLAG: [(i64, MediaAction); 7] = [
    (constants::ACTION_PLAY, MediaAction::Play),
    (constants::ACTION_PAUSE, MediaAction::Pause),
    (constants::ACTION_PLAY_PAUSE, MediaAction::PlayPause),
    (constants::ACTION_SKIP_TO_NEXT, MediaAction::SkipToNext),
    (
        constants::ACTION_SKIP_TO_PREVIOUS,
        MediaAction::SkipToPrevious,
    ),
    (constants::ACTION_FAST_FORWARD, MediaAction::FastForward),
    (constants::ACTION_REWIND, MediaAction::Rewind),
];

pub(crate) fn read_playback(
    env: &mut Env<'_>,
    state: &JObject<'_>,
) -> jni::errors::Result<Option<SessionPlayback>> {
    if state.is_null() {
        return Ok(None);
    }
    let state = env.as_cast::<PlatformPlaybackState>(state)?;
    catching(env, |env| {
        let position = playback_position(
            state.get_position(env)?,
            state.get_last_position_update_time(env)?,
            state.get_playback_speed(env)?,
        );
        Ok(Some(SessionPlayback {
            state: playback_state(state.get_state(env)?),
            position,
            actions: offered(state.get_actions(env)?),
        }))
    })
}

fn playback_position(position: i64, taken_at: i64, speed: f32) -> Option<PlaybackPosition> {
    let millis = |value: i64| u64::try_from(value).ok().map(Duration::from_millis);
    Some(PlaybackPosition {
        elapsed: millis(position)?,
        taken_at: millis(taken_at)?,
        speed,
    })
}

const fn playback_state(code: i32) -> Option<PlaybackState> {
    match code {
        constants::STATE_CONNECTING => Some(PlaybackState::Connecting),
        constants::STATE_BUFFERING => Some(PlaybackState::Buffering),
        constants::STATE_PLAYING
        | constants::STATE_FAST_FORWARDING
        | constants::STATE_REWINDING => Some(PlaybackState::Playing),
        constants::STATE_PAUSED => Some(PlaybackState::Paused),
        constants::STATE_STOPPED => Some(PlaybackState::Stopped),
        constants::STATE_SKIPPING_TO_PREVIOUS => Some(PlaybackState::SkippingToPrevious),
        constants::STATE_SKIPPING_TO_NEXT | constants::STATE_SKIPPING_TO_QUEUE_ITEM => {
            Some(PlaybackState::SkippingToNext)
        }
        constants::STATE_ERROR => Some(PlaybackState::Error),
        _ => None,
    }
}

fn offered(flags: i64) -> BTreeSet<MediaAction> {
    OFFERED_BY_FLAG
        .iter()
        .filter(|(flag, _)| flags & flag != 0)
        .map(|&(_, action)| action)
        .collect()
}
