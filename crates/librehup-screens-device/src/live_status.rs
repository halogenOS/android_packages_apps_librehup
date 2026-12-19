// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::borrow::Cow;
use std::time::Duration;

use librehup_usb_transport::VehicleApproval;
use librehup_wireless_transport::FailureReason;
use librehup_wireless_wait::{
    AttemptOutcome, ConnectedAudioProfiles, DisplayedAge, Hold, IdleReason, LastAttempt, Link,
    LiveStatus, RememberedVehicleStatus, VehiclePresence, WifiStatus, WirelessPath,
};

use crate::copy;
use crate::words::{
    StatusAgeHoursValues, StatusLastAttemptAgeValues, StatusLinkReconnectedValues,
    StatusRefusingDiagnosticsSinceValues, StatusRefusingSinceValues, Words,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum StatusTone {
    Neutral,
    Active,
    Alert,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct LiveStatusDisplay {
    pub tone: StatusTone,
    pub title: Cow<'static, str>,
    pub summary: Option<String>,
}

#[derive(Clone, Copy)]
enum DetailVerbosity {
    Compact,
    Diagnostic,
}

pub(crate) fn format_live_status(words: &Words, status: &LiveStatus) -> LiveStatusDisplay {
    let (tone, title, summary) = reason_copy(
        words,
        status.reason,
        &status.vehicle,
        DetailVerbosity::Compact,
    );
    LiveStatusDisplay {
        tone,
        title,
        summary,
    }
}

pub(crate) fn format_live_status_diagnostics(words: &Words, status: &LiveStatus) -> Vec<String> {
    let (_, title, detail) = reason_copy(
        words,
        status.reason,
        &status.vehicle,
        DetailVerbosity::Diagnostic,
    );
    let mut lines = vec![title.into_owned()];
    if let Some(detail) = detail {
        lines.push(detail);
    }
    if let Some(environment) = environment_line(words, &status.vehicle, status.wifi) {
        lines.push(environment);
    }
    if let Some(attempt) = status.last_attempt {
        lines.push(attempt_line(words, attempt));
    }
    lines
}

fn reason_copy(
    words: &Words,
    reason: IdleReason,
    vehicle: &VehiclePresence,
    verbosity: DetailVerbosity,
) -> (StatusTone, Cow<'static, str>, Option<String>) {
    match reason {
        IdleReason::NoRememberedVehicle => {
            let detail = match vehicle {
                VehiclePresence::NoneRememberedOtherConnected => words.status_no_vehicle_other_bt,
                VehiclePresence::NoneRemembered | VehiclePresence::Remembered(_) => {
                    words.status_no_vehicle_detail
                }
            };
            (
                StatusTone::Neutral,
                words.status_no_vehicle_title.into(),
                Some(detail.to_owned()),
            )
        }
        IdleReason::BluetoothOff => (
            StatusTone::Alert,
            words.status_bluetooth_off_title.into(),
            Some(words.status_bluetooth_off_detail.to_owned()),
        ),
        IdleReason::WifiOff => (
            StatusTone::Alert,
            words.status_wifi_off_title.into(),
            Some(words.status_wifi_off_detail.to_owned()),
        ),
        IdleReason::VehicleOutOfRange { since } => (
            StatusTone::Neutral,
            words.status_out_of_range_title.into(),
            since.map(|age| words.status_out_of_range_since.with(format_age(words, age))),
        ),
        IdleReason::StoppedByUser { since } => (
            StatusTone::Neutral,
            words.status_stopped_title.into(),
            Some(stopped_detail(words, since, verbosity)),
        ),
        IdleReason::EndedOnVehicle => (
            StatusTone::Neutral,
            words.status_ended_on_vehicle_title.into(),
            Some(
                match verbosity {
                    DetailVerbosity::Compact => words.status_ended_on_vehicle_detail,
                    DetailVerbosity::Diagnostic => words.status_ended_on_vehicle_diagnostics,
                }
                .to_owned(),
            ),
        ),
        IdleReason::WaitingForVehicle {
            active_dial,
            listening,
        } => waiting_copy(words, active_dial, listening),
        IdleReason::Held(hold) => (StatusTone::Neutral, hold_title(words, hold).into(), None),
        IdleReason::VehicleRefusingStart { count, since } => (
            StatusTone::Alert,
            words.status_refusing_title.into(),
            Some(refusing_detail(words, count, since, verbosity)),
        ),
        IdleReason::NeedsUserAction(failure) => (
            StatusTone::Alert,
            words.status_needs_action_title.into(),
            Some(failure_label(words, failure).to_owned()),
        ),
        IdleReason::UsbReady(approval) => match approval {
            VehicleApproval::Granted => (
                StatusTone::Active,
                words.status_usb_ready_title.into(),
                None,
            ),
            VehicleApproval::Needed | VehicleApproval::Refused => (
                StatusTone::Neutral,
                words.status_usb_approval_title.into(),
                None,
            ),
        },
        IdleReason::Connecting(stage) => (
            StatusTone::Active,
            words
                .status_connecting_title
                .with(copy::stage_label(words, stage))
                .into(),
            None,
        ),
        IdleReason::Projecting => (
            StatusTone::Active,
            words.status_projecting_title.into(),
            None,
        ),
    }
}

const fn hold_title(words: &Words, hold: Hold) -> &'static str {
    match hold {
        Hold::LinkNotEncrypted => words.status_held_encryption_title,
        Hold::AudioChanging => words.status_held_audio_title,
        Hold::ShortLinks => words.status_held_short_links_title,
        Hold::UsbAttached => words.status_held_usb_title,
        Hold::DialsPaused => words.status_held_dials_paused_title,
    }
}

fn stopped_detail(words: &Words, since: Option<Duration>, verbosity: DetailVerbosity) -> String {
    match (verbosity, since) {
        (DetailVerbosity::Compact, Some(age)) => {
            words.status_stopped_since.with(format_age(words, age))
        }
        (DetailVerbosity::Compact, None) => words.status_stopped_detail.to_owned(),
        (DetailVerbosity::Diagnostic, Some(age)) => words
            .status_stopped_diagnostics_since
            .with(format_age(words, age)),
        (DetailVerbosity::Diagnostic, None) => words.status_stopped_diagnostics_detail.to_owned(),
    }
}

fn waiting_copy(
    words: &Words,
    active_dial: bool,
    listening: bool,
) -> (StatusTone, Cow<'static, str>, Option<String>) {
    let (tone, detail) = if active_dial {
        (StatusTone::Active, words.status_waiting_open_link)
    } else if listening {
        (StatusTone::Neutral, words.status_waiting_listening)
    } else {
        (StatusTone::Neutral, words.status_waiting_ready)
    };
    (
        tone,
        words.status_waiting_title.into(),
        Some(detail.to_owned()),
    )
}

fn refusing_detail(
    words: &Words,
    count: u32,
    since: Option<Duration>,
    verbosity: DetailVerbosity,
) -> String {
    match (verbosity, since) {
        (DetailVerbosity::Compact, Some(age)) => {
            let formatted = format_age(words, age);
            words.status_refusing_since.with(StatusRefusingSinceValues {
                count: &count,
                age: &formatted,
            })
        }
        (DetailVerbosity::Compact, None) => words.status_refusing_detail.with(count),
        (DetailVerbosity::Diagnostic, Some(age)) => {
            let formatted = format_age(words, age);
            words
                .status_refusing_diagnostics_since
                .with(StatusRefusingDiagnosticsSinceValues {
                    count: &count,
                    age: &formatted,
                })
        }
        (DetailVerbosity::Diagnostic, None) => words.status_refusing_diagnostics_detail.with(count),
    }
}

fn environment_line(words: &Words, vehicle: &VehiclePresence, wifi: WifiStatus) -> Option<String> {
    let mut parts = Vec::new();
    if let VehiclePresence::Remembered(remembered) = vehicle {
        parts.push(link_segment(words, remembered));
        if let Some(audio) = audio_segment(words, remembered.audio_profiles) {
            parts.push(audio.to_owned());
        }
    }
    if let Some(wifi_text) = wifi_segment(words, wifi) {
        parts.push(wifi_text.to_owned());
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(words.status_part_separator))
    }
}

