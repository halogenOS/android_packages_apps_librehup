// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use jni::objects::{JObject, JString};
use jni::strings::JNIStr;
use jni::sys::jboolean;
use jni::{Env, EnvUnowned, JValue, jni_sig, jni_str};
use librehup_aosp_host::{
    AlreadyRegistered, ApplicationError, EntryError, NotRegistered, Observer, boundary,
    load_app_class, with_application,
};

use crate::{UsbCable, UsbVehicleAttach, UsbVehicleIdentity, VehicleApproval};

const USB_ACCESSORIES: &JNIStr = jni_str!("org.halogenos.librehup.UsbAccessories");

static CABLE: Observer<UsbCable> = Observer::new("the USB cable");
static ATTACH: Observer<UsbVehicleAttach> = Observer::new("USB vehicle attach");
static PRESENT: Observer<UsbVehicleIdentity> = Observer::new("present USB vehicle");
static APPROVED_BY_USER: Observer<UsbVehicleIdentity> = Observer::new("user-approved USB vehicle");

/// # Errors
/// Returns an error when an observer is already registered.
pub fn observe_cable(
    observer: impl Fn(UsbCable) + Send + Sync + 'static,
) -> Result<(), AlreadyRegistered> {
    CABLE.register(observer)
}

/// # Errors
/// Returns an error when an observer is already registered.
pub fn observe_usb_attach(
    observer: impl Fn(UsbVehicleAttach) + Send + Sync + 'static,
) -> Result<(), AlreadyRegistered> {
    ATTACH.register(observer)
}

/// # Errors
/// Returns an error when an observer is already registered.
pub fn observe_usb_present(
    observer: impl Fn(UsbVehicleIdentity) + Send + Sync + 'static,
) -> Result<(), AlreadyRegistered> {
    PRESENT.register(observer)
}

/// # Errors
/// Returns an error when an observer is already registered.
pub fn observe_usb_approved_by_user(
    observer: impl Fn(UsbVehicleIdentity) + Send + Sync + 'static,
) -> Result<(), AlreadyRegistered> {
    APPROVED_BY_USER.register(observer)
}

/// # Errors
/// Returns an error before the application is registered, or the failure of the Java call.
pub fn request_approval() -> Result<(), ApplicationError<jni::errors::Error>> {
    with_application(|env, context| {
        let class = load_app_class(env, USB_ACCESSORIES)?;
        env.call_static_method(
            &class,
            jni_str!("requestApproval"),
            jni_sig!("(Landroid/content/Context;)V"),
            &[JValue::Object(context)],
        )?
        .v()
    })
}

/// # Errors
/// Returns an error before the application is registered, or the failure of the Java call.
pub fn open_attached(
    identity: &UsbVehicleIdentity,
) -> Result<(), ApplicationError<jni::errors::Error>> {
    with_application(|env, context| {
        let class = load_app_class(env, USB_ACCESSORIES)?;
        let manufacturer = env.new_string(&identity.manufacturer)?;
        let model = env.new_string(&identity.model)?;
        let description = optional_jstring(env, identity.description.as_deref())?;
        let version = optional_jstring(env, identity.version.as_deref())?;
        let serial = optional_jstring(env, identity.serial.as_deref())?;
        env.call_static_method(
            &class,
            jni_str!("openAttached"),
            jni_sig!(
                "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V"
            ),
            &[
                JValue::Object(context),
                JValue::Object(&manufacturer),
                JValue::Object(&model),
                JValue::Object(&description),
                JValue::Object(&version),
                JValue::Object(&serial),
            ],
        )?
        .v()
    })
}

fn optional_jstring<'local>(
    env: &mut Env<'local>,
    text: Option<&str>,
) -> jni::errors::Result<JObject<'local>> {
    match text {
        Some(value) => Ok(env.new_string(value)?.into()),
        None => Ok(JObject::null()),
    }
}

fn report(env: &mut EnvUnowned<'_>, cable: UsbCable) {
    boundary(env, |_env| {
        CABLE
            .notify(cable)
            .map_err(EntryError::<NotRegistered>::Process)
    });
}

// SAFETY: This uniquely exports NativeEntry.usbDetached with the JNI (JNIEnv, jobject) -> void
// signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_usbDetached")]
pub extern "system" fn usb_detached(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    report(&mut env, UsbCable::Detached);
}

// SAFETY: This uniquely exports NativeEntry.usbHostOnly with the JNI (JNIEnv, jobject) -> void
// signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_usbHostOnly")]
pub extern "system" fn usb_host_only(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    report(&mut env, UsbCable::HostOnly);
}

