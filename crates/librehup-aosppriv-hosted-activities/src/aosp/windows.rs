// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::{NonZeroU32, TryFromIntError};
use std::sync::atomic::{AtomicI64, Ordering};

use jni::objects::JObject;
use jni::refs::Global;
use jni::refs::Reference;
use jni::sys::{jint, jlong};
use jni::{Env, JavaVM, bind_java_type};
use librehup_aosp_host::{application_context, call_java, java_vm, load_app_class, log_warning};
use librehup_hosted_windows::{
    AppWindows, Appearance, FieldEdit, FieldId, FieldRequest, ShownField, TimedTouch, TouchPhase,
    UnhostedEdit, WindowCall, WindowValues,
};
use librehup_shell_model::ActivityName;
use num_traits::ToPrimitive;

use crate::aosp::caught;
use crate::aosp::emptied::{DisplayActivityForegrounded, DisplayEmptied};
use crate::aosp::field_edit::EditorEdit;
use crate::aosp::text_fields::FieldReport;
use crate::constants;
use crate::{ActivityWindow, ClosePlan, DisplaySlots, InsetStrips, OpenPlan, TouchPointer};

bind_java_type! {
    Context => android.content.Context,
}

bind_java_type! {
    DisplaySizeCodes => org.halogenos.librehup.DisplaySize,
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &DisplaySizeCodes::class_name())
        },
    },
    constructors {
        fn new(width: jint, height: jint, density_dpi: jint),
    },
}

bind_java_type! {
    DisplayInsetsCodes => org.halogenos.librehup.DisplayInsets,
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &DisplayInsetsCodes::class_name())
        },
    },
    constructors {
        fn new(left: jint, top: jint, right: jint, bottom: jint),
    },
}

bind_java_type! {
    DisplayValuesCodes => org.halogenos.librehup.DisplayValues,
    type_map = {
        DisplaySizeCodes => org.halogenos.librehup.DisplaySize,
        DisplayInsetsCodes => org.halogenos.librehup.DisplayInsets,
    },
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &DisplayValuesCodes::class_name())
        },
    },
    constructors {
        fn new(size: DisplaySizeCodes, insets: DisplayInsetsCodes, night_mode: jboolean),
    },
}

bind_java_type! {
    DisplayTouchCodes => org.halogenos.librehup.DisplayTouch,
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &DisplayTouchCodes::class_name())
        },
    },
    constructors {
        fn new(
            pointer: jint,
            action: jint,
            tool: jint,
            x: jfloat,
            y: jfloat,
            event_time_nanos: jlong,
        ),
    },
}

bind_java_type! {
    HostedActivitiesGlue => org.halogenos.librehup.HostedActivities,
    type_map = {
        Context => android.content.Context,
        DisplaySizeCodes => org.halogenos.librehup.DisplaySize,
        DisplayInsetsCodes => org.halogenos.librehup.DisplayInsets,
        DisplayValuesCodes => org.halogenos.librehup.DisplayValues,
        DisplayTouchCodes => org.halogenos.librehup.DisplayTouch,
    },
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &HostedActivitiesGlue::class_name())
        },
    },
    constructors {
        fn new(context: Context, registration: jlong, refresh_rate: jfloat),
    },
    methods {
        fn open(
            package_name: JString,
            class_name: JString,
            values: DisplayValuesCodes,
            surface: android.view.Surface,
            shown: jboolean,
        ) -> jint,
        fn reopen(
            display: jint,
            values: DisplayValuesCodes,
            surface: android.view.Surface,
            shown: jboolean,
        ),
        fn park(display: jint),
        fn resize(display: jint, size: DisplaySizeCodes, surface: android.view.Surface),
        fn set_insets(display: jint, insets: DisplayInsetsCodes),
        fn set_night_mode(display: jint, night_mode: jboolean),
        fn show(display: jint),
        fn stop(display: jint),
        fn touch(display: jint, touch: DisplayTouchCodes),
        fn press_key(display: jint, key_code: jint),
        fn close(display: jint),
        fn close_all(),
    },
}

static NEXT_REGISTRATION: AtomicI64 = AtomicI64::new(1);