fn link_segment(words: &Words, remembered: &RememberedVehicleStatus) -> String {
    if let (Some(age), Some(drop)) = (remembered.link_age, remembered.reconnected_after_drop)
        && remembered.link.vehicle_is_near()
    {
        let age_text = format_age(words, age);
        let drop_text = format_age(words, drop);
        return words
            .status_link_reconnected
            .with(StatusLinkReconnectedValues {
                age: &age_text,
                drop: &drop_text,
            });
    }
    match (remembered.link, remembered.link_age) {
        (Link::Working, Some(age)) => words.status_link_encrypted_age.with(format_age(words, age)),
        (Link::Working, None) => words.status_link_encrypted.to_owned(),
        (Link::Up, Some(age)) => words.status_link_up_age.with(format_age(words, age)),
        (Link::Up, None) => words.status_link_up.to_owned(),
        (Link::Down, Some(age)) => words.status_link_down_age.with(format_age(words, age)),
        (Link::Down, None) => words.status_link_down.to_owned(),
        (Link::Unknown, _) => words.status_link_unknown.to_owned(),
    }
}

const fn audio_segment(words: &Words, profiles: ConnectedAudioProfiles) -> Option<&'static str> {
    match (profiles.hands_free, profiles.media) {
        (true, true) => Some(words.status_audio_hfp_a2dp),
        (true, false) => Some(words.status_audio_hfp),
        (false, true) => Some(words.status_audio_a2dp),
        (false, false) => None,
    }
}