// SAFETY: This uniquely exports NativeEntry.usbVehicleApproved with the JNI (JNIEnv, jobject) ->
// void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_usbVehicleApproved")]
pub extern "system" fn usb_vehicle_approved(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    report(&mut env, UsbCable::Vehicle(VehicleApproval::Granted));
}

// SAFETY: This uniquely exports NativeEntry.usbVehicleNeedsApproval with the JNI (JNIEnv, jobject)
// -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_usbVehicleNeedsApproval")]
pub extern "system" fn usb_vehicle_needs_approval(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    report(&mut env, UsbCable::Vehicle(VehicleApproval::Needed));
}

// SAFETY: This uniquely exports NativeEntry.usbVehicleApprovalRefused with the JNI (JNIEnv, jobject)
// -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_usbVehicleApprovalRefused")]
pub extern "system" fn usb_vehicle_approval_refused(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    report(&mut env, UsbCable::Vehicle(VehicleApproval::Refused));
}

fn read_string(env: &Env<'_>, text: &JString<'_>) -> jni::errors::Result<String> {
    text.try_to_string(env)
}

fn read_optional_string(env: &Env<'_>, text: &JString<'_>) -> jni::errors::Result<Option<String>> {
    if text.is_null() {
        Ok(None)
    } else {
        text.try_to_string(env).map(Some)
    }
}

fn read_identity(
    env: &Env<'_>,
    manufacturer: &JString<'_>,
    model: &JString<'_>,
    description: &JString<'_>,
    version: &JString<'_>,
    serial: &JString<'_>,
) -> jni::errors::Result<UsbVehicleIdentity> {
    Ok(UsbVehicleIdentity::new(
        read_string(env, manufacturer)?,
        read_string(env, model)?,
        read_optional_string(env, description)?,
        read_optional_string(env, version)?,
        read_optional_string(env, serial)?,
    ))
}

// SAFETY: The JVM binds `external fun usbVehiclePresent(manufacturer: String, model: String,
// description: String?, version: String?, serial: String?)` of NativeEntry.kt only to an exported
// symbol with this JNI name, so the entry has no safe form. Its (JNIEnv, jobject, String, String,
// String, String, String) -> void parameters match that declaration, and the safe JNI wrappers
// preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_usbVehiclePresent")]
pub extern "system" fn usb_vehicle_present(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    manufacturer: JString<'_>,
    model: JString<'_>,
    description: JString<'_>,
    version: JString<'_>,
    serial: JString<'_>,
) {
    boundary(&mut env, |env| {
        let identity = read_identity(env, &manufacturer, &model, &description, &version, &serial)?;
        PRESENT
            .notify(identity)
            .map_err(EntryError::<NotRegistered>::Process)
    });
}

// SAFETY: The JVM binds `external fun usbVehicleAttached(manufacturer: String, model: String,
// description: String?, version: String?, serial: String?, approved: Boolean)` of NativeEntry.kt
// only to an exported symbol with this JNI name, so the entry has no safe form. Its (JNIEnv,
// jobject, String, String, String, String, String, jboolean) -> void parameters match that
// declaration, and the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_usbVehicleAttached")]
pub extern "system" fn usb_vehicle_attached(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    manufacturer: JString<'_>,
    model: JString<'_>,
    description: JString<'_>,
    version: JString<'_>,
    serial: JString<'_>,
    approved: jboolean,
) {
    boundary(&mut env, |env| {
        let identity = read_identity(env, &manufacturer, &model, &description, &version, &serial)?;
        let attach = UsbVehicleAttach {
            identity,
            approval: if approved {
                VehicleApproval::Granted
            } else {
                VehicleApproval::Needed
            },
        };
        ATTACH
            .notify(attach)
            .map_err(EntryError::<NotRegistered>::Process)
    });
}

// SAFETY: The JVM binds `external fun usbVehicleApprovedByUser(manufacturer: String, model: String,
// description: String?, version: String?, serial: String?)` of NativeEntry.kt only to an exported
// symbol with this JNI name, so the entry has no safe form. Its (JNIEnv, jobject, String, String,
// String, String, String) -> void parameters match that declaration, and the safe JNI wrappers
// preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_usbVehicleApprovedByUser")]
pub extern "system" fn usb_vehicle_approved_by_user(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    manufacturer: JString<'_>,
    model: JString<'_>,
    description: JString<'_>,
    version: JString<'_>,
    serial: JString<'_>,
) {
    boundary(&mut env, |env| {
        let identity = read_identity(env, &manufacturer, &model, &description, &version, &serial)?;
        APPROVED_BY_USER
            .notify(identity)
            .map_err(EntryError::<NotRegistered>::Process)
    });
}
