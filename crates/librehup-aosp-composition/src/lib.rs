// SPDX-License-Identifier: GPL-3.0-only
#![cfg_attr(not(target_os = "android"), forbid(unsafe_code))]

#[cfg(any(target_os = "android", test))]
mod app_access_file;
#[cfg(any(target_os = "android", test))]
mod app_identities;
#[cfg(any(target_os = "android", test))]
mod cards_on_home;
#[cfg(any(target_os = "android", test))]
mod certificate_update;
#[cfg(any(target_os = "android", test))]
mod coordinator;
#[cfg(any(target_os = "android", test))]
mod encoder_recovery;
#[cfg(any(target_os = "android", test))]
mod file_keeper;
#[cfg(any(target_os = "android", test))]
mod home_apps_file;
#[cfg(any(target_os = "android", test))]
mod inbox;
#[cfg(any(target_os = "android", test))]
mod installation;
#[cfg(any(target_os = "android", test))]
mod integrations_status;
#[cfg(any(target_os = "android", test))]
mod latest;
#[cfg(any(target_os = "android", test))]
mod notification_settings_file;
#[cfg(any(target_os = "android", test))]
mod notifications_session;
#[cfg(any(target_os = "android", test))]
mod now_playing;
#[cfg(any(target_os = "android", test))]
mod offered_windows;
#[cfg(any(target_os = "android", test))]
mod paused_by_vehicle_file;
#[cfg(any(target_os = "android", test))]
mod private_file;
#[cfg(any(target_os = "android", test))]
mod projected_icons;
#[cfg(any(target_os = "android", test))]
mod receiver_bench;
#[cfg(any(target_os = "android", test))]
mod remembered_usb_vehicles_file;
#[cfg(any(target_os = "android", test))]
mod safe_mode_screen;
#[cfg(any(target_os = "android", test))]
mod security_settings_file;
#[cfg(any(target_os = "android", test))]
mod session_keys;
#[cfg(any(target_os = "android", test))]
mod session_playback;
#[cfg(any(target_os = "android", test))]
mod session_security;
#[cfg(any(target_os = "android", test))]
mod settings_file;
#[cfg(any(target_os = "android", test))]
mod usb_guard;
#[cfg(any(target_os = "android", test))]
mod vehicle_certificate;
#[cfg(any(target_os = "android", test))]
mod vehicle_frame_timing;
#[cfg(any(target_os = "android", test))]
mod vehicle_services;
#[cfg(any(target_os = "android", test))]
mod vehicle_wait_state;
#[cfg(any(target_os = "android", test))]
mod words;

#[cfg(target_os = "android")]
mod aap_identity;
#[cfg(target_os = "android")]
mod audio_failure;
#[cfg(target_os = "android")]
mod audio_thread;
#[cfg(target_os = "android")]
mod certificate_rejection;
#[cfg(target_os = "android")]
mod cover_thread;
#[cfg(target_os = "android")]
mod device_following;
#[cfg(target_os = "android")]
mod encoder_run;
#[cfg(target_os = "android")]
mod event;
#[cfg(target_os = "android")]
mod hosted_activities;
#[cfg(target_os = "android")]
mod integrations_failure;
#[cfg(target_os = "android")]
mod managed_apps;
#[cfg(target_os = "android")]
mod material;
#[cfg(target_os = "android")]
mod media_volume_file;
#[cfg(target_os = "android")]
mod nearby_devices;
#[cfg(target_os = "android")]
mod no_longer_asked_file;
#[cfg(target_os = "android")]
mod notifications_failure;
#[cfg(target_os = "android")]
mod now_playing_failure;
#[cfg(target_os = "android")]
mod now_playing_relay;
#[cfg(target_os = "android")]
mod other_apps_audio;
#[cfg(target_os = "android")]
mod platform_covers;
#[cfg(target_os = "android")]
mod playback_capture_failure;
#[cfg(target_os = "android")]
mod process;
#[cfg(target_os = "android")]
mod remembered_vehicle_file;
#[cfg(target_os = "android")]
mod run;
#[cfg(target_os = "android")]
mod service;
#[cfg(target_os = "android")]
mod session;
#[cfg(target_os = "android")]
mod session_files;
#[cfg(target_os = "android")]
mod speed_estimate;
#[cfg(target_os = "android")]
mod speed_estimate_failure;
#[cfg(target_os = "android")]
mod storage;
#[cfg(target_os = "android")]
mod templated_app_hosting;
#[cfg(target_os = "android")]
mod templated_apps_failure;
#[cfg(target_os = "android")]
mod vehicle_host;
#[cfg(target_os = "android")]
mod vehicle_look;
#[cfg(target_os = "android")]
mod vehicle_media_failure;
#[cfg(target_os = "android")]
mod vehicle_media_sources;
#[cfg(target_os = "android")]
mod vehicle_screen;
#[cfg(target_os = "android")]
mod vehicle_session;
#[cfg(target_os = "android")]
mod vehicle_view;
#[cfg(target_os = "android")]
mod vehicle_windows;
#[cfg(target_os = "android")]
mod video_encoding;
#[cfg(target_os = "android")]
mod wait_log;
#[cfg(target_os = "android")]
mod worker;