const fn wifi_segment(words: &Words, wifi: WifiStatus) -> Option<&'static str> {
    match wifi {
        WifiStatus::Unknown => None,
        WifiStatus::Off => Some(words.status_wifi_off),
        WifiStatus::On => Some(words.status_wifi_on),
        WifiStatus::VehicleJoined => Some(words.status_wifi_joined),
    }
}

fn attempt_line(words: &Words, attempt: LastAttempt) -> String {
    let mut parts = vec![path_label(words, attempt.path)];
    if let Some(stage) = attempt.stage {
        parts.push(copy::stage_label(words, stage));
    }
    parts.push(outcome_label(words, attempt.outcome));
    let summary = parts.join(words.status_part_separator);
    match attempt.ago {
        Some(age) => {
            let formatted = format_age(words, age);
            words
                .status_last_attempt_age
                .with(StatusLastAttemptAgeValues {
                    age: &formatted,
                    summary: &summary,
                })
        }
        None => words.status_last_attempt.with(&summary),
    }
}

const fn path_label(words: &Words, path: WirelessPath) -> &'static str {
    match path {
        WirelessPath::Listen => words.status_path_listen,
        WirelessPath::Dial => words.status_path_dial,
        WirelessPath::RememberedWifi => words.status_path_wifi,
    }
}

const fn outcome_label(words: &Words, outcome: AttemptOutcome) -> &'static str {
    match outcome {
        AttemptOutcome::Connected => words.status_outcome_connected,
        AttemptOutcome::Stopped => words.status_outcome_stopped,
        AttemptOutcome::ProjectionRefused => words.status_outcome_refused,
        AttemptOutcome::Failed(reason) => failure_label(words, reason),
    }
}

const fn failure_label(words: &Words, reason: FailureReason) -> &'static str {
    match reason {
        FailureReason::BluetoothOff | FailureReason::BluetoothUnavailable => {
            words.bluetooth_needed_title
        }
        FailureReason::PermissionMissing => words.permissions_needed_title,
        FailureReason::WifiNotJoined => words.wifi_not_joined_title,
        FailureReason::VehicleWifiNotStarted => words.vehicle_wifi_not_started_title,
        FailureReason::VehicleWifiDisabled => words.vehicle_wifi_disabled_title,
        FailureReason::ProjectionAlreadyStarted => words.projection_already_started_title,
        FailureReason::SetupUnsupported => words.setup_unsupported_title,
        FailureReason::ConnectionFailed => words.connection_failed_title,
        FailureReason::VpnCoversVehicle | FailureReason::VpnRequired => words.vpn_blocks_title,
        FailureReason::VehicleNotPaired => words.vehicle_not_paired_title,
        FailureReason::CheckDevice => words.check_device_title,
    }
}

fn format_age(words: &Words, duration: Duration) -> String {
    match DisplayedAge::of(duration) {
        DisplayedAge::Seconds(seconds) => words.status_age_seconds.with(seconds),
        DisplayedAge::Minutes(minutes) => words.status_age_minutes.with(minutes),
        DisplayedAge::HoursAndMinutes { hours, minutes } => {
            words.status_age_hours.with(StatusAgeHoursValues {
                hours: &hours,
                minutes: &minutes,
            })
        }
    }
}