#[derive(Clone, Copy)]
struct DisplayMeta {
    insets: InsetCodes,
    night_mode: bool,
}

pub struct ActivityWindows {
    vm: JavaVM,
    glue: Global<HostedActivitiesGlue<'static>>,
    registration: jlong,
    slots: DisplaySlots<DisplayMeta>,
}

impl ActivityWindows {
    /// # Errors
    /// Returns an error before the application is registered, or the failed Java call.
    pub fn new(frames_per_second: NonZeroU32) -> Result<Self, ActivityWindowsError> {
        let (Some(vm), Some(context)) = (java_vm(), application_context()) else {
            return Err(ActivityWindowsError::NoApplication);
        };
        let refresh_rate = u16::try_from(frames_per_second.get())
            .map(f32::from)
            .map_err(ActivityWindowsError::RefreshRate)?;
        let registration = NEXT_REGISTRATION.fetch_add(1, Ordering::Relaxed);
        let glue = call_java(vm, |env| {
            let context = env.as_cast::<Context>(context)?;
            let glue = caught(env, |env| {
                HostedActivitiesGlue::new(env, &context, registration, refresh_rate)
            })?;
            env.new_global_ref(glue)
        })
        .map_err(ActivityWindowsError::Java)?;
        Ok(Self {
            vm: vm.clone(),
            glue,
            registration,
            slots: DisplaySlots::new(),
        })
    }

    #[must_use]
    pub fn emptied(&mut self, emptied: DisplayEmptied) -> Option<&ActivityWindow> {
        if emptied.registration != self.registration {
            return None;
        }
        self.slots.mark_exited(emptied.display)
    }

    #[must_use]
    pub fn foregrounded(
        &self,
        foregrounded: DisplayActivityForegrounded,
    ) -> Option<(&ActivityName, String)> {
        if foregrounded.registration != self.registration {
            return None;
        }
        self.slots
            .foregrounded_activity(foregrounded.display)
            .map(|activity| (activity, foregrounded.top_package))
    }

    /// # Errors
    /// Returns the failed Kotlin call when closing the parked display fails.
    pub fn discard_parked(&mut self, activity: &ActivityName) -> Result<(), ActivityCallError> {
        let Some(id) = self.slots.discard_parked(activity) else {
            return Ok(());
        };
        let closed = self.kotlin(|env, glue| glue.close(env, id));
        self.slots.clear_parked(id);
        closed
    }

    #[must_use]
    pub fn shown_field(
        &self,
        report: FieldReport,
    ) -> Option<(&ActivityWindow, Option<ShownField>)> {
        self.slots
            .window_on(report.display)
            .map(|window| (window, report.field))
    }

    /// # Errors
    /// Returns an error when the window has no display, for an edit that hosted fields do not
    /// take, or the failed Kotlin call.
    pub fn edit_field(
        &self,
        window: &ActivityWindow,
        field: FieldId,
        request: FieldRequest,
    ) -> Result<(), ActivityCallError> {
        let display = self.display(window)?;
        let field = field.get();
        let edit = FieldEdit::of(request)
            .and_then(EditorEdit::of)
            .map_err(ActivityCallError::UnhostedEdit)?;
        call_java(&self.vm, |env| {
            caught(env, |env| edit.send(env, display, field))
        })
        .map_err(ActivityCallError::Kotlin)
    }

    fn open_display(
        &self,
        window: &ActivityWindow,
    ) -> Result<(jint, DisplayMeta), ActivityCallError> {
        self.slots
            .get(window)
            .map(|shown| (shown.id, shown.meta))
            .ok_or_else(|| ActivityCallError::NotOpen(window.clone()))
    }

    fn display(&self, window: &ActivityWindow) -> Result<jint, ActivityCallError> {
        self.open_display(window).map(|(id, _)| id)
    }

    fn kotlin<T>(
        &self,
        call: impl FnOnce(&mut Env<'_>, &HostedActivitiesGlue<'static>) -> jni::errors::Result<T>,
    ) -> Result<T, ActivityCallError> {
        call_java(&self.vm, |env| caught(env, |env| call(env, &self.glue)))
            .map_err(ActivityCallError::Kotlin)
    }

