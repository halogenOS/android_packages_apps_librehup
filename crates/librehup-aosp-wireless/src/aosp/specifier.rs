// SPDX-License-Identifier: GPL-3.0-only
use jni::objects::{Global, JObject, JValue};
use jni::{Env, jni_sig, jni_str};
use librehup_wireless_transport::{AccessPoint, Frequency};

const SPECIFIER_BUILDER: &jni::strings::JNIStr =
    jni_str!("android/net/wifi/WifiNetworkSpecifier$Builder");

pub(crate) fn specifier_builder(
    env: &mut Env<'_>,
    access_point: &AccessPoint,
) -> jni::errors::Result<Global<JObject<'static>>> {
    let builder = env.new_object(SPECIFIER_BUILDER, jni_sig!("()V"), &[])?;
    let ssid = env.new_string(access_point.ssid())?;
    let passphrase = env.new_string(access_point.passphrase().as_str())?;
    let _builder = env.call_method(
        &builder,
        jni_str!("setSsid"),
        jni_sig!("(Ljava/lang/String;)Landroid/net/wifi/WifiNetworkSpecifier$Builder;"),
        &[JValue::Object(&ssid)],
    )?;
    let _builder = env.call_method(
        &builder,
        jni_str!("setWpa2Passphrase"),
        jni_sig!("(Ljava/lang/String;)Landroid/net/wifi/WifiNetworkSpecifier$Builder;"),
        &[JValue::Object(&passphrase)],
    )?;
    if let Some(address) = access_point.bssid() {
        let text = env.new_string(address.as_str())?;
        let bssid = env
            .call_static_method(
                jni_str!("android/net/MacAddress"),
                jni_str!("fromString"),
                jni_sig!("(Ljava/lang/String;)Landroid/net/MacAddress;"),
                &[JValue::Object(&text)],
            )?
            .l()?;
        let _builder = env.call_method(
            &builder,
            jni_str!("setBssid"),
            jni_sig!("(Landroid/net/MacAddress;)Landroid/net/wifi/WifiNetworkSpecifier$Builder;"),
            &[JValue::Object(&bssid)],
        )?;
    }
    env.new_global_ref(builder)
}

pub(crate) fn prefer_frequency(
    env: &mut Env<'_>,
    builder: &Global<JObject<'static>>,
    frequency: Frequency,
) -> jni::errors::Result<()> {
    let frequencies = env.new_int_array(1)?;
    frequencies.set_region(env, 0, &[frequency.megahertz()])?;
    let _builder = env.call_method(
        builder,
        jni_str!("setPreferredChannelsFrequenciesMhz"),
        jni_sig!("([I)Landroid/net/wifi/WifiNetworkSpecifier$Builder;"),
        &[JValue::Object(&frequencies)],
    )?;
    Ok(())
}
