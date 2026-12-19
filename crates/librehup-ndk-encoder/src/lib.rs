// SPDX-License-Identifier: GPL-3.0-only
#![cfg_attr(not(target_os = "android"), forbid(unsafe_code))]

#[cfg(target_os = "android")]
mod aosp;
#[cfg(any(target_os = "android", test))]
mod codec_configuration;
mod output;
mod settings;
#[cfg(any(target_os = "android", test))]
mod validated;

#[cfg(target_os = "android")]
pub use aosp::{
    ChosenEncoder, CodecDiscoveryError, Encoder, EncoderError, EncoderEvent, EncoderName,
    EncoderOutput, InputSurface, OptionalKey, RefusedKey, StartedEncoder, StartupFrameError,
    choose_encoders, encode_startup_frame,
};
#[cfg(target_os = "android")]
pub use output::OutputBufferError;
pub use output::{BufferFlags, EncodedBuffer, OutputError};
pub use settings::{EncoderPriority, EncoderSettings, StartupFrameRect};
#[cfg(target_os = "android")]
pub use validated::{Setting, SettingsError};
