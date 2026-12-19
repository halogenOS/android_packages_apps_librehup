// SPDX-License-Identifier: GPL-3.0-only
#[cfg(target_os = "android")]
use lavashell_aosp as _;
#[cfg(target_os = "android")]
use librehup_aosp_permissions as _;
#[cfg(target_os = "android")]
use librehup_aosp_service as _;
#[cfg(target_os = "android")]
use librehup_aosp_wireless as _;
#[cfg(target_os = "android")]
use librehup_usb_transport as _;
#[cfg(target_os = "android")]
use std::ffi::c_void;

#[cfg(target_os = "android")]
// SAFETY: This uniquely exports the JNI_OnLoad(JavaVM, reserved) -> jint hook;
// both opaque pointers are accepted without being dereferenced.
#[unsafe(export_name = "JNI_OnLoad")]
pub extern "system" fn jni_on_load(_vm: *mut c_void, _reserved: *mut c_void) -> i32 {
    librehup_aosp_host::record_panics();
    if let Err(error) = librehup_aosp_host::forward_log_records() {
        librehup_aosp_host::log_warning(
            "records from the log crate are not written to the AOSP log",
            &error,
        );
    }
    match librehup_aosp_device_app::install().map(librehup_aosp_composition::install) {
        Ok(Ok(())) => librehup_aosp_host::jni_version(),
        Ok(Err(_)) | Err(_) => librehup_aosp_host::jni_error(),
    }
}
