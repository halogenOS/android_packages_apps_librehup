// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::TryFromIntError;
use std::time::Duration;

use icu_locale_core::Locale;
use jni::objects::{JObject, JString, JValue};
use jni::strings::JNIStr;
use jni::{Env, jni_sig, jni_str};
use lavashell_aosp::animation_speed_of;
use lavashell_core::platform::{
    AnimationSpeed, FontRoles, KeyRepeat, KeyboardPreferences,
    LayoutDirection as PlatformLayoutDirection, ScrollBehaviorHandle, ScrollPhysics,
    ScrollPhysicsError,
};
use lavashell_core::preferences::PreferenceOverrides;
use lavashell_core::prelude::{
    Density, Dp, DpPerSecond, NumberError, PlatformFacts, Px, TextScaling,
};
use lavashell_runtime::App;
use librehup_hosted_windows::LayoutDirection;
use librehup_language::Language;
use librehup_screens_theme::{Colors, Theme};
use librehup_settings_core::HourCycle;
use librehup_vehicle_apps::{
    DistanceUnit, LengthUnit, MeasurementSystem, SpeedUnit, Unit, UnitNames,
};

use crate::constants::{LAYOUT_DIRECTION_LTR, LAYOUT_DIRECTION_RTL};
use crate::measurement::chosen_measurement_system;

const PASSWORD_MASK: char = '\u{2022}';
const KEYBOARD: KeyboardPreferences = KeyboardPreferences {
    automatic_capitals: true,
    key_preview: true,
};

#[derive(Clone, Debug, PartialEq)]
pub struct ContextFacts {
    pub hour_cycle: HourCycle,
    pub touch_slop: Dp,
    pub long_press: Duration,
    pub double_tap: Duration,
    pub key_repeat: Option<KeyRepeat>,
    pub locale: Locale,
    pub language: Language,
    pub unit_names: UnitNames,
    pub measurement_system: MeasurementSystem,
    pub font_scale: FontScale,
    pub layout_direction: LayoutDirection,
    pub animation_speed: AnimationSpeed,
    pub scroll_physics: ScrollPhysics,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FontScale {
    factor: f32,
    text_scaling: TextScaling,
}

impl FontScale {
    fn new(factor: f32) -> Option<Self> {
        let text_scaling = TextScaling::linear(f64::from(factor))?;
        Some(Self {
            factor,
            text_scaling,
        })
    }

    #[must_use]
    pub const fn factor(&self) -> f32 {
        self.factor
    }
}

impl ContextFacts {
    #[must_use]
    pub fn reduces_motion(&self) -> bool {
        self.animation_speed == AnimationSpeed::Off
    }

    #[must_use]
    pub fn configure<C: Colors>(&self, app: App, theme: &Theme<C>) -> App {
        let preferences = PreferenceOverrides {
            text_scaling: Some(self.font_scale.text_scaling.clone()),
            ..PreferenceOverrides::default()
        };
        (app.facts(self.platform_facts(theme))).preference_overrides(preferences)
    }

