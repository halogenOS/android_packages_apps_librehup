// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_identity::CertificateFailure;
use librehup_language::Language;
use librehup_settings_core::{Clock, HourCycle, TimeOfDay};
use librehup_wireless_transport::{BluetoothAddress, PairedVehicle};

use super::TestResult;
use crate::copy::{
    certificate_failure_texts, message, status_label, title, vehicle_certificate_row_texts,
    vehicle_row_texts,
};
use crate::presentation::Status;
use crate::words::Words;
use crate::{Connection, VehicleCertificate};

#[test]
fn the_connected_status_shows_the_clock_and_the_half_of_the_day_it_names() -> TestResult {
    let times = [
        (0, HourCycle::TwelveHour),
        (12, HourCycle::TwelveHour),
        (13, HourCycle::TwentyFourHour),
    ];
    for language in Language::ALL {
        let mut labels = Vec::new();
        for (hour, hour_cycle) in times {
            let time = TimeOfDay::new(hour, 5)?;
            let clock = Clock { time, hour_cycle };
            let label = status_label(Words::of(language), Status::Since(time), hour_cycle);
            assert!(label.contains(&clock.to_string()), "{label}");
            if let Some(half) = clock.half_of_day() {
                assert!(label.contains(&half.to_string()), "{label}");
            }
            labels.push(label);
        }
        assert_ne!(labels[0], labels[1]);
    }
    Ok(())
}

#[test]
fn a_vehicle_without_a_name_is_titled_by_its_address() -> TestResult {
    let nameless = PairedVehicle {
        name: None,
        address: BluetoothAddress::new("02:00:00:00:00:01")?,
    };

    assert_eq!(vehicle_row_texts(&nameless), ("02:00:00:00:00:01", None));
    Ok(())
}

fn ready(
    version: Option<&str>,
    from_installed_app: bool,
    consent_granted: bool,
) -> VehicleCertificate {
    VehicleCertificate::Ready {
        version: version.map(str::to_owned),
        from_installed_app,
        consent_granted,
        rejected_by_vehicle: false,
    }
}

#[test]
fn every_vehicle_certificate_screen_has_its_own_title_and_message() {
    let screens = [
        VehicleCertificate::Needed {
            updates_allowed: false,
            rejected_by_vehicle: false,
        },
        VehicleCertificate::Needed {
            updates_allowed: true,
            rejected_by_vehicle: false,
        },
        VehicleCertificate::Declined {
            rejected_by_vehicle: false,
        },
        VehicleCertificate::Working,
        ready(None, false, true),
        VehicleCertificate::Failed {
            has_saved: false,
            updates_allowed: false,
            rejected_by_vehicle: false,
            cause: CertificateFailure::NetworkUnreachable,
        },
    ]
    .map(Connection::VehicleCertificate);
    for language in Language::ALL {
        let words = Words::of(language);
        for (index, screen) in screens.iter().enumerate() {
            for other in &screens[index + 1..] {
                assert_ne!(title(words, screen), title(words, other), "{screen:?}");
                assert_ne!(message(words, screen), message(words, other), "{screen:?}");
            }
        }
    }
}

#[test]
fn a_failed_certificate_message_tells_whether_a_saved_certificate_is_still_used() {
    let failed = |has_saved| {
        Connection::VehicleCertificate(VehicleCertificate::Failed {
            has_saved,
            updates_allowed: false,
            rejected_by_vehicle: false,
            cause: CertificateFailure::NetworkUnreachable,
        })
    };
    for language in Language::ALL {
        let words = Words::of(language);

        assert_eq!(title(words, &failed(true)), title(words, &failed(false)));
        assert_ne!(
            message(words, &failed(true)),
            message(words, &failed(false))
        );
    }
}

#[test]
fn a_ready_certificate_distinguishes_online_offline_and_local_messages() {
    let screen = |from_installed_app, consent_granted| {
        Connection::VehicleCertificate(ready(None, from_installed_app, consent_granted))
    };
    for language in Language::ALL {
        let words = Words::of(language);
        let online = message(words, &screen(false, true));
        let offline = message(words, &screen(false, false));
        let local = message(words, &screen(true, false));

        assert_ne!(online, offline, "{language:?}");
        assert_ne!(online, local, "{language:?}");
        assert_ne!(offline, local, "{language:?}");
        assert_eq!(message(words, &screen(true, true)), online, "{language:?}");
    }
}

#[test]
fn the_ready_certificate_row_names_its_version_unless_it_came_from_the_installed_app() {
    for language in Language::ALL {
        let words = Words::of(language);
        let detail = |certificate| vehicle_certificate_row_texts(words, &certificate).1;
        let versioned = detail(ready(Some("16.4.651"), false, true));
        let unversioned = detail(ready(None, false, true));
        let installed = detail(ready(Some("16.4.651"), true, false));

        assert!(versioned.contains("16.4.651"), "{versioned}");
        assert!(!unversioned.contains("16.4.651"), "{unversioned}");
        assert!(!installed.contains("16.4.651"), "{installed}");
        assert_ne!(unversioned, installed);
    }
}

