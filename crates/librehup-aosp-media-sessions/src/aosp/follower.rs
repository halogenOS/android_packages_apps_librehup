// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use jni::objects::IntoAuto;
use jni::refs::{Global, Reference};
use jni::{Env, JavaVM, bind_java_type};
use librehup_aosp_host::{
    ApplicationError, call_java, load_app_class, log_warning, with_application,
};
use librehup_aosp_hosted_apps::HostedAppsGlue;
use librehup_aosp_permissions::SessionAccess;
use librehup_media_core::{FollowerId, MediaAction, MediaSessionId};

use crate::aosp::catching;

bind_java_type! {
    MediaSessionsGlue => org.halogenos.librehup.MediaSessions,
    type_map = {
        HostedAppsGlue => org.halogenos.librehup.HostedApps,
        SessionAccessGlue => org.halogenos.librehup.SessionAccess,
        MediaControlGlue => org.halogenos.librehup.MediaControl,
    },
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &MediaSessionsGlue::class_name())
        },
    },
    constructors {
        fn new(
            context: android.content.Context,
            apps: HostedAppsGlue,
            access: SessionAccessGlue,
            follower: jlong,
        ),
    },
    methods {
        fn control(session: jlong, control: MediaControlGlue),
        fn close(),
        static fn dispatch_media_key(context: android.content.Context, control: MediaControlGlue),
    },
}

bind_java_type! {
    SessionAccessGlue => org.halogenos.librehup.SessionAccess,
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &SessionAccessGlue::class_name())
        },
    },
    fields {
        static media_content_control {
            sig = "org.halogenos.librehup.SessionAccess",
            name = "MediaContentControl",
            non_null = true,
            get = media_content_control,
        },
        static notification_listener {
            sig = "org.halogenos.librehup.SessionAccess",
            name = "NotificationListener",
            non_null = true,
            get = notification_listener,
        },
        static unavailable {
            sig = "org.halogenos.librehup.SessionAccess",
            name = "Unavailable",
            non_null = true,
            get = unavailable,
        },
    },
}

bind_java_type! {
    MediaControlGlue => org.halogenos.librehup.MediaControl,
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &MediaControlGlue::class_name())
        },
    },
    fields {
        static play {
            sig = "org.halogenos.librehup.MediaControl",
            name = "Play",
            non_null = true,
            get = play,
        },
        static pause {
            sig = "org.halogenos.librehup.MediaControl",
            name = "Pause",
            non_null = true,
            get = pause,
        },
        static play_pause {
            sig = "org.halogenos.librehup.MediaControl",
            name = "PlayPause",
            non_null = true,
            get = play_pause,
        },
        static skip_to_next {
            sig = "org.halogenos.librehup.MediaControl",
            name = "SkipToNext",
            non_null = true,
            get = skip_to_next,
        },
        static skip_to_previous {
            sig = "org.halogenos.librehup.MediaControl",
            name = "SkipToPrevious",
            non_null = true,
            get = skip_to_previous,
        },
        static fast_forward {
            sig = "org.halogenos.librehup.MediaControl",
            name = "FastForward",
            non_null = true,
            get = fast_forward,
        },
        static rewind {
            sig = "org.halogenos.librehup.MediaControl",
            name = "Rewind",
            non_null = true,
            get = rewind,
        },
    },
}

pub struct DeviceSessionFollower {
    id: FollowerId,
    vm: JavaVM,
    glue: Global<MediaSessionsGlue<'static>>,
    open: bool,
}

impl DeviceSessionFollower {
    /// # Errors
    /// Returns an error before the application is registered, or the failed Kotlin call.
    pub fn open(
        apps: &HostedAppsGlue<'_>,
        access: SessionAccess,
        id: FollowerId,
    ) -> Result<Self, ApplicationError<jni::errors::Error>> {
        with_application(|env, context| {
            let glue = catching(env, |env| {
                let access = session_access(env, access)?.auto();
                MediaSessionsGlue::new(env, context, apps, &access, id.as_i64())
            })?
            .auto();
            let held = env
                .get_java_vm()
                .and_then(|vm| Ok((vm, env.new_global_ref(&*glue)?)));
            match held {
                Ok((vm, glue)) => Ok(Self {
                    id,
                    vm,
                    glue,
                    open: true,
                }),
                Err(error) => {
                    if let Err(closing) = catching(env, |env| glue.close(env)) {
                        log_warning(
                            "cannot stop following the media sessions of the device",
                            &closing,
                        );
                    }
                    Err(error)
                }
            }
        })
    }

    /// # Errors
    /// Returns the failed Kotlin call.
    pub fn control(
        &self,
        session: MediaSessionId,
        action: MediaAction,
    ) -> Result<(), FollowerError> {
        if session.follower() != self.id {
            return Ok(());
        }
        call_java(&self.vm, |env| {
            catching(env, |env| {
                let control = media_control(env, action)?.auto();
                self.glue.control(env, session.number(), &control)
            })
        })
        .map_err(FollowerError::Control)
    }

    /// # Errors
    /// Returns the failed Kotlin call.
    pub fn close(mut self) -> Result<(), FollowerError> {
        self.close_glue()
    }

    fn close_glue(&mut self) -> Result<(), FollowerError> {
        self.open = false;
        call_java(&self.vm, |env| catching(env, |env| self.glue.close(env)))
            .map_err(FollowerError::Close)
    }
}

impl Drop for DeviceSessionFollower {
    fn drop(&mut self) {
        if self.open
            && let Err(error) = self.close_glue()
        {
            log_warning(
                "cannot stop following the media sessions of the device",
                &error,
            );
        }
    }
}

/// # Errors
/// Returns an error before the application is registered, or the failed Kotlin call.
pub fn dispatch_media_key(action: MediaAction) -> Result<(), ApplicationError<jni::errors::Error>> {
    with_application(|env, context| {
        catching(env, |env| {
            let control = media_control(env, action)?.auto();
            MediaSessionsGlue::dispatch_media_key(env, context, &control)
        })
    })
}

fn session_access<'local>(
    env: &mut Env<'local>,
    access: SessionAccess,
) -> jni::errors::Result<SessionAccessGlue<'local>> {
    match access {
        SessionAccess::MediaContentControl => SessionAccessGlue::media_content_control(env),
        SessionAccess::NotificationListener => SessionAccessGlue::notification_listener(env),
        SessionAccess::Unavailable => SessionAccessGlue::unavailable(env),
    }
}

fn media_control<'local>(
    env: &mut Env<'local>,
    action: MediaAction,
) -> jni::errors::Result<MediaControlGlue<'local>> {
    match action {
        MediaAction::Play => MediaControlGlue::play(env),
        MediaAction::Pause => MediaControlGlue::pause(env),
        MediaAction::PlayPause => MediaControlGlue::play_pause(env),
        MediaAction::SkipToNext => MediaControlGlue::skip_to_next(env),
        MediaAction::SkipToPrevious => MediaControlGlue::skip_to_previous(env),
        MediaAction::FastForward => MediaControlGlue::fast_forward(env),
        MediaAction::Rewind => MediaControlGlue::rewind(env),
    }
}

#[derive(Debug)]
pub enum FollowerError {
    Control(jni::errors::Error),
    Close(jni::errors::Error),
}

impl Display for FollowerError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Control(_) => {
                "cannot send the vehicle's command to a media session of the device"
            }
            Self::Close(_) => "cannot stop following the media sessions of the device",
        })
    }
}

impl StdError for FollowerError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Control(error) | Self::Close(error) => Some(error),
        }
    }
}
