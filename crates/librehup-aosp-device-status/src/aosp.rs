// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use jni::objects::{IntoAuto, JObject};
use jni::refs::{Global, Reference};
use jni::sys::{jboolean, jint};
use jni::{EnvUnowned, JavaVM, bind_java_type};
use librehup_aosp_host::{
    AlreadyRegistered, ApplicationError, EntryError, NotRegistered, Observer, boundary, call_java,
    load_app_class, log_warning, with_application,
};
use librehup_settings_core::{DeviceStatusChange, MobileNetwork, SignalBars};

use crate::constants::{
    NETWORK_TYPE_1X_RTT, NETWORK_TYPE_CDMA, NETWORK_TYPE_EDGE, NETWORK_TYPE_EHRPD,
    NETWORK_TYPE_EVDO_0, NETWORK_TYPE_EVDO_A, NETWORK_TYPE_EVDO_B, NETWORK_TYPE_GPRS,
    NETWORK_TYPE_GSM, NETWORK_TYPE_HSDPA, NETWORK_TYPE_HSPA, NETWORK_TYPE_HSPAP,
    NETWORK_TYPE_HSUPA, NETWORK_TYPE_IDEN, NETWORK_TYPE_LTE, NETWORK_TYPE_NR,
    NETWORK_TYPE_TD_SCDMA, NETWORK_TYPE_UMTS, OVERRIDE_NETWORK_TYPE_LTE_ADVANCED_PRO,
    OVERRIDE_NETWORK_TYPE_LTE_CA, OVERRIDE_NETWORK_TYPE_NR_ADVANCED, OVERRIDE_NETWORK_TYPE_NR_NSA,
    OVERRIDE_NETWORK_TYPE_NR_NSA_MMWAVE, SIGNAL_STRENGTH_GOOD, SIGNAL_STRENGTH_GREAT,
    SIGNAL_STRENGTH_MODERATE, SIGNAL_STRENGTH_POOR,
};

bind_java_type! {
    DeviceStatusGlue => org.halogenos.librehup.DeviceStatus,
    hooks {
        load_class = |env, _loader_context, _initialize| {
            load_app_class(env, &DeviceStatusGlue::class_name())
        },
    },
    constructors {
        fn new(context: android.content.Context),
    },
    methods {
        fn close(),
    },
}

static MAILBOX: Observer<DeviceStatusChange> = Observer::new("the status of the device");

/// # Errors
/// Returns an error when a mailbox is already registered.
pub fn observe(
    post: impl Fn(DeviceStatusChange) + Send + Sync + 'static,
) -> Result<(), AlreadyRegistered> {
    MAILBOX.register(post)
}

fn post(change: DeviceStatusChange) -> Result<(), EntryError<NotRegistered>> {
    MAILBOX.notify(change).map_err(EntryError::Process)
}

pub struct DeviceStatusWatch {
    vm: JavaVM,
    glue: Global<DeviceStatusGlue<'static>>,
}

impl DeviceStatusWatch {
    /// # Errors
    /// Returns an error before the application is registered, or the failed Kotlin call.
    pub fn open() -> Result<Self, ApplicationError<jni::errors::Error>> {
        with_application(|env, context| {
            let glue = DeviceStatusGlue::new(env, context)?.auto();
            Ok(Self {
                vm: env.get_java_vm()?,
                glue: env.new_global_ref(&*glue)?,
            })
        })
    }
}

impl Drop for DeviceStatusWatch {
    fn drop(&mut self) {
        if let Err(error) = call_java(&self.vm, |env| self.glue.close(env)) {
            log_warning("cannot stop following the status of the device", &error);
        }
    }
}

const fn signal_bars(level: jint) -> SignalBars {
    match level {
        SIGNAL_STRENGTH_POOR => SignalBars::Poor,
        SIGNAL_STRENGTH_MODERATE => SignalBars::Moderate,
        SIGNAL_STRENGTH_GOOD => SignalBars::Good,
        SIGNAL_STRENGTH_GREAT => SignalBars::Great,
        _ => SignalBars::NoneOrUnknown,
    }
}

const fn mobile_network(network_type: jint, override_network_type: jint) -> Option<MobileNetwork> {
    match override_network_type {
        OVERRIDE_NETWORK_TYPE_NR_ADVANCED | OVERRIDE_NETWORK_TYPE_NR_NSA_MMWAVE => {
            return Some(MobileNetwork::FiveGPlus);
        }
        OVERRIDE_NETWORK_TYPE_NR_NSA => return Some(MobileNetwork::FiveG),
        OVERRIDE_NETWORK_TYPE_LTE_CA | OVERRIDE_NETWORK_TYPE_LTE_ADVANCED_PRO => {
            return Some(MobileNetwork::FourG);
        }
        _ => {}
    }
    match network_type {
        NETWORK_TYPE_NR => Some(MobileNetwork::FiveG),
        NETWORK_TYPE_LTE => Some(MobileNetwork::FourG),
        NETWORK_TYPE_HSPAP => Some(MobileNetwork::HPlus),
        NETWORK_TYPE_UMTS
        | NETWORK_TYPE_EVDO_0
        | NETWORK_TYPE_EVDO_A
        | NETWORK_TYPE_EVDO_B
        | NETWORK_TYPE_HSDPA
        | NETWORK_TYPE_HSUPA
        | NETWORK_TYPE_HSPA
        | NETWORK_TYPE_EHRPD
        | NETWORK_TYPE_TD_SCDMA => Some(MobileNetwork::ThreeG),
        NETWORK_TYPE_EDGE => Some(MobileNetwork::Edge),
        NETWORK_TYPE_GPRS | NETWORK_TYPE_CDMA | NETWORK_TYPE_1X_RTT | NETWORK_TYPE_IDEN
        | NETWORK_TYPE_GSM => Some(MobileNetwork::Gprs),
        _ => None,
    }
}

