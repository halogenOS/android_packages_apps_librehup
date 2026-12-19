// SPDX-License-Identifier: GPL-3.0-only
use jni::objects::{JObject, JSet, JString, JValue};
use jni::strings::JNIStr;
use jni::{Env, jni_sig, jni_str};
use librehup_permissions::Refusal;
use librehup_wireless_transport::{BluetoothAddress, FailureReason, PairedVehicle, VehicleName};

use crate::aosp::java::JavaError;

pub(crate) enum BluetoothAccess<T> {
    Ready(T),
    Unreachable(FailureReason),
    NearbyDevicesNeeded(Refusal),
}

pub(crate) fn paired_vehicles() -> Result<BluetoothAccess<Vec<PairedVehicle>>, JavaError> {
    with_ready_adapter(read_paired_vehicles)
}

pub(crate) fn check_wireless_ready() -> Result<BluetoothAccess<()>, JavaError> {
    with_ready_adapter(|_, _| Ok(()))
}

fn with_ready_adapter<T>(
    read: impl FnOnce(&mut Env<'_>, &JObject<'_>) -> jni::errors::Result<T>,
) -> Result<BluetoothAccess<T>, JavaError> {
    let nearby_devices =
        librehup_aosp_composition::read_nearby_devices().map_err(JavaError::NearbyDevices)?;
    match nearby_devices.refusal() {
        None => Ok(librehup_aosp_host::with_application(|env, context| {
            Ok(match open_adapter(env, context)? {
                Ok(adapter) => BluetoothAccess::Ready(read(env, &adapter)?),
                Err(reason) => BluetoothAccess::Unreachable(reason),
            })
        })?),
        Some(refusal) => Ok(BluetoothAccess::NearbyDevicesNeeded(refusal)),
    }
}

fn open_adapter<'local>(
    env: &mut Env<'local>,
    context: &JObject<'static>,
) -> jni::errors::Result<Result<JObject<'local>, FailureReason>> {
    let manager_class = env.find_class(jni_str!("android/bluetooth/BluetoothManager"))?;
    let manager = env
        .call_method(
            context,
            jni_str!("getSystemService"),
            jni_sig!("(Ljava/lang/Class;)Ljava/lang/Object;"),
            &[JValue::Object(&manager_class)],
        )?
        .l()?;
    if manager.is_null() {
        return Ok(Err(FailureReason::BluetoothUnavailable));
    }
    let adapter = env
        .call_method(
            &manager,
            jni_str!("getAdapter"),
            jni_sig!("()Landroid/bluetooth/BluetoothAdapter;"),
            &[],
        )?
        .l()?;
    if adapter.is_null() {
        return Ok(Err(FailureReason::BluetoothUnavailable));
    }
    if !env
        .call_method(&adapter, jni_str!("isEnabled"), jni_sig!("()Z"), &[])?
        .z()?
    {
        return Ok(Err(FailureReason::BluetoothOff));
    }
    Ok(Ok(adapter))
}

fn read_paired_vehicles(
    env: &mut Env<'_>,
    adapter: &JObject<'_>,
) -> jni::errors::Result<Vec<PairedVehicle>> {
    let bonded = env
        .call_method(
            adapter,
            jni_str!("getBondedDevices"),
            jni_sig!("()Ljava/util/Set;"),
            &[],
        )?
        .l()?;
    let devices = env.cast_local::<JSet>(bonded)?.iterator(env)?;
    let mut vehicles = Vec::new();
    while let Some(device) = devices.next(env)? {
        vehicles.extend(read_paired_vehicle(env, &device)?);
    }
    Ok(vehicles)
}

fn read_paired_vehicle(
    env: &mut Env<'_>,
    device: &JObject<'_>,
) -> jni::errors::Result<Option<PairedVehicle>> {
    let Some(address) = call_string(env, device, jni_str!("getAddress"))?
        .and_then(|address| BluetoothAddress::new(address).ok())
    else {
        return Ok(None);
    };
    let name = call_string(env, device, jni_str!("getName"))?.and_then(VehicleName::new);
    Ok(Some(PairedVehicle { name, address }))
}

fn call_string(
    env: &mut Env<'_>,
    object: &JObject<'_>,
    getter: &JNIStr,
) -> jni::errors::Result<Option<String>> {
    let value = env
        .call_method(object, getter, jni_sig!("()Ljava/lang/String;"), &[])?
        .l()?;
    if value.is_null() {
        return Ok(None);
    }
    env.cast_local::<JString>(value)?
        .try_to_string(env)
        .map(Some)
}
