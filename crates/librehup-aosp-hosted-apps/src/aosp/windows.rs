// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::TryFromIntError;
use std::sync::Arc;
use std::time::Duration;

use jni::objects::{JObject, JString};
use jni::refs::{Global, Reference};
use jni::{Env, JavaVM, bind_java_type};
use librehup_aosp_host::{ApplicationError, call_java, load_app_class, with_application};
use librehup_hosted_apps::HostedWindow;
use librehup_hosted_windows::{
    AppWindows, FieldEdit, FieldId, FieldRequest, Finger, TimedTouch, TouchPhase, UnhostedEdit,
    WindowCall, WindowRole, WindowValues,
};
use num_traits::ToPrimitive;

use crate::aosp::binder::{HostedAppsGlue, PlatformBinder};
use crate::aosp::constants;
use crate::aosp::text_fields::{ContractEdit, TextEditParcel};
use crate::aosp::window_values::{ValueCodes, WindowValuesParcel};

const NO_META_KEYS: i32 = 0;

const CONTRACT_FINGER: Finger = Finger::FIRST;

bind_java_type! {
    HostedAppsWindows => org.halogenos.librehup.HostedAppsWindows,
    type_map = {
        HostedAppsGlue => org.halogenos.librehup.HostedApps,
        WindowValuesParcel => org.halogenos.librehup.projected.contract.WindowValuesParcel,
        MotionEvent => android.view.MotionEvent,
        TextEditParcel => org.halogenos.librehup.projected.contract.TextEditParcel,
    },
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &HostedAppsWindows::class_name())
        },
    },
    constructors {
        fn new(apps: HostedAppsGlue),
    },
    methods {
        fn open_home(
            binding: jlong,
            window: jint,
            surface: android.view.Surface,
            values: WindowValuesParcel,
        ),
        fn open_card(
            binding: jlong,
            window: jint,
            name: JString,
            surface: android.view.Surface,
            values: WindowValuesParcel,
        ),
        fn open_page(
            binding: jlong,
            window: jint,
            name: JString,
            surface: android.view.Surface,
            values: WindowValuesParcel,
        ),
        fn resize_window(
            binding: jlong,
            window: jint,
            surface: android.view.Surface,
            values: WindowValuesParcel,
        ),
        fn update_window(binding: jlong, window: jint, values: WindowValuesParcel),
        fn show_window(binding: jlong, window: jint),
        fn stop_window(binding: jlong, window: jint),
        fn close_window(binding: jlong, window: jint),
        fn touch(binding: jlong, window: jint, event: MotionEvent),
        fn back(binding: jlong, window: jint),
        fn edit_text(binding: jlong, window: jint, session: jlong, edit: TextEditParcel),
    },
}

bind_java_type! {
    MotionEvent => android.view.MotionEvent,
    methods {
        static fn obtain(
            down_time: jlong,
            event_time: jlong,
            action: jint,
            x: jfloat,
            y: jfloat,
            meta_state: jint,
        ) -> MotionEvent,
        fn set_source(source: jint),
    },
}

#[derive(Clone)]
pub struct PlatformWindows {
    vm: JavaVM,
    glue: Arc<Global<HostedAppsWindows<'static>>>,
}

impl PlatformWindows {
    /// # Errors
    /// Returns an error before the application is registered, or the failed JNI call.
    pub fn new(binder: &PlatformBinder) -> Result<Self, ApplicationError<jni::errors::Error>> {
        with_application(|env, _context| {
            let glue = HostedAppsWindows::new(env, binder.glue())?;
            Ok(Self {
                vm: env.get_java_vm()?,
                glue: Arc::new(env.new_global_ref(glue)?),
            })
        })
    }

    /// # Errors
    /// Returns an error for an edit that the contract does not take, or the failed Kotlin call.
    pub fn edit_text(
        &self,
        window: &HostedWindow,
        field: FieldId,
        request: FieldRequest,
    ) -> Result<(), WindowCallError> {
        let edit = FieldEdit::of(request)
            .and_then(ContractEdit::of)
            .map_err(WindowCallError::UnhostedEdit)?;
        let Some(edit) = edit else {
            return Ok(());
        };
        let (binding, id) = (window.binding.as_i64(), window.window.as_i32());
        self.kotlin(|env, glue| {
            let edit = edit.to_parcel(env)?;
            glue.edit_text(env, binding, id, field.get(), &edit)
        })
    }

    fn kotlin(
        &self,
        call: impl FnOnce(&mut Env<'_>, &HostedAppsWindows<'static>) -> jni::errors::Result<()>,
    ) -> Result<(), WindowCallError> {
        call_java(&self.vm, |env| call(env, &self.glue)).map_err(WindowCallError::Kotlin)
    }
}

impl AppWindows for PlatformWindows {
    type Window = HostedWindow;
    type Surface = Global<JObject<'static>>;
    type Error = WindowCallError;