#[cfg(target_os = "android")]
pub use app_access_file::AppAccessFailure;
#[cfg(target_os = "android")]
pub use audio_failure::HostedAudioFailure;
#[cfg(target_os = "android")]
pub use cards_on_home::CardsOnHomeFailure;
#[cfg(target_os = "android")]
pub use coordinator::ConsentError;
#[cfg(target_os = "android")]
pub use event::{
    CompositionError, Event, HostedAppsFailure, InstallError, NotificationsAskFailure,
    ReceiverBenchReport, ServiceFailure, SessionStartError, VehicleScreenFailure,
    VehicleVideoError, WaitFailure,
};
#[cfg(target_os = "android")]
pub use home_apps_file::HomeAppsFailure;
#[cfg(target_os = "android")]
pub use hosted_activities::ActivityHostingFailure;
#[cfg(target_os = "android")]
pub use integrations_failure::IntegrationsFailure;
#[cfg(target_os = "android")]
pub use librehup_vehicle_audio::UnplayableFormat;
#[cfg(target_os = "android")]
pub use librehup_vehicle_video::{TimelineExhausted, Unstartable};
#[cfg(target_os = "android")]
pub use managed_apps::ManagedAppsError;
#[cfg(target_os = "android")]
pub use material::MaterialError;
#[cfg(target_os = "android")]
pub use nearby_devices::{NearbyDevicesError, ask_for_nearby_devices, read_nearby_devices};
#[cfg(target_os = "android")]
pub use no_longer_asked_file::NoLongerAskedError;
#[cfg(target_os = "android")]
pub use notification_settings_file::NotificationSettingsFailure;
#[cfg(target_os = "android")]
pub use notifications_failure::NotificationsFailure;
#[cfg(target_os = "android")]
pub use now_playing_failure::NowPlayingFailure;
#[cfg(target_os = "android")]
pub use paused_by_vehicle_file::PausedByVehicleError;
#[cfg(target_os = "android")]
pub use platform_covers::CoverError;
#[cfg(target_os = "android")]
pub use playback_capture_failure::PlaybackCaptureFailure;
#[cfg(target_os = "android")]
pub use process::{
    active_notifications, allow_vehicle_certificate_download, app_access_policy, arm_safe_mode,
    check_vehicle_certificate_update, confirm_usb_vehicle, connect_wireless, consent,
    disarm_safe_mode, dismiss_all_notifications, dismiss_notification, dismiss_usb_vehicle,
    install, list_managed_apps, notification_access_status, notification_settings,
    open_notification_access_settings, open_usb_vehicle, read_security_settings,
    remove_vehicle_certificate, revoke_vehicle_certificate_consent, set_app_access,
    set_app_access_lock_all, set_device_screen_visible, set_notification_settings,
    set_projection_mode, set_security_settings, stop, tap_notification, vehicle_certificate_status,
};
#[cfg(target_os = "android")]
pub use receiver_bench::ReceiverBenchFailure;
#[cfg(target_os = "android")]
pub use remembered_usb_vehicles_file::RememberedUsbVehiclesFailure;
#[cfg(target_os = "android")]
pub use remembered_vehicle_file::RememberedVehicleError;
#[cfg(target_os = "android")]
pub use security_settings_file::SecuritySettingsFailure;
#[cfg(target_os = "android")]
pub use service::{AccessNoticeError, show_access_notice};
#[cfg(target_os = "android")]
pub use session_security::SessionAuthorization;
#[cfg(target_os = "android")]
pub use settings_file::{SettingsFailure, TomlError, UnreadSettingsFile};
#[cfg(target_os = "android")]
pub use speed_estimate_failure::SpeedEstimateFailure;
#[cfg(target_os = "android")]
pub use templated_apps_failure::TemplatedAppsFailure;
#[cfg(target_os = "android")]
pub use vehicle_certificate::VehicleCertificateStatus;
#[cfg(target_os = "android")]
pub use vehicle_host::VehicleTouchError;
#[cfg(target_os = "android")]
pub use vehicle_media_failure::VehicleMediaFailure;