#[test]
fn every_cause_of_a_failed_certificate_setup_names_itself_and_its_own_next_step() {
    let causes = [
        CertificateFailure::NetworkUnreachable,
        CertificateFailure::HttpStatus(503),
        CertificateFailure::MetadataUnverified,
        CertificateFailure::DownloadUnverified,
        CertificateFailure::SignerMismatch,
        CertificateFailure::ExtractionUnsupported,
        CertificateFailure::LocalStorage,
        CertificateFailure::Internal,
    ];
    for language in Language::ALL {
        let words = Words::of(language);
        let texts = causes.map(|cause| certificate_failure_texts(words, cause));
        for (index, (failure, next)) in texts.iter().enumerate() {
            for (other_failure, other_next) in &texts[index + 1..] {
                assert_ne!(failure, other_failure, "{language:?}");
                assert_ne!(next, other_next, "{language:?}");
            }
        }
    }
}

#[test]
fn a_refused_request_names_the_http_status_the_repository_answered() {
    for language in Language::ALL {
        let failure =
            certificate_failure_texts(Words::of(language), CertificateFailure::HttpStatus(503)).0;

        assert!(failure.contains("503"), "{failure}");
    }
}

fn sample_live_status() -> Result<(PairedVehicle, crate::LiveStatus), super::TestError> {
    use std::time::Duration;

    use librehup_wireless_transport::{FailureReason, VehicleName, WirelessStage};
    use librehup_wireless_wait::{
        AttemptOutcome, ConnectedAudioProfiles, IdleReason, LastAttempt, Link, LiveStatus,
        RadioState, RememberedVehicleStatus, VehiclePresence, WifiStatus, WirelessPath,
    };

    let car = PairedVehicle {
        name: VehicleName::new("Sample vehicle".to_owned()),
        address: BluetoothAddress::new("02:00:00:00:00:01")?,
    };
    let status = LiveStatus {
        bluetooth: RadioState::On,
        wifi: WifiStatus::On,
        vehicle: VehiclePresence::Remembered(RememberedVehicleStatus {
            vehicle: car.clone(),
            link: Link::Working,
            link_age: Some(Duration::from_secs(12)),
            reconnected_after_drop: Some(Duration::from_secs(38)),
            audio_profiles: ConnectedAudioProfiles {
                hands_free: true,
                media: true,
            },
            listen_active: true,
        }),
        reason: IdleReason::VehicleRefusingStart {
            count: 3,
            since: Some(Duration::from_secs(45)),
        },
        last_attempt: Some(LastAttempt {
            path: WirelessPath::Dial,
            stage: Some(WirelessStage::VehicleWifiStart),
            outcome: AttemptOutcome::Failed(FailureReason::VehicleWifiNotStarted),
            ago: Some(Duration::from_secs(18)),
        }),
    };
    Ok((car, status))
}

#[test]
fn live_status_card_stays_compact_and_diagnostics_keeps_full_guidance_in_all_languages()
-> TestResult {
    use std::time::Duration;

    use librehup_wireless_wait::{Hold, IdleReason, LiveStatus};

    use crate::live_status::{StatusTone, format_live_status, format_live_status_diagnostics};

    let (_, status) = sample_live_status()?;
    for language in Language::ALL {
        let words = Words::of(language);
        let formatted = format_live_status(words, &status);
        assert_eq!(formatted.tone, StatusTone::Alert);
        let summary = formatted
            .summary
            .as_deref()
            .unwrap_or_else(|| panic!("missing refusal summary in {language:?}"));
        assert!(
            summary.contains('3') && summary.contains("45s"),
            "{summary}"
        );
        if language == Language::En {
            assert!(summary.contains("first 45s ago"), "{summary}");
        }

        let diagnostic_lines = format_live_status_diagnostics(words, &status);
        assert!(
            diagnostic_lines.iter().any(|line| match language {
                Language::En => line.contains("may need a moment or an infotainment restart"),
                Language::De => line.contains("Infotainment-Neustart"),
            }),
            "{diagnostic_lines:?}"
        );
        assert!(
            diagnostic_lines.iter().any(|line| line.contains("12s")
                && line.contains("38s")
                && line.contains("HFP, A2DP")),
            "{diagnostic_lines:?}"
        );
        assert!(
            diagnostic_lines.iter().any(|line| line.contains("18s")),
            "{diagnostic_lines:?}"
        );

        let stopped = LiveStatus {
            reason: IdleReason::StoppedByUser {
                since: Some(Duration::from_secs(120)),
            },
            ..status.clone()
        };
        let stopped_display = format_live_status(words, &stopped);
        assert_eq!(stopped_display.tone, StatusTone::Neutral);
        assert!(
            stopped_display
                .summary
                .as_deref()
                .is_some_and(|line| line.contains("2m"))
        );
        let stopped_diag = format_live_status_diagnostics(words, &stopped);
        assert!(
            stopped_diag.iter().any(|line| match language {
                Language::En => line.contains("you can still start from the vehicle screen"),
                Language::De => line.contains("Fahrzeugdisplay"),
            }),
            "{stopped_diag:?}"
        );

        let stopped_no_age = LiveStatus {
            reason: IdleReason::StoppedByUser { since: None },
            ..status.clone()
        };
        if language == Language::En {
            let summary = format_live_status(words, &stopped_no_age)
                .summary
                .unwrap_or_default();
            assert!(summary.contains("Connect wirelessly"), "{summary}");
        }

        let ended = LiveStatus {
            reason: IdleReason::EndedOnVehicle,
            ..status.clone()
        };
        let ended_diag = format_live_status_diagnostics(words, &ended);
        assert!(
            ended_diag.iter().any(|line| match language {
                Language::En => {
                    line.contains("start from the vehicle screen or tap Connect wirelessly")
                }
                Language::De => line.contains("Kabellos verbinden"),
            }),
            "{ended_diag:?}"
        );

        let held = LiveStatus {
            reason: IdleReason::Held(Hold::LinkNotEncrypted),
            ..status.clone()
        };
        assert!(!format_live_status(words, &held).title.is_empty());
    }
    Ok(())
}