    #[must_use]
    pub fn platform_facts<C: Colors>(&self, theme: &Theme<C>) -> PlatformFacts {
        PlatformFacts {
            slop: Some(self.touch_slop),
            caret_width: None,
            long_press: self.long_press,
            double_press: self.double_tap,
            key_repeat: self.key_repeat,
            text_size: theme.typography.body_medium.size,
            foreground: theme.colors.on_surface(),
            color_scheme: theme.color_scheme(),
            password_mask: PASSWORD_MASK,
            keyboard: KEYBOARD,
            locales: Vec::new(),
            layout_direction: match self.layout_direction {
                LayoutDirection::LeftToRight => PlatformLayoutDirection::LeftToRight,
                LayoutDirection::RightToLeft => PlatformLayoutDirection::RightToLeft,
            },
            animation_speed: self.animation_speed,
            scroll_physics: self.scroll_physics,
            scroll_behavior: ScrollBehaviorHandle::default(),
            system_palettes: None,
            font_roles: FontRoles::default(),
        }
    }
}

/// # Errors
/// Returns a failed Java call or a value out of range.
pub fn read_context_facts(
    env: &mut Env<'_>,
    context: &JObject<'_>,
) -> Result<ContextFacts, FactsError> {
    let resources = env
        .call_method(
            context,
            jni_str!("getResources"),
            jni_sig!("()Landroid/content/res/Resources;"),
            &[],
        )?
        .l()?;
    let metrics = env
        .call_method(
            &resources,
            jni_str!("getDisplayMetrics"),
            jni_sig!("()Landroid/util/DisplayMetrics;"),
            &[],
        )?
        .l()?;
    let dpi = env
        .get_field(&metrics, jni_str!("densityDpi"), jni_sig!("I"))?
        .i()?;
    let density = Density::from_dpi(f64::from(dpi)).map_err(FactsError::Density)?;
    let configuration = env
        .call_method(
            &resources,
            jni_str!("getConfiguration"),
            jni_sig!("()Landroid/content/res/Configuration;"),
            &[],
        )?
        .l()?;
    let twenty_four_hours = env
        .call_static_method(
            jni_str!("android/text/format/DateFormat"),
            jni_str!("is24HourFormat"),
            jni_sig!("(Landroid/content/Context;)Z"),
            &[JValue::Object(context)],
        )?
        .z()?;
    let font_scale = env
        .get_field(&configuration, jni_str!("fontScale"), jni_sig!("F"))?
        .f()?;
    let view_configuration = env
        .call_static_method(
            jni_str!("android/view/ViewConfiguration"),
            jni_str!("get"),
            jni_sig!("(Landroid/content/Context;)Landroid/view/ViewConfiguration;"),
            &[JValue::Object(context)],
        )?
        .l()?;
    let touch_slop = env
        .call_method(
            &view_configuration,
            jni_str!("getScaledTouchSlop"),
            jni_sig!("()I"),
            &[],
        )?
        .i()?;
    let locales = read_configured_locales(env, &configuration)?;
    let locale = locales.first().cloned().ok_or(FactsError::NoLocale)?;
    let language = Language::first_of(&locales);
    let language_locale = locales
        .iter()
        .find(|preferred| preferred.id.language == language.subtag())
        .map_or_else(|| language.subtag().to_string(), ToString::to_string);
    let unit_names = read_unit_names(env, &language_locale)?;
    let measurement_system = match chosen_measurement_system(&locale) {
        Some(chosen) => chosen,
        None => read_regional_measurement_system(env, &locale)?,
    };
    Ok(ContextFacts {
        hour_cycle: if twenty_four_hours {
            HourCycle::TwentyFourHour
        } else {
            HourCycle::TwelveHour
        },
        touch_slop: density.to_dp(Px::new(f64::from(touch_slop))),
        long_press: read_view_configuration_time(env, jni_str!("getLongPressTimeout"))?,
        double_tap: read_view_configuration_time(env, jni_str!("getDoubleTapTimeout"))?,
        key_repeat: KeyRepeat::new(
            read_view_configuration_time(env, jni_str!("getKeyRepeatTimeout"))?,
            read_view_configuration_time(env, jni_str!("getKeyRepeatDelay"))?,
        ),
        locale,
        language,
        unit_names,
        measurement_system,
        font_scale: FontScale::new(font_scale).ok_or(FactsError::FontScale)?,
        layout_direction: read_layout_direction(env, &configuration)?,
        animation_speed: animation_speed_of(env, context).map_err(FactsError::AnimationSpeed)?,
        scroll_physics: read_scroll_physics(env, &view_configuration, density)?,
    })
}

fn read_scroll_physics(
    env: &mut Env<'_>,
    view_configuration: &JObject<'_>,
    density: Density,
) -> Result<ScrollPhysics, FactsError> {
    let mut speed = |getter: &JNIStr| -> Result<DpPerSecond, FactsError> {
        let pixels = env
            .call_method(view_configuration, getter, jni_sig!("()I"), &[])?
            .i()?;
        Ok(DpPerSecond::new(
            density.to_dp(Px::new(f64::from(pixels))).get(),
        ))
    };
    let minimum = speed(jni_str!("getScaledMinimumFlingVelocity"))?;
    let maximum = speed(jni_str!("getScaledMaximumFlingVelocity"))?;
    let friction = env
        .call_static_method(
            jni_str!("android/view/ViewConfiguration"),
            jni_str!("getScrollFriction"),
            jni_sig!("()F"),
            &[],
        )?
        .f()?;
    ScrollPhysics::new(minimum, maximum, f64::from(friction)).map_err(FactsError::ScrollPhysics)
}

fn read_view_configuration_time(
    env: &mut Env<'_>,
    getter: &JNIStr,
) -> Result<Duration, FactsError> {
    let milliseconds = env
        .call_static_method(
            jni_str!("android/view/ViewConfiguration"),
            getter,
            jni_sig!("()I"),
            &[],
        )?
        .i()?;
    Ok(Duration::from_millis(u64::try_from(milliseconds)?))
}

/// # Errors
/// Returns a failed Java call.
pub fn read_language(env: &mut Env<'_>, context: &JObject<'_>) -> Result<Language, FactsError> {
    let resources = env
        .call_method(
            context,
            jni_str!("getResources"),
            jni_sig!("()Landroid/content/res/Resources;"),
            &[],
        )?
        .l()?;
    let configuration = env
        .call_method(
            &resources,
            jni_str!("getConfiguration"),
            jni_sig!("()Landroid/content/res/Configuration;"),
            &[],
        )?
        .l()?;
    Ok(Language::first_of(&read_configured_locales(
        env,
        &configuration,
    )?))
}

fn read_configured_locales(
    env: &mut Env<'_>,
    configuration: &JObject<'_>,
) -> Result<Vec<Locale>, FactsError> {
    let list = env
        .call_method(
            configuration,
            jni_str!("getLocales"),
            jni_sig!("()Landroid/os/LocaleList;"),
            &[],
        )?
        .l()?;
    read_locales(env, &list)
}

fn read_locales(env: &mut Env<'_>, list: &JObject<'_>) -> Result<Vec<Locale>, FactsError> {
    let tags = env
        .call_method(
            list,
            jni_str!("toLanguageTags"),
            jni_sig!("()Ljava/lang/String;"),
            &[],
        )?
        .l()?;
    let tags = env.cast_local::<JString>(tags)?.try_to_string(env)?;
    Ok(tags
        .split(',')
        .filter_map(|tag| Locale::try_from_str(tag).ok())
        .collect())
}

fn read_layout_direction(
    env: &mut Env<'_>,
    configuration: &JObject<'_>,
) -> Result<LayoutDirection, FactsError> {
    let direction = env
        .call_method(
            configuration,
            jni_str!("getLayoutDirection"),
            jni_sig!("()I"),
            &[],
        )?
        .i()?;
    match direction {
        LAYOUT_DIRECTION_LTR => Ok(LayoutDirection::LeftToRight),
        LAYOUT_DIRECTION_RTL => Ok(LayoutDirection::RightToLeft),
        _ => Err(FactsError::LayoutDirection),
    }
}

fn read_icu_locale<'local>(
    env: &mut Env<'local>,
    tag: &str,
) -> Result<JObject<'local>, FactsError> {
    let tag = env.new_string(tag)?;
    Ok(env
        .call_static_method(
            jni_str!("android/icu/util/ULocale"),
            jni_str!("forLanguageTag"),
            jni_sig!("(Ljava/lang/String;)Landroid/icu/util/ULocale;"),
            &[JValue::Object(&tag)],
        )?
        .l()?)
}