    fn open(
        &mut self,
        window: &ActivityWindow,
        surface: &Global<JObject<'static>>,
        values: &WindowValues,
        shown: bool,
    ) -> Result<(), ActivityCallError> {
        let size = DisplaySize::try_from(values)?;
        let insets = InsetCodes::try_from(values)?;
        let night_mode = is_night(values);
        let meta = DisplayMeta { insets, night_mode };
        match self.slots.plan_open(window) {
            OpenPlan::Reopen { id } => {
                self.kotlin(|env, glue| {
                    let size = size.to_java(env)?;
                    let insets = insets.to_java(env)?;
                    let values = DisplayValuesCodes::new(env, &size, &insets, night_mode)?;
                    glue.reopen(env, id, &values, surface, shown)
                })?;
                self.slots.commit_reopen(window.clone(), id, meta);
                Ok(())
            }
            OpenPlan::ReplaceParked { close_parked } => {
                if let Err(error) = self.kotlin(|env, glue| glue.close(env, close_parked)) {
                    log_warning("cannot close superseded parked activity display", &error);
                }
                self.slots.clear_parked(close_parked);
                self.open_fresh(window, surface, &size, meta, shown)
            }
            OpenPlan::OpenFresh => self.open_fresh(window, surface, &size, meta, shown),
        }
    }

    fn open_fresh(
        &mut self,
        window: &ActivityWindow,
        surface: &Global<JObject<'static>>,
        size: &DisplaySize,
        meta: DisplayMeta,
        shown: bool,
    ) -> Result<(), ActivityCallError> {
        let activity = window.activity();
        let id = self.kotlin(|env, glue| {
            let package = env.new_string(activity.package())?;
            let class = env.new_string(activity.class())?;
            let size = size.to_java(env)?;
            let insets = meta.insets.to_java(env)?;
            let values = DisplayValuesCodes::new(env, &size, &insets, meta.night_mode)?;
            glue.open(env, &package, &class, &values, surface, shown)
        })?;
        self.slots.commit_open(window.clone(), id, meta);
        Ok(())
    }

    fn resize(
        &mut self,
        window: &ActivityWindow,
        surface: &Global<JObject<'static>>,
        values: &WindowValues,
    ) -> Result<(), ActivityCallError> {
        let (id, open) = self.open_display(window)?;
        let size = DisplaySize::try_from(values)?;
        let insets = InsetCodes::try_from(values)?;
        let night_mode = is_night(values);
        let insets_changed = insets != open.insets;
        let night_changed = night_mode != open.night_mode;
        self.kotlin(|env, glue| {
            let size = size.to_java(env)?;
            glue.resize(env, id, &size, surface)?;
            if insets_changed {
                let insets = insets.to_java(env)?;
                glue.set_insets(env, id, &insets)?;
            }
            if night_changed {
                glue.set_night_mode(env, id, night_mode)?;
            }
            Ok(())
        })?;
        if let Some(stored) = self.slots.get_mut(window) {
            stored.meta = DisplayMeta { insets, night_mode };
        }
        Ok(())
    }

    fn update(
        &mut self,
        window: &ActivityWindow,
        values: &WindowValues,
    ) -> Result<(), ActivityCallError> {
        let (id, open) = self.open_display(window)?;
        let insets = InsetCodes::try_from(values)?;
        let night_mode = is_night(values);
        let insets_changed = insets != open.insets;
        let night_changed = night_mode != open.night_mode;
        if !insets_changed && !night_changed {
            return Ok(());
        }
        self.kotlin(|env, glue| {
            if insets_changed {
                let insets = insets.to_java(env)?;
                glue.set_insets(env, id, &insets)?;
            }
            if night_changed {
                glue.set_night_mode(env, id, night_mode)?;
            }
            Ok(())
        })?;
        if let Some(stored) = self.slots.get_mut(window) {
            stored.meta = DisplayMeta { insets, night_mode };
        }
        Ok(())
    }

