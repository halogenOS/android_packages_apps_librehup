// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::{NonZeroU32, TryFromIntError};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use jni::refs::{Global, Reference};
use jni::sys::{jint, jlong};
use jni::{Env, JavaVM, bind_java_type};
use librehup_aosp_host::{
    ApplicationError, JavaException, call_java, load_app_class, log_warning, with_application,
};
use librehup_templated_apps::{
    MapGesture, TemplatedAppId, TemplatedAppInteraction, VehicleDisplay, VehicleHardwareData,
};

use crate::{SessionToken, StartAnswer, StartRequestId, TemplatedAppPlatform};

bind_java_type! {
    pub TemplatedAppsGlue => org.halogenos.librehup.TemplatedApps,
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &TemplatedAppsGlue::class_name())
        },
    },
    constructors {
        fn new(context: android.content.Context, host_id: jlong),
    },
    methods {
        fn list_apps(),
        fn bind(session: jlong, package_name: JString, service_name: JString),
        fn unbind(session: jlong),
        fn resume(session: jlong),
        fn pause(session: jlong),
        fn start_new_task(session: jlong),
        fn stop_navigation(session: jlong),
        fn tap_action(session: jlong, action: jlong),
        fn select_row(session: jlong, row: jlong),
        fn toggle_row(session: jlong, row: jlong, checked: jboolean),
        fn select_grid_item(session: jlong, item: jlong),
        fn tap_chip(session: jlong, chip: jlong),
        fn select_tab(session: jlong, content_id: JString),
        fn change_search_text(session: jlong, text: JString),
        fn submit_search(session: jlong, text: JString),
        fn submit_sign_in(session: jlong, text: JString),
        fn dial_digit(session: jlong, key: jchar),
        fn change_phone_number(session: jlong, number: JString),
        fn scroll_map(session: jlong, distance_x: jdouble, distance_y: jdouble),
        fn fling_map(session: jlong, velocity_x: jdouble, velocity_y: jdouble),
        fn scale_map(session: jlong, focus_x: jdouble, focus_y: jdouble, factor: jdouble),
        fn click_map(session: jlong, x: jdouble, y: jdouble),
        fn change_pan_mode(session: jlong, panning: jboolean),
        fn dismiss_alert(session: jlong, alert: jint),
        fn refresh_content(session: jlong),
        fn back(session: jlong),
        fn change_visible_area(session: jlong, left: jint, top: jint, right: jint, bottom: jint),
        fn deliver_start(request: jlong, session: jlong),
        fn dial_start(request: jlong),
        fn refuse_start(request: jlong),
        fn schedule_toast_end(session: jlong, millis: jlong),
        fn set_speed(meters_per_second: jdouble),
        fn drop_speed(),
        fn set_fuel(percent: jdouble),
        fn drop_fuel(),
        fn set_location(latitude: jdouble, longitude: jdouble),
        fn set_location_with_accuracy(latitude: jdouble, longitude: jdouble, meters: jdouble),
        fn drop_location(),
        fn set_display(width_dp: jint, height_dp: jint, density_dpi: jint, night_mode: jboolean),
        fn show_map(session: jlong, surface: android.view.Surface, width: jint, height: jint, dpi: jint),
        fn hide_map(session: jlong),
        fn close(),
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TemplatedAppsHostId(jlong);

impl TemplatedAppsHostId {
    fn next() -> Self {
        static LAST: AtomicI64 = AtomicI64::new(0);
        Self(LAST.fetch_add(1, Ordering::Relaxed))
    }

    pub(crate) const fn of(id: jlong) -> Self {
        Self(id)
    }
}

pub struct PlatformTemplatedApps {
    host: TemplatedAppsHostId,
    link: TemplatedAppsLink,
    open: bool,
}

#[derive(Clone)]
pub struct TemplatedAppsLink {
    vm: JavaVM,
    glue: Arc<Global<TemplatedAppsGlue<'static>>>,
}

impl TemplatedAppsLink {
    pub(crate) fn call(
        &self,
        call: impl FnOnce(&mut Env<'_>, &TemplatedAppsGlue<'static>) -> jni::errors::Result<()>,
    ) -> Result<(), TemplatedAppsError> {
        call_java(&self.vm, |env| call(env, &self.glue)).map_err(TemplatedAppsError::Kotlin)
    }
}

impl PlatformTemplatedApps {
    /// # Errors
    /// Returns an error before the application is registered, or the failed Kotlin call.
    pub fn open() -> Result<Self, ApplicationError<jni::errors::Error>> {
        let host = TemplatedAppsHostId::next();
        with_application(|env, context| {
            let glue = TemplatedAppsGlue::new(env, context, host.0)?;
            Ok(Self {
                host,
                link: TemplatedAppsLink {
                    vm: env.get_java_vm()?,
                    glue: Arc::new(env.new_global_ref(glue)?),
                },
                open: true,
            })
        })
    }

    #[must_use]
    pub const fn host(&self) -> TemplatedAppsHostId {
        self.host
    }

    #[must_use]
    pub fn link(&self) -> TemplatedAppsLink {
        self.link.clone()
    }

    fn call(
        &self,
        call: impl FnOnce(&mut Env<'_>, &TemplatedAppsGlue<'static>) -> jni::errors::Result<()>,
    ) -> Result<(), TemplatedAppsError> {
        self.link.call(call)
    }

    fn close_glue(&mut self) -> Result<(), TemplatedAppsError> {
        self.open = false;
        self.call(|env, glue| glue.close(env))
    }
}

impl TemplatedAppPlatform for PlatformTemplatedApps {
    type Error = TemplatedAppsError;

    fn list_apps(&mut self) -> Result<(), Self::Error> {
        self.call(|env, glue| glue.list_apps(env))
    }

    fn bind(&mut self, session: SessionToken, app: &TemplatedAppId) -> Result<(), Self::Error> {
        self.call(|env, glue| {
            let package = env.new_string(app.package())?;
            let service = env.new_string(app.service())?;
            glue.bind(env, session.get(), &package, &service)
        })
    }

    fn unbind(&mut self, session: SessionToken) -> Result<(), Self::Error> {
        self.call(|env, glue| glue.unbind(env, session.get()))
    }

    fn resume(&mut self, session: SessionToken) -> Result<(), Self::Error> {
        self.call(|env, glue| glue.resume(env, session.get()))
    }

    fn pause(&mut self, session: SessionToken) -> Result<(), Self::Error> {
        self.call(|env, glue| glue.pause(env, session.get()))
    }

    fn start_new_task(&mut self, session: SessionToken) -> Result<(), Self::Error> {
        self.call(|env, glue| glue.start_new_task(env, session.get()))
    }

    fn stop_navigation(&mut self, session: SessionToken) -> Result<(), Self::Error> {
        self.call(|env, glue| glue.stop_navigation(env, session.get()))
    }

    fn interact(
        &mut self,
        session: SessionToken,
        interaction: &TemplatedAppInteraction,
    ) -> Result<(), Self::Error> {
        self.call(|env, glue| pass_interaction(env, glue, session.get(), interaction))
    }

    fn answer_start(
        &mut self,
        request: StartRequestId,
        answer: StartAnswer,
    ) -> Result<(), Self::Error> {
        let request = request.get();
        self.call(|env, glue| match answer {
            StartAnswer::Deliver(session) => glue.deliver_start(env, request, session.get()),
            StartAnswer::Dial => glue.dial_start(env, request),
            StartAnswer::Refuse => glue.refuse_start(env, request),
        })
    }

    fn schedule_toast_end(
        &mut self,
        session: SessionToken,
        shown_for: Duration,
    ) -> Result<(), Self::Error> {
        let millis =
            jlong::try_from(shown_for.as_millis()).map_err(TemplatedAppsError::Duration)?;
        self.call(|env, glue| glue.schedule_toast_end(env, session.get(), millis))
    }

    fn set_vehicle(&mut self, data: &VehicleHardwareData) -> Result<(), Self::Error> {
        self.call(|env, glue| {
            match data.meters_per_second() {
                Some(speed) => glue.set_speed(env, speed)?,
                None => glue.drop_speed(env)?,
            }
            match data.fuel {
                Some(fuel) => glue.set_fuel(env, fuel.percent())?,
                None => glue.drop_fuel(env)?,
            }
            match data.position {
                Some(position) => match position.accuracy() {
                    Some(accuracy) => glue.set_location_with_accuracy(
                        env,
                        position.latitude(),
                        position.longitude(),
                        accuracy.meters(),
                    )?,
                    None => glue.set_location(env, position.latitude(), position.longitude())?,
                },
                None => glue.drop_location(env)?,
            }
            Ok(())
        })
    }

    fn set_display(&mut self, display: &VehicleDisplay) -> Result<(), Self::Error> {
        let java_int = |value: NonZeroU32| jint::try_from(value.get());
        let (width, height, density) = (
            java_int(display.width_dp).map_err(TemplatedAppsError::Display)?,
            java_int(display.height_dp).map_err(TemplatedAppsError::Display)?,
            java_int(display.density_dpi).map_err(TemplatedAppsError::Display)?,
        );
        self.call(|env, glue| glue.set_display(env, width, height, density, display.night_mode))
    }

    fn close(mut self) -> Result<(), Self::Error> {
        self.close_glue()
    }
}

impl Drop for PlatformTemplatedApps {
    fn drop(&mut self) {
        if self.open
            && let Err(error) = self.close_glue()
        {
            log_warning("cannot close the templated apps", &error);
        }
    }
}

fn pass_interaction(
    env: &mut Env<'_>,
    glue: &TemplatedAppsGlue<'static>,
    session: jlong,
    interaction: &TemplatedAppInteraction,
) -> jni::errors::Result<()> {
    match interaction {
        TemplatedAppInteraction::TapAction(action) => {
            glue.tap_action(env, session, id(action.get()))
        }
        TemplatedAppInteraction::SelectRow(row) => glue.select_row(env, session, id(row.get())),
        TemplatedAppInteraction::ToggleRow { id: row, checked } => {
            glue.toggle_row(env, session, id(row.get()), *checked)
        }
        TemplatedAppInteraction::SelectGridItem(item) => {
            glue.select_grid_item(env, session, id(item.get()))
        }
        TemplatedAppInteraction::TapChip(chip) => glue.tap_chip(env, session, id(chip.get())),
        TemplatedAppInteraction::SelectTab(tab) => {
            let tab = env.new_string(tab.as_str())?;
            glue.select_tab(env, session, &tab)
        }
        TemplatedAppInteraction::SearchTextChanged(text) => {
            let text = env.new_string(text)?;
            glue.change_search_text(env, session, &text)
        }
        TemplatedAppInteraction::SearchSubmitted(text) => {
            let text = env.new_string(text)?;
            glue.submit_search(env, session, &text)
        }
        TemplatedAppInteraction::SignInSubmitted(text) => {
            let text = env.new_string(text)?;
            glue.submit_sign_in(env, session, &text)
        }
        TemplatedAppInteraction::DialDigit(key) => {
            let symbol = key.symbol().encode_utf16(&mut [0; 2])[0];
            glue.dial_digit(env, session, symbol)
        }
        TemplatedAppInteraction::PhoneNumberChanged(number) => {
            let number = env.new_string(number)?;
            glue.change_phone_number(env, session, &number)
        }
        TemplatedAppInteraction::MapGesture(gesture) => match *gesture {
            MapGesture::Scroll { dx, dy } => glue.scroll_map(env, session, dx, dy),
            MapGesture::Fling { vx, vy } => glue.fling_map(env, session, vx, vy),
            MapGesture::Scale {
                focus_x,
                focus_y,
                factor,
            } => glue.scale_map(env, session, focus_x, focus_y, factor),
            MapGesture::Click { x, y } => glue.click_map(env, session, x, y),
        },
        TemplatedAppInteraction::PanModeChanged(panning) => {
            glue.change_pan_mode(env, session, *panning)
        }
        TemplatedAppInteraction::DismissAlert(alert) => {
            glue.dismiss_alert(env, session, alert.get())
        }
        TemplatedAppInteraction::RefreshContent => glue.refresh_content(env, session),
        TemplatedAppInteraction::Back => glue.back(env, session),
        TemplatedAppInteraction::VisibleAreaChanged(area) => {
            glue.change_visible_area(env, session, area.left, area.top, area.right, area.bottom)
        }
    }
}

const fn id(callback: u64) -> jlong {
    callback.cast_signed()
}

#[derive(Debug)]
pub enum TemplatedAppsError {
    Kotlin(jni::errors::Error),
    Thrown(JavaException),
    Duration(TryFromIntError),
    Display(TryFromIntError),
}

impl Display for TemplatedAppsError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Kotlin(_) => "the Kotlin call for the templated apps failed",
            Self::Thrown(_) => "the call into a templated app threw an exception",
            Self::Duration(_) => "a duration does not fit a Java long of milliseconds",
            Self::Display(_) => "a size of the vehicle display does not fit a Java int",
        })
    }
}

impl StdError for TemplatedAppsError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Kotlin(error) => Some(error),
            Self::Thrown(error) => Some(error),
            Self::Duration(error) | Self::Display(error) => Some(error),
        }
    }
}