fn read_unit_names(env: &mut Env<'_>, tag: &str) -> Result<UnitNames, FactsError> {
    let locale = read_icu_locale(env, tag)?;
    let short = env
        .get_static_field(
            jni_str!("android/icu/text/MeasureFormat$FormatWidth"),
            jni_str!("SHORT"),
            jni_sig!("Landroid/icu/text/MeasureFormat$FormatWidth;"),
        )?
        .l()?;
    let format = env
        .call_static_method(
            jni_str!("android/icu/text/MeasureFormat"),
            jni_str!("getInstance"),
            jni_sig!(
                "(Landroid/icu/util/ULocale;Landroid/icu/text/MeasureFormat$FormatWidth;)Landroid/icu/text/MeasureFormat;"
            ),
            &[JValue::Object(&locale), JValue::Object(&short)],
        )?
        .l()?;
    UnitNames::read(|unit| {
        let unit = env
            .get_static_field(
                jni_str!("android/icu/util/MeasureUnit"),
                icu_unit_field(unit),
                jni_sig!("Landroid/icu/util/MeasureUnit;"),
            )?
            .l()?;
        let name = env
            .call_method(
                &format,
                jni_str!("getUnitDisplayName"),
                jni_sig!("(Landroid/icu/util/MeasureUnit;)Ljava/lang/String;"),
                &[JValue::Object(&unit)],
            )?
            .l()?;
        Ok(env.cast_local::<JString>(name)?.try_to_string(env)?)
    })
}