    fn call(
        &mut self,
        window: &HostedWindow,
        call: WindowCall<'_, Self::Surface>,
    ) -> Result<(), WindowCallError> {
        let (binding, id) = (window.binding.as_i64(), window.window.as_i32());
        match call {
            WindowCall::Open {
                role,
                surface,
                values,
                ..
            } => {
                let values = value_codes(values)?;
                self.kotlin(|env, glue| {
                    let values = values.to_parcel(env)?;
                    match role {
                        WindowRole::Home => glue.open_home(env, binding, id, surface, &values),
                        WindowRole::Card(name) => {
                            let name = env.new_string(name.as_str())?;
                            glue.open_card(env, binding, id, &name, surface, &values)
                        }
                        WindowRole::App(page) => {
                            let name = match page {
                                Some(page) => env.new_string(page.as_str())?,
                                None => JString::null(),
                            };
                            glue.open_page(env, binding, id, &name, surface, &values)
                        }
                    }
                })
            }
            WindowCall::Resize { surface, values } => {
                let values = value_codes(values)?;
                self.kotlin(|env, glue| {
                    let values = values.to_parcel(env)?;
                    glue.resize_window(env, binding, id, surface, &values)
                })
            }
            WindowCall::Update(values) => {
                let values = value_codes(values)?;
                self.kotlin(|env, glue| {
                    let values = values.to_parcel(env)?;
                    glue.update_window(env, binding, id, &values)
                })
            }
            WindowCall::Show => self.kotlin(|env, glue| glue.show_window(env, binding, id)),
            WindowCall::Stop => self.kotlin(|env, glue| glue.stop_window(env, binding, id)),
            WindowCall::Close => self.kotlin(|env, glue| glue.close_window(env, binding, id)),
            WindowCall::Back => self.kotlin(|env, glue| glue.back(env, binding, id)),
            WindowCall::Touch(touch) if touch.touch.finger != CONTRACT_FINGER => Ok(()),
            WindowCall::Touch(touch) => {
                let touch = TouchCodes::try_from(touch)?;
                self.kotlin(|env, glue| {
                    let event = touch.to_event(env)?;
                    glue.touch(env, binding, id, &event)
                })
            }
        }
    }
}

fn value_codes(values: &WindowValues) -> Result<ValueCodes, WindowCallError> {
    ValueCodes::try_from(values).map_err(WindowCallError::Values)
}

#[derive(Clone, Copy, Debug)]
struct TouchCodes {
    down_time: i64,
    event_time: i64,
    action: i32,
    x: f32,
    y: f32,
}

impl TryFrom<TimedTouch> for TouchCodes {
    type Error = WindowCallError;

    fn try_from(timed: TimedTouch) -> Result<Self, WindowCallError> {
        let (x, y) = (timed.touch.x, timed.touch.y);
        Ok(Self {
            down_time: millis(timed.down_at)?,
            event_time: millis(timed.at)?,
            action: match timed.touch.phase {
                TouchPhase::Down => constants::ACTION_DOWN,
                TouchPhase::Move => constants::ACTION_MOVE,
                TouchPhase::Up => constants::ACTION_UP,
                TouchPhase::Cancel => constants::ACTION_CANCEL,
            },
            x: x.to_f32().ok_or(WindowCallError::Position(x))?,
            y: y.to_f32().ok_or(WindowCallError::Position(y))?,
        })
    }
}

impl TouchCodes {
    fn to_event<'local>(self, env: &mut Env<'local>) -> jni::errors::Result<MotionEvent<'local>> {
        let event = MotionEvent::obtain(
            env,
            self.down_time,
            self.event_time,
            self.action,
            self.x,
            self.y,
            NO_META_KEYS,
        )?;
        event.set_source(env, constants::SOURCE_TOUCHSCREEN)?;
        Ok(event)
    }
}

#[derive(Debug)]
pub enum WindowCallError {
    Values(TryFromIntError),
    Clock(TryFromIntError),
    Position(f64),
    UnhostedEdit(UnhostedEdit),
    Kotlin(jni::errors::Error),
}

impl Display for WindowCallError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Values(_) => {
                formatter.write_str("the values of a window do not fit the contract")
            }
            Self::Clock(_) => formatter.write_str("the time of a touch does not fit a Java long"),
            Self::Position(coordinate) => {
                write!(
                    formatter,
                    "the touch at {coordinate} does not fit a Java float"
                )
            }
            Self::UnhostedEdit(edit) => Display::fmt(edit, formatter),
            Self::Kotlin(_) => {
                formatter.write_str("the Kotlin call for a window of a hosted app failed")
            }
        }
    }
}

impl StdError for WindowCallError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Values(error) | Self::Clock(error) => Some(error),
            Self::Position(_) | Self::UnhostedEdit(_) => None,
            Self::Kotlin(error) => Some(error),
        }
    }
}

fn millis(time: Duration) -> Result<i64, WindowCallError> {
    i64::try_from(time.as_millis()).map_err(WindowCallError::Clock)
}
