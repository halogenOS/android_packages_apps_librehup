// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use jni::objects::{JObject, JString};
use jni::sys::jint;
use jni::{Env, EnvUnowned};
use librehup_aosp_host::{AlreadyRegistered, EntryError, NotRegistered, Observer, boundary};
use librehup_wireless_transport::{AddressError, BluetoothAddress};

use crate::aosp::constants;
use crate::{AudioProfile, ProfileState, VehicleSignal};

static SIGNALS: Observer<VehicleSignal> = Observer::new("the signals of vehicles");

/// # Errors
/// Returns an error when an observer is already registered.
pub fn observe_vehicle_signals(
    observer: impl Fn(VehicleSignal) + Send + Sync + 'static,
) -> Result<(), AlreadyRegistered> {
    SIGNALS.register(observer)
}

fn deliver(signal: VehicleSignal) -> Result<(), EntryError<SignalError>> {
    SIGNALS
        .notify(signal)
        .map_err(|error| EntryError::Process(SignalError::NotFollowed(error)))
}

fn vehicle(
    env: &Env<'_>,
    address: &JString<'_>,
) -> Result<BluetoothAddress, EntryError<SignalError>> {
    BluetoothAddress::new(&address.try_to_string(env)?)
        .map_err(|error| EntryError::Process(SignalError::Address(error)))
}

const fn profile(java: jint) -> Result<AudioProfile, SignalError> {
    match java {
        constants::HEADSET => Ok(AudioProfile::HandsFree),
        constants::A2DP => Ok(AudioProfile::Media),
        unknown => Err(SignalError::Profile(unknown)),
    }
}

const fn state(java: jint) -> Result<ProfileState, SignalError> {
    match java {
        constants::STATE_DISCONNECTED => Ok(ProfileState::Disconnected),
        constants::STATE_CONNECTING => Ok(ProfileState::Connecting),
        constants::STATE_CONNECTED => Ok(ProfileState::Connected),
        constants::STATE_DISCONNECTING => Ok(ProfileState::Disconnecting),
        unknown => Err(SignalError::State(unknown)),
    }
}

// SAFETY: This uniquely exports NativeEntry.vehicleLinkUp with the JNI (JNIEnv, jobject, String) ->
// void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_vehicleLinkUp")]
pub extern "system" fn vehicle_link_up(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    address: JString<'_>,
) {
    boundary(&mut env, |env: &mut Env<'_>| {
        deliver(VehicleSignal::LinkUp(vehicle(env, &address)?))
    });
}

// SAFETY: This uniquely exports NativeEntry.vehicleLinkDown with the JNI (JNIEnv, jobject, String)
// -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_vehicleLinkDown")]
pub extern "system" fn vehicle_link_down(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    address: JString<'_>,
) {
    boundary(&mut env, |env: &mut Env<'_>| {
        deliver(VehicleSignal::LinkDown(vehicle(env, &address)?))
    });
}

// SAFETY: This uniquely exports NativeEntry.vehicleLinkEncrypted with the JNI (JNIEnv, jobject,
// String) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_vehicleLinkEncrypted")]
pub extern "system" fn vehicle_link_encrypted(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    address: JString<'_>,
) {
    boundary(&mut env, |env: &mut Env<'_>| {
        deliver(VehicleSignal::LinkEncrypted(vehicle(env, &address)?))
    });
}

// SAFETY: This uniquely exports NativeEntry.vehicleAudioProfileChanged with the JNI (JNIEnv,
// jobject, String, int, int) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_vehicleAudioProfileChanged")]
pub extern "system" fn vehicle_audio_profile_changed(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    address: JString<'_>,
    java_profile: jint,
    java_state: jint,
) {
    boundary(&mut env, |env: &mut Env<'_>| {
        let vehicle = vehicle(env, &address)?;
        let profile = profile(java_profile).map_err(EntryError::Process)?;
        let state = state(java_state).map_err(EntryError::Process)?;
        deliver(VehicleSignal::AudioProfile {
            vehicle,
            profile,
            state,
        })
    });
}

// SAFETY: This uniquely exports NativeEntry.vehicleAudioProfilePresent with the JNI (JNIEnv,
// jobject, String, int) -> void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_vehicleAudioProfilePresent")]
pub extern "system" fn vehicle_audio_profile_present(
    mut env: EnvUnowned<'_>,
    _: JObject<'_>,
    address: JString<'_>,
    java_profile: jint,
) {
    boundary(&mut env, |env: &mut Env<'_>| {
        let vehicle = vehicle(env, &address)?;
        let profile = profile(java_profile).map_err(EntryError::Process)?;
        deliver(VehicleSignal::AudioProfilePresent { vehicle, profile })
    });
}

// SAFETY: This uniquely exports NativeEntry.bondsChanged with the JNI (JNIEnv, jobject) -> void
// signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_bondsChanged")]
pub extern "system" fn bonds_changed(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    boundary(&mut env, |_env| deliver(VehicleSignal::BondsChanged));
}

// SAFETY: This uniquely exports NativeEntry.bluetoothTurnedOn with the JNI (JNIEnv, jobject) ->
// void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_bluetoothTurnedOn")]
pub extern "system" fn bluetooth_turned_on(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    boundary(&mut env, |_env| deliver(VehicleSignal::BluetoothOn));
}

// SAFETY: This uniquely exports NativeEntry.bluetoothTurnedOff with the JNI (JNIEnv, jobject) ->
// void signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_bluetoothTurnedOff")]
pub extern "system" fn bluetooth_turned_off(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    boundary(&mut env, |_env| deliver(VehicleSignal::BluetoothOff));
}

// SAFETY: This uniquely exports NativeEntry.wifiTurnedOn with the JNI (JNIEnv, jobject) -> void
// signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_wifiTurnedOn")]
pub extern "system" fn wifi_turned_on(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    boundary(&mut env, |_env| deliver(VehicleSignal::WifiOn));
}

// SAFETY: This uniquely exports NativeEntry.wifiTurnedOff with the JNI (JNIEnv, jobject) -> void
// signature; the safe JNI wrappers preserve that ABI.
#[unsafe(export_name = "Java_org_halogenos_librehup_NativeEntry_wifiTurnedOff")]
pub extern "system" fn wifi_turned_off(mut env: EnvUnowned<'_>, _: JObject<'_>) {
    boundary(&mut env, |_env| deliver(VehicleSignal::WifiOff));
}

#[derive(Debug)]
pub enum SignalError {
    Address(AddressError),
    Profile(jint),
    State(jint),
    NotFollowed(NotRegistered),
}

impl Display for SignalError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Address(_) => formatter.write_str("a vehicle signal names an invalid address"),
            Self::Profile(profile) => {
                write!(
                    formatter,
                    "a vehicle signal names unknown audio profile {profile}"
                )
            }
            Self::State(state) => {
                write!(
                    formatter,
                    "a vehicle signal names unknown profile state {state}"
                )
            }
            Self::NotFollowed(_) => formatter.write_str("nothing follows the signals of vehicles"),
        }
    }
}

impl StdError for SignalError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Address(error) => Some(error),
            Self::NotFollowed(error) => Some(error),
            Self::Profile(_) | Self::State(_) => None,
        }
    }
}
