// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use librehup_aosp_host::{ApplicationError, EntryError};
use librehup_aosp_permissions::SessionAccess;
use librehup_aosp_screen::FactsError;
use librehup_aosp_service::{AccessNotice, ConnectionNotice, NoticeError};

use crate::ServiceFailure;
use crate::words::device_words;

pub(crate) struct Foreground;

pub(crate) fn start() -> Result<Foreground, ServiceFailure> {
    let words = device_words().map_err(ServiceFailure::ReadLanguage)?;
    let notice = ConnectionNotice {
        channel: words.connection_channel.to_owned(),
        title: words.connection_title.to_owned(),
    };
    let started = librehup_aosp_service::start(notice).map_err(ServiceFailure::Request)?;
    started
        .recv()
        .map_err(ServiceFailure::StartAnswerStopped)?
        .map_err(ServiceFailure::Start)?;
    Ok(Foreground)
}

pub(crate) fn stop() -> Result<(), ServiceFailure> {
    librehup_aosp_service::stop().map_err(ServiceFailure::Stop)
}

/// # Errors
/// Returns a failed read of the access or of the language, or a notice that cannot be posted.
pub fn show_access_notice() -> Result<(), AccessNoticeError> {
    let access =
        librehup_aosp_permissions::current_session_access().map_err(AccessNoticeError::Access)?;
    if access != SessionAccess::Unavailable {
        return Ok(());
    }
    let words = device_words().map_err(AccessNoticeError::ReadLanguage)?;
    librehup_aosp_service::post_access_notice(AccessNotice {
        channel: words.requests_channel.to_owned(),
        title: words.access_notice_title.to_owned(),
        body: words.access_notice_body.to_owned(),
        app_info: words.access_notice_app_info.to_owned(),
    })
    .map_err(AccessNoticeError::Post)
}

#[derive(Debug)]
pub enum AccessNoticeError {
    Access(ApplicationError<jni::errors::Error>),
    ReadLanguage(ApplicationError<FactsError>),
    Post(EntryError<NoticeError>),
}

impl Display for AccessNoticeError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Access(_) => "cannot read whether librehup may read the media of other apps",
            Self::ReadLanguage(_) => "cannot read the language of the notification access notice",
            Self::Post(_) => "cannot post the notification access notice",
        })
    }
}

impl StdError for AccessNoticeError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Access(error) => Some(error),
            Self::ReadLanguage(error) => Some(error),
            Self::Post(error) => Some(error),
        }
    }
}
