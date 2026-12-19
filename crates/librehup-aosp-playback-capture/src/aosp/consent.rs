// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::convert::Infallible;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::sync::mpsc::{Sender, channel};

use jni::objects::JObject;
use jni::refs::Global;
use jni::sys::jint;
use jni::{EnvUnowned, JavaVM};
use librehup_aosp_host::{
    AlreadyRegistered, EntryError, Handler, JavaException, Observer, PlatformCall, boundary,
    call_java, enter, log_warning,
};
use librehup_aosp_permissions::{
    AnswerError, AskError, AskOnError, NoLongerAskedStore, Permission,
};
use librehup_permissions::Grant;

use crate::aosp::java::{CaptureConsentScreen, Intent};
use crate::{ConsentAnswer, ConsentRefusal};

static OPENED: Observer<ConsentScreen> = Observer::new("the capture consent screen");

/// # Errors
/// Returns an error when an earlier call already registered an observer.
pub fn observe_consent(
    post: impl Fn(ConsentScreen) + Send + Sync + 'static,
) -> Result<(), AlreadyRegistered> {
    OPENED.register(post)
}

pub struct ScreenHandle {
    vm: JavaVM,
    screen: Global<CaptureConsentScreen<'static>>,
}

pub struct ConsentScreen(ScreenHandle);

pub struct ProjectionConsent {
    pub(crate) result_code: jint,
    pub(crate) data: Global<Intent<'static>>,
}

pub enum ProjectionAnswer {
    Given(ProjectionConsent),
    Refused(ConsentRefusal),
}

impl ProjectionAnswer {
    #[must_use]
    pub const fn answer(&self) -> ConsentAnswer {
        match self {
            Self::Given(_) => ConsentAnswer::Given,
            Self::Refused(refusal) => ConsentAnswer::Refused(*refusal),
        }
    }
}

type ProjectionReply = Result<ProjectionAnswer, JavaException>;

impl ScreenHandle {
    /// # Errors
    /// Returns a failed Java call.
    pub fn share(&self) -> jni::errors::Result<Self> {
        Ok(Self {
            vm: self.vm.clone(),
            screen: call_java(&self.vm, |env| env.new_global_ref(&self.screen))?,
        })
    }

    /// # Errors
    /// Returns a failed Java call.
    pub fn close(&self) -> jni::errors::Result<()> {
        call_java(&self.vm, |env| self.screen.close(env))
    }

    /// # Errors
    /// Returns a failed Java call, for example when the system cannot find a settings page for the
    /// request.
    pub fn open_app_settings(&self) -> jni::errors::Result<()> {
        call_java(&self.vm, |env| self.screen.open_app_settings(env))
    }

    fn is(&self, activity: &Global<JObject<'static>>) -> jni::errors::Result<bool> {
        call_java(&self.vm, |env| env.is_same_object(&self.screen, activity))
    }
}

impl ConsentScreen {
    #[must_use]
    pub const fn handle(&self) -> &ScreenHandle {
        &self.0
    }

    /// # Errors
    /// Returns a failed microphone prompt or a failed consent prompt.
    pub fn ask<S: NoLongerAskedStore>(
        &self,
        microphone_no_longer_asked: &mut S,
    ) -> Result<ProjectionAnswer, ConsentError<S::Error>> {
        if let Some(refusal) = self.ask_microphone(microphone_no_longer_asked)? {
            return Ok(ProjectionAnswer::Refused(refusal));
        }
        let (answer, answered) = channel();
        let screen = self.0.share().map_err(ConsentError::Prompt)?;
        enter(AwaitProjection(Waiting { screen, answer })).map_err(ConsentError::Wait)?;
        call_java(&self.0.vm, |env| self.0.screen.ask_projection(env))
            .map_err(ConsentError::Prompt)?;
        answered
            .recv()
            .unwrap_or(Ok(ProjectionAnswer::Refused(ConsentRefusal::ScreenClosed)))
            .map_err(ConsentError::PromptFailed)
    }

    fn ask_microphone<S: NoLongerAskedStore>(
        &self,
        no_longer_asked: &mut S,
    ) -> Result<Option<ConsentRefusal>, ConsentError<S::Error>> {
        let microphone = BTreeSet::from([Permission::RecordAudio]);
        let grants =
            match librehup_aosp_permissions::ask_on(&self.0.screen, &microphone, no_longer_asked) {
                Ok(grants) => grants,
                Err(AskOnError::Ask(AskError::Answer(
                    AnswerError::Interrupted | AnswerError::HostLost,
                ))) => {
                    return Ok(Some(ConsentRefusal::ScreenClosed));
                }
                Err(error) => return Err(ConsentError::Microphone(error)),
            };
        match grants.get(&Permission::RecordAudio) {
            Some(Grant::Granted) => Ok(None),
            Some(Grant::Denied) => Ok(Some(ConsentRefusal::MicrophoneDenied)),
            Some(Grant::DeniedNoLongerAsked) => Ok(Some(ConsentRefusal::MicrophoneNoLongerAsked)),
            None => Err(ConsentError::MicrophoneUnanswered),
        }
    }
}

impl Drop for ConsentScreen {
    fn drop(&mut self) {
        if let Err(error) = self.0.close() {
            log_warning("cannot close the capture consent screen", &error);
        }
    }
}

struct Waiting {
    screen: ScreenHandle,
    answer: Sender<ProjectionReply>,
}

#[derive(Default)]
struct ConsentHandler {
    waiting: Option<Waiting>,
}