    fn close(&mut self, window: &ActivityWindow) -> Result<(), ActivityCallError> {
        let plan = self
            .slots
            .plan_close(window)
            .ok_or_else(|| ActivityCallError::NotOpen(window.clone()))?;
        match plan {
            ClosePlan::Destroy { id } => {
                let closed = self.kotlin(|env, glue| glue.close(env, id));
                self.slots.commit_destroy(window);
                closed
            }
            ClosePlan::Park {
                id,
                close_previous_parked,
            } => {
                if let Some(previous_id) = close_previous_parked {
                    if let Err(error) = self.kotlin(|env, glue| glue.close(env, previous_id)) {
                        log_warning(
                            "cannot close previously parked hosted activity display",
                            &error,
                        );
                    }
                    self.slots.clear_parked(previous_id);
                }
                match self.kotlin(|env, glue| glue.park(env, id)) {
                    Ok(()) => {
                        self.slots.commit_park(window);
                        Ok(())
                    }
                    Err(error) => {
                        if let Err(close_error) = self.kotlin(|env, glue| glue.close(env, id)) {
                            log_warning(
                                "cannot close hosted activity display after park failed",
                                &close_error,
                            );
                        }
                        self.slots.commit_destroy(window);
                        Err(error)
                    }
                }
            }
        }
    }

    fn touch(&self, display: jint, timed: TimedTouch) -> Result<(), ActivityCallError> {
        let Some(touch) = TouchCodes::of(timed)? else {
            return Ok(());
        };
        self.kotlin(|env, glue| {
            let touch = touch.to_java(env)?;
            glue.touch(env, display, &touch)
        })
    }
}

impl AppWindows for ActivityWindows {
    type Window = ActivityWindow;
    type Surface = Global<JObject<'static>>;
    type Error = ActivityCallError;

    fn call(
        &mut self,
        window: &ActivityWindow,
        call: WindowCall<'_, Self::Surface>,
    ) -> Result<(), ActivityCallError> {
        match call {
            WindowCall::Open {
                surface,
                values,
                shown,
                ..
            } => self.open(window, surface, values, shown),
            WindowCall::Close => self.close(window),
            WindowCall::Resize { surface, values } => self.resize(window, surface, values),
            WindowCall::Update(values) => self.update(window, values),
            WindowCall::Show => {
                let display = self.display(window)?;
                self.kotlin(|env, glue| glue.show(env, display))
            }
            WindowCall::Stop => {
                let display = self.display(window)?;
                self.kotlin(|env, glue| glue.stop(env, display))
            }
            WindowCall::Touch(timed) => self.touch(self.display(window)?, timed),
            WindowCall::Back => {
                let display = self.display(window)?;
                self.kotlin(|env, glue| glue.press_key(env, display, constants::KEYCODE_BACK))
            }
        }
    }
}

impl Drop for ActivityWindows {
    fn drop(&mut self) {
        if let Err(error) = self.kotlin(|env, glue| glue.close_all(env)) {
            log_warning("cannot close the displays of the hosted activities", &error);
        }
    }
}

struct DisplaySize {
    width: jint,
    height: jint,
    density_dpi: jint,
}

impl TryFrom<&WindowValues> for DisplaySize {
    type Error = ActivityCallError;

    fn try_from(values: &WindowValues) -> Result<Self, ActivityCallError> {
        let code = |value: u32| jint::try_from(value).map_err(ActivityCallError::Size);
        Ok(Self {
            width: code(values.size.width)?,
            height: code(values.size.height)?,
            density_dpi: code(values.density_dpi.get())?,
        })
    }
}

impl DisplaySize {
    fn to_java<'local>(
        &self,
        env: &mut Env<'local>,
    ) -> jni::errors::Result<DisplaySizeCodes<'local>> {
        DisplaySizeCodes::new(env, self.width, self.height, self.density_dpi)
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct InsetCodes {
    left: jint,
    top: jint,
    right: jint,
    bottom: jint,
}

impl InsetCodes {
    fn to_java<'local>(
        self,
        env: &mut Env<'local>,
    ) -> jni::errors::Result<DisplayInsetsCodes<'local>> {
        DisplayInsetsCodes::new(env, self.left, self.top, self.right, self.bottom)
    }
}