#[test]
fn live_status_card_renders_compact_and_diagnostics_dialog_shows_details() -> TestResult {
    use std::time::Duration;

    use librehup_wireless_wait::{IdleReason, LiveStatus};

    use crate::live_status::format_live_status;
    use crate::part::Part;

    let (car, status) = sample_live_status()?;
    let stopped = LiveStatus {
        reason: IdleReason::StoppedByUser {
            since: Some(Duration::from_secs(120)),
        },
        ..status.clone()
    };

    for language in Language::ALL {
        let words = Words::of(language);
        let formatted = format_live_status(words, &status);
        let summary = formatted
            .summary
            .as_deref()
            .unwrap_or_else(|| panic!("missing refusal summary in {language:?}"));
        let stopped_display = format_live_status(words, &stopped);
        let stopped_summary = stopped_display
            .summary
            .as_deref()
            .unwrap_or_else(|| panic!("missing stopped summary in {language:?}"));

        let mut shown = super::Shown::scaled(
            Connection::NotConnected(crate::IdleSurroundings {
                remembered_vehicle: Some(car.clone()),
                ..crate::IdleSurroundings::default()
            }),
            lavashell_core::prelude::TextScaling::default(),
            language,
        )?;
        let mut next_state = shown.state.get();
        next_state.live_status = status.clone();
        shown.state.set(next_state);
        shown.screen.frame()?;
        assert!(shown.shows(&Part::LiveStatus));
        let card = shown.screen.bounds(&Part::LiveStatus.tag())?;
        let card_texts: Vec<_> = shown
            .screen
            .texts_inside(card)
            .into_iter()
            .map(|(text, _)| text)
            .collect();
        assert_eq!(card_texts, [formatted.title.as_ref(), summary]);
        assert!(
            !card_texts.iter().any(|text| text.contains("HFP")),
            "main card should stay compact: {card_texts:?}"
        );

        shown.tap_part(&Part::DiagnosticsOpen)?;
        let dialog = shown.screen.bounds(&Part::DiagnosticsDialog.tag())?;
        let dialog_texts: Vec<_> = shown
            .screen
            .texts_inside(dialog)
            .into_iter()
            .map(|(text, _)| text)
            .collect();
        assert!(
            dialog_texts.iter().any(|text| text.contains("HFP, A2DP")),
            "expected environment line in diagnostics dialog: {dialog_texts:?}"
        );
        assert!(
            dialog_texts.iter().any(|text| text.contains("18s")),
            "expected last attempt line in diagnostics dialog: {dialog_texts:?}"
        );
        shown.tap_part(&Part::DiagnosticsClose)?;
        shown.settle_dialog()?;

        let mut updated_state = shown.state.get();
        updated_state.live_status = stopped.clone();
        shown.state.set(updated_state);
        shown.screen.frame()?;
        let updated_card = shown.screen.bounds(&Part::LiveStatus.tag())?;
        let updated_texts: Vec<_> = shown
            .screen
            .texts_inside(updated_card)
            .into_iter()
            .map(|(text, _)| text)
            .collect();
        assert_eq!(
            updated_texts,
            [stopped_display.title.as_ref(), stopped_summary]
        );
    }
    Ok(())
}