struct AwaitProjection(Waiting);
struct ProjectionAnswered(ProjectionReply);
struct ScreenClosed(Global<JObject<'static>>);

impl PlatformCall for AwaitProjection {
    type Owner = ConsentHandler;
}

impl PlatformCall for ProjectionAnswered {
    type Owner = ConsentHandler;
}

impl PlatformCall for ScreenClosed {
    type Owner = ConsentHandler;
}

impl Handler<AwaitProjection> for ConsentHandler {
    type Output = ();
    type Error = Infallible;

    fn handle(&mut self, call: AwaitProjection) -> Result<Self::Output, Self::Error> {
        self.waiting = Some(call.0);
        Ok(())
    }
}

impl Handler<ProjectionAnswered> for ConsentHandler {
    type Output = ();
    type Error = UnclaimedAnswer;

    fn handle(&mut self, call: ProjectionAnswered) -> Result<Self::Output, Self::Error> {
        self.waiting
            .take()
            .ok_or(UnclaimedAnswer)?
            .answer
            .send(call.0)
            .map_err(|_unclaimed| UnclaimedAnswer)
    }
}

impl Handler<ScreenClosed> for ConsentHandler {
    type Output = ();
    type Error = jni::errors::Error;

    fn handle(&mut self, call: ScreenClosed) -> Result<Self::Output, Self::Error> {
        let Some(waiting) = &self.waiting else {
            return Ok(());
        };
        if waiting.screen.is(&call.0)? {
            self.waiting = None;
        }
        Ok(())
    }
}

#[derive(Debug)]
pub struct UnclaimedAnswer;

impl Display for UnclaimedAnswer {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("no request for the consent to capture waits for this answer")
    }
}

impl StdError for UnclaimedAnswer {}

#[derive(Debug)]
pub enum ConsentError<E> {
    Microphone(AskOnError<E>),
    MicrophoneUnanswered,
    Wait(EntryError<Infallible>),
    Prompt(jni::errors::Error),
    PromptFailed(JavaException),
}

impl<E> Display for ConsentError<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Microphone(_) => "cannot ask for the permission to record audio",
            Self::MicrophoneUnanswered => {
                "the answer to the permission prompt does not include recording audio"
            }
            Self::Wait(_) => "cannot wait for the consent to capture",
            Self::Prompt(_) | Self::PromptFailed(_) => "cannot ask for the consent to capture",
        })
    }
}

impl<E: StdError + 'static> StdError for ConsentError<E> {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Microphone(error) => Some(error),
            Self::Wait(error) => Some(error),
            Self::Prompt(error) => Some(error),
            Self::PromptFailed(error) => Some(error),
            Self::MicrophoneUnanswered => None,
        }
    }
}

// SAFETY: The JVM binds `external fun captureConsentOpened(screen: CaptureConsent)` of
// NativeEntry.kt only to an exported symbol with this JNI name, so the entry has no safe form. Its
// (JNIEnv, jobject, CaptureConsent) -> void parameters were compared with that declaration by hand,
// and the safe jni wrappers keep that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_captureConsentOpened")]
pub extern "system" fn capture_consent_opened(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    activity: JObject<'_>,
) {
    boundary(&mut env, |env| {
        let screen = env.cast_local::<CaptureConsentScreen>(activity)?;
        let screen = ConsentScreen(ScreenHandle {
            vm: env.get_java_vm()?,
            screen: env.new_global_ref(screen)?,
        });
        OPENED.notify(screen).map_err(EntryError::Process)
    });
}

// SAFETY: The JVM binds `external fun captureConsentGiven(resultCode: Int, data: Intent)` of
// NativeEntry.kt only to an exported symbol with this JNI name, so the entry has no safe form. Its
// (JNIEnv, jobject, int, Intent) -> void parameters were compared with that declaration by hand, and
// the safe jni wrappers keep that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_captureConsentGiven")]
pub extern "system" fn capture_consent_given(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    result_code: jint,
    data: JObject<'_>,
) {
    boundary(&mut env, |env| {
        let data = env.cast_local::<Intent>(data)?;
        let consent = ProjectionConsent {
            result_code,
            data: env.new_global_ref(data)?,
        };
        enter(ProjectionAnswered(Ok(ProjectionAnswer::Given(consent))))
    });
}

// SAFETY: The JVM binds `external fun captureConsentDeclined()` of NativeEntry.kt only to an
// exported symbol with this JNI name, so the entry has no safe form. Its (JNIEnv, jobject) -> void
// parameters were compared with that declaration by hand, and the safe jni wrappers keep that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_captureConsentDeclined")]
pub extern "system" fn capture_consent_declined(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    boundary(&mut env, |_env| {
        enter(ProjectionAnswered(Ok(ProjectionAnswer::Refused(
            ConsentRefusal::ProjectionDeclined,
        ))))
    });
}

// SAFETY: The JVM binds `external fun captureConsentFailed(failure: Throwable)` of NativeEntry.kt
// only to an exported symbol with this JNI name, so the entry has no safe form. Its (JNIEnv,
// jobject, Throwable) -> void parameters were compared with that declaration by hand, and the safe
// jni wrappers keep that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_captureConsentFailed")]
pub extern "system" fn capture_consent_failed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    failure: JObject<'_>,
) {
    boundary(&mut env, |env| {
        let failure = JavaException::from_throwable(env, &failure)?;
        enter(ProjectionAnswered(Err(failure)))
    });
}

// SAFETY: The JVM binds `external fun captureConsentClosed(screen: CaptureConsent)` of
// NativeEntry.kt only to an exported symbol with this JNI name, so the entry has no safe form. Its
// (JNIEnv, jobject, CaptureConsent) -> void parameters were compared with that declaration by hand,
// and the safe jni wrappers keep that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_captureConsentClosed")]
pub extern "system" fn capture_consent_closed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    activity: JObject<'_>,
) {
    boundary(&mut env, |env| {
        let activity = env.new_global_ref(activity)?;
        enter(ScreenClosed(activity))
    });
}