impl TryFrom<&WindowValues> for InsetCodes {
    type Error = ActivityCallError;

    fn try_from(values: &WindowValues) -> Result<Self, ActivityCallError> {
        let strips = InsetStrips::clearing(&values.insets, values.size);
        let code = |depth: u32| jint::try_from(depth).map_err(ActivityCallError::Size);
        Ok(Self {
            left: code(strips.left)?,
            top: code(strips.top)?,
            right: code(strips.right)?,
            bottom: code(strips.bottom)?,
        })
    }
}

struct TouchCodes {
    pointer: jint,
    action: jint,
    tool: jint,
    x: f32,
    y: f32,
    event_time_nanos: jlong,
}

impl TouchCodes {
    fn to_java<'local>(
        &self,
        env: &mut Env<'local>,
    ) -> jni::errors::Result<DisplayTouchCodes<'local>> {
        DisplayTouchCodes::new(
            env,
            self.pointer,
            self.action,
            self.tool,
            self.x,
            self.y,
            self.event_time_nanos,
        )
    }

    fn of(timed: TimedTouch) -> Result<Option<Self>, ActivityCallError> {
        let touch = timed.touch;
        let Some(pointer) = TouchPointer::of(touch.finger) else {
            return Ok(None);
        };
        let (action, tool) = match touch.phase {
            TouchPhase::Down => (constants::TOUCH_DOWN, constants::TOOL_FINGER),
            TouchPhase::Move => (constants::TOUCH_MOVE, constants::TOOL_FINGER),
            TouchPhase::Up => (constants::TOUCH_UP, constants::TOOL_FINGER),
            TouchPhase::Cancel => (constants::TOUCH_CANCEL, constants::TOOL_PALM),
        };
        Ok(Some(Self {
            pointer: pointer.id(),
            action,
            tool,
            x: position(touch.x)?,
            y: position(touch.y)?,
            event_time_nanos: jlong::try_from(timed.at.as_nanos())
                .map_err(ActivityCallError::Clock)?,
        }))
    }
}

fn is_night(values: &WindowValues) -> bool {
    matches!(values.screen.appearance, Appearance::Dark)
}

fn position(coordinate: f64) -> Result<f32, ActivityCallError> {
    coordinate
        .to_f32()
        .ok_or(ActivityCallError::Position(coordinate))
}

#[derive(Debug)]
pub enum ActivityWindowsError {
    NoApplication,
    RefreshRate(TryFromIntError),
    Java(jni::errors::Error),
}

impl Display for ActivityWindowsError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::NoApplication => "the application is not registered yet",
            Self::RefreshRate(_) => "the frame rate of the vehicle screen does not fit a display",
            Self::Java(_) => "cannot make the host of the activities on the vehicle screen",
        })
    }
}

impl StdError for ActivityWindowsError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::NoApplication => None,
            Self::RefreshRate(error) => Some(error),
            Self::Java(error) => Some(error),
        }
    }
}

#[derive(Debug)]
pub enum ActivityCallError {
    NotOpen(ActivityWindow),
    Size(TryFromIntError),
    Position(f64),
    Clock(TryFromIntError),
    UnhostedEdit(UnhostedEdit),
    Kotlin(jni::errors::Error),
}

impl Display for ActivityCallError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotOpen(window) => write!(formatter, "{window} has no display"),
            Self::Size(_) => formatter.write_str("a size of the window does not fit a Java int"),
            Self::Position(coordinate) => write!(
                formatter,
                "the touch at {coordinate} does not fit a Java float"
            ),
            Self::Clock(_) => formatter.write_str("the time of a touch does not fit a Java long"),
            Self::UnhostedEdit(edit) => Display::fmt(edit, formatter),
            Self::Kotlin(_) => {
                formatter.write_str("the Kotlin call for the display of an activity failed")
            }
        }
    }
}

impl StdError for ActivityCallError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::NotOpen(_) | Self::Position(_) | Self::UnhostedEdit(_) => None,
            Self::Size(error) | Self::Clock(error) => Some(error),
            Self::Kotlin(error) => Some(error),
        }
    }
}