// SAFETY: This uniquely exports NativeEntry.deviceSignalChanged with the JNI
// (JNIEnv, jobject, jint) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceSignalChanged")]
pub extern "system" fn device_signal_changed(mut env: EnvUnowned<'_>, _: JObject<'_>, level: jint) {
    boundary(&mut env, |_env| {
        post(DeviceStatusChange::Signal(signal_bars(level)))
    });
}

// SAFETY: This uniquely exports NativeEntry.deviceNetworkTypeChanged with the JNI
// (JNIEnv, jobject, jint, jint) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceNetworkTypeChanged")]
pub extern "system" fn device_network_type_changed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    network_type: jint,
    override_network_type: jint,
) {
    boundary(&mut env, |_env| {
        post(DeviceStatusChange::MobileNetwork(mobile_network(
            network_type,
            override_network_type,
        )))
    });
}

// SAFETY: This uniquely exports NativeEntry.deviceBatteryChanged with the JNI
// (JNIEnv, jobject, jint, jint, jboolean) -> void signature; the safe JNI wrappers preserve that
// ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_deviceBatteryChanged")]
pub extern "system" fn device_battery_changed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    level: jint,
    scale: jint,
    plugged_in: jboolean,
) {
    boundary(&mut env, |_env| {
        post(DeviceStatusChange::battery(level, scale, plugged_in))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_OVERRIDE: jint = 0;

    #[test]
    fn override_network_type_takes_precedence_over_base_network_type() {
        assert_eq!(
            mobile_network(NETWORK_TYPE_LTE, OVERRIDE_NETWORK_TYPE_NR_ADVANCED),
            Some(MobileNetwork::FiveGPlus)
        );
        assert_eq!(
            mobile_network(NETWORK_TYPE_LTE, OVERRIDE_NETWORK_TYPE_NR_NSA_MMWAVE),
            Some(MobileNetwork::FiveGPlus)
        );
        assert_eq!(
            mobile_network(NETWORK_TYPE_LTE, OVERRIDE_NETWORK_TYPE_NR_NSA),
            Some(MobileNetwork::FiveG)
        );
        assert_eq!(
            mobile_network(NETWORK_TYPE_UMTS, OVERRIDE_NETWORK_TYPE_LTE_CA),
            Some(MobileNetwork::FourG)
        );
        assert_eq!(
            mobile_network(NETWORK_TYPE_UMTS, OVERRIDE_NETWORK_TYPE_LTE_ADVANCED_PRO),
            Some(MobileNetwork::FourG)
        );
    }

    #[test]
    fn base_network_types_map_to_mobile_network_generations() {
        assert_eq!(
            mobile_network(NETWORK_TYPE_NR, NO_OVERRIDE),
            Some(MobileNetwork::FiveG)
        );
        assert_eq!(
            mobile_network(NETWORK_TYPE_LTE, NO_OVERRIDE),
            Some(MobileNetwork::FourG)
        );
        assert_eq!(
            mobile_network(NETWORK_TYPE_HSPAP, NO_OVERRIDE),
            Some(MobileNetwork::HPlus)
        );
        for network in [
            NETWORK_TYPE_UMTS,
            NETWORK_TYPE_EVDO_0,
            NETWORK_TYPE_EVDO_A,
            NETWORK_TYPE_EVDO_B,
            NETWORK_TYPE_HSDPA,
            NETWORK_TYPE_HSUPA,
            NETWORK_TYPE_HSPA,
            NETWORK_TYPE_EHRPD,
            NETWORK_TYPE_TD_SCDMA,
        ] {
            assert_eq!(
                mobile_network(network, NO_OVERRIDE),
                Some(MobileNetwork::ThreeG)
            );
        }
        assert_eq!(
            mobile_network(NETWORK_TYPE_EDGE, NO_OVERRIDE),
            Some(MobileNetwork::Edge)
        );
        for network in [
            NETWORK_TYPE_GPRS,
            NETWORK_TYPE_CDMA,
            NETWORK_TYPE_1X_RTT,
            NETWORK_TYPE_IDEN,
            NETWORK_TYPE_GSM,
        ] {
            assert_eq!(
                mobile_network(network, NO_OVERRIDE),
                Some(MobileNetwork::Gprs)
            );
        }
        assert_eq!(mobile_network(0, NO_OVERRIDE), None);
        assert_eq!(mobile_network(-1, -1), None);
    }
}