const fn icu_unit_field(unit: Unit) -> &'static JNIStr {
    match unit {
        Unit::Speed(SpeedUnit::KilometersPerHour) => jni_str!("KILOMETER_PER_HOUR"),
        Unit::Speed(SpeedUnit::MilesPerHour) => jni_str!("MILE_PER_HOUR"),
        Unit::Distance(DistanceUnit::Kilometers) => jni_str!("KILOMETER"),
        Unit::Distance(DistanceUnit::Miles) => jni_str!("MILE"),
        Unit::Length(LengthUnit::Meters) => jni_str!("METER"),
        Unit::Length(LengthUnit::Feet) => jni_str!("FOOT"),
    }
}

fn read_regional_measurement_system(
    env: &mut Env<'_>,
    locale: &Locale,
) -> Result<MeasurementSystem, FactsError> {
    let locale = read_icu_locale(env, &locale.to_string())?;
    let system = env
        .call_static_method(
            jni_str!("android/icu/util/LocaleData"),
            jni_str!("getMeasurementSystem"),
            jni_sig!("(Landroid/icu/util/ULocale;)Landroid/icu/util/LocaleData$MeasurementSystem;"),
            &[JValue::Object(&locale)],
        )?
        .l()?;
    let metric = env
        .get_static_field(
            jni_str!("android/icu/util/LocaleData$MeasurementSystem"),
            jni_str!("SI"),
            jni_sig!("Landroid/icu/util/LocaleData$MeasurementSystem;"),
        )?
        .l()?;
    Ok(if env.is_same_object(&system, &metric)? {
        MeasurementSystem::Metric
    } else {
        MeasurementSystem::Imperial
    })
}

#[derive(Debug)]
pub enum FactsError {
    Jni(jni::errors::Error),
    Number(TryFromIntError),
    Density(NumberError),
    FontScale,
    LayoutDirection,
    NoLocale,
    AnimationSpeed(lavashell_aosp::JavaObjectError),
    ScrollPhysics(ScrollPhysicsError),
}

impl From<jni::errors::Error> for FactsError {
    fn from(error: jni::errors::Error) -> Self {
        Self::Jni(error)
    }
}

impl From<TryFromIntError> for FactsError {
    fn from(error: TryFromIntError) -> Self {
        Self::Number(error)
    }
}

impl Display for FactsError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Jni(_) => "a Java call for the facts of a screen failed",
            Self::Number(_) => "the system reported a number out of range",
            Self::Density(_) => "the system reported a display density that is not above zero",
            Self::FontScale => "the system reported a font scale that is not above zero",
            Self::LayoutDirection => "the system reported an unknown layout direction",
            Self::NoLocale => "the system reported no locale that parses",
            Self::AnimationSpeed(_) => "the animation speed of the system cannot be read",
            Self::ScrollPhysics(_) => {
                "the system reported fling speeds or a friction that scroll nothing"
            }
        })
    }
}

impl StdError for FactsError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Jni(error) => Some(error),
            Self::Number(error) => Some(error),
            Self::Density(error) => Some(error),
            Self::AnimationSpeed(error) => Some(error),
            Self::ScrollPhysics(error) => Some(error),
            Self::FontScale | Self::LayoutDirection | Self::NoLocale => None,
        }
    }
}
