// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use jni::JavaVM;
use jni::objects::JObject;
use jni::refs::Global;
use jni::sys::jint;
use librehup_aosp_host::{ApplicationError, call_java, log_warning, with_application};

use crate::aosp::constants;
use crate::aosp::java::{AudioManager, system_service};
use crate::{MediaVolume, MediaVolumeStore, SavedVolume};

const SILENT: jint = 0;
const WITHOUT_FLAGS: jint = 0;

pub(crate) struct SilencedMedia<S>
where
    S: MediaVolumeStore,
    S::Error: StdError + 'static,
{
    vm: JavaVM,
    audio: Global<AudioManager<'static>>,
    previous: MediaVolume,
    store: S,
}

impl<S> SilencedMedia<S>
where
    S: MediaVolumeStore,
    S::Error: StdError + 'static,
{
    pub(crate) fn silence(
        vm: &JavaVM,
        context: &JObject<'static>,
        mut store: S,
    ) -> Result<Self, VolumeError<S::Error>> {
        let audio = call_java(vm, |env| {
            let audio = system_service::<AudioManager>(env, context, constants::AUDIO_SERVICE)?;
            env.new_global_ref(audio)
        })
        .map_err(VolumeError::Java)?;
        let silenced = if let Some(saved) = saved_level(&mut store)? {
            silence_media(vm, &audio).map(|()| saved)
        } else {
            let current = call_java(vm, |env| {
                audio.get_stream_volume(env, constants::STREAM_MUSIC)
            })
            .map(MediaVolume::new)
            .map_err(VolumeError::Java)?;
            store.save(current).map_err(VolumeError::Save)?;
            silence_media(vm, &audio)
                .map(|()| current)
                .inspect_err(|_| remove_saved_level(&mut store))
        };
        let previous = silenced.map_err(VolumeError::Java)?;
        Ok(Self {
            vm: vm.clone(),
            audio,
            previous,
            store,
        })
    }
}

impl<S> Drop for SilencedMedia<S>
where
    S: MediaVolumeStore,
    S::Error: StdError + 'static,
{
    fn drop(&mut self) {
        let restored = call_java(&self.vm, |env| {
            set_media_volume(env, &self.audio, self.previous)
        });
        match restored {
            Ok(()) => remove_saved_level(&mut self.store),
            Err(error) => log_warning("cannot put the media volume back", &error),
        }
    }
}

fn silence_media(vm: &JavaVM, audio: &AudioManager<'_>) -> jni::errors::Result<()> {
    call_java(vm, |env| {
        audio.set_stream_volume(env, constants::STREAM_MUSIC, SILENT, WITHOUT_FLAGS)
    })
}

fn saved_level<S: MediaVolumeStore>(
    store: &mut S,
) -> Result<Option<MediaVolume>, VolumeError<S::Error>> {
    match store.read().map_err(VolumeError::Read)? {
        Some(SavedVolume::Level(saved)) => Ok(Some(saved)),
        Some(SavedVolume::Malformed) => {
            log_warning("cannot put the saved media volume back", &MalformedVolume);
            store.clear().map_err(VolumeError::Clear)?;
            Ok(None)
        }
        None => Ok(None),
    }
}

fn remove_saved_level<S>(store: &mut S)
where
    S: MediaVolumeStore,
    S::Error: StdError + 'static,
{
    if let Err(error) = store.clear() {
        log_warning("cannot remove the saved media volume", &error);
    }
}

fn set_media_volume(
    env: &mut jni::Env<'_>,
    audio: &AudioManager<'_>,
    volume: MediaVolume,
) -> jni::errors::Result<()> {
    audio.set_stream_volume(env, constants::STREAM_MUSIC, volume.index(), WITHOUT_FLAGS)
}

/// # Errors
/// Returns a failed read or removal of the saved media volume, or a failed Java call.
pub fn restore_media_volume<S: MediaVolumeStore>(
    store: &mut S,
) -> Result<(), VolumeError<S::Error>> {
    let Some(previous) = saved_level(store)? else {
        return Ok(());
    };
    with_application(|env, context| {
        let audio = system_service::<AudioManager>(env, context, constants::AUDIO_SERVICE)?;
        set_media_volume(env, &audio, previous)
    })
    .map_err(VolumeError::Application)?;
    store.clear().map_err(VolumeError::Clear)
}

#[derive(Debug)]
struct MalformedVolume;

impl Display for MalformedVolume {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the saved media volume is malformed")
    }
}

impl StdError for MalformedVolume {}

#[derive(Debug)]
pub enum VolumeError<E> {
    Java(jni::errors::Error),
    Application(ApplicationError<jni::errors::Error>),
    Read(E),
    Save(E),
    Clear(E),
}

impl<E> Display for VolumeError<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Java(_) | Self::Application(_) => "cannot change the media volume",
            Self::Read(_) => "cannot read the saved media volume",
            Self::Save(_) => "cannot save the media volume",
            Self::Clear(_) => "cannot remove the saved media volume",
        })
    }
}

impl<E: StdError + 'static> StdError for VolumeError<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Java(error) => Some(error),
            Self::Application(error) => Some(error),
            Self::Read(error) | Self::Save(error) | Self::Clear(error) => Some(error),
        }
    }
}
