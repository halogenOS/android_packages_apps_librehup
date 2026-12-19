// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_hosted_audio::VehicleAudioChannel;

use super::LiveRegistrations;

#[test]
fn the_number_of_a_live_registration_finds_it_with_its_channel() {
    static REGISTRATIONS: LiveRegistrations = LiveRegistrations::new();
    let media = REGISTRATIONS.enter(VehicleAudioChannel::Media);
    let guidance = REGISTRATIONS.enter(VehicleAudioChannel::Guidance);
    assert_eq!(
        REGISTRATIONS.find(guidance.registration().number()),
        Some(guidance.registration())
    );
    assert_eq!(
        REGISTRATIONS.find(media.registration().number()),
        Some(media.registration())
    );
    assert_eq!(
        guidance.registration().channel(),
        VehicleAudioChannel::Guidance
    );
}

#[test]
fn every_registration_gets_its_own_number() {
    static REGISTRATIONS: LiveRegistrations = LiveRegistrations::new();
    let first = REGISTRATIONS.enter(VehicleAudioChannel::System);
    let second = REGISTRATIONS.enter(VehicleAudioChannel::System);
    assert_ne!(
        first.registration().number(),
        second.registration().number()
    );
}

#[test]
fn the_number_of_an_ended_registration_finds_nothing() {
    static REGISTRATIONS: LiveRegistrations = LiveRegistrations::new();
    let ended = REGISTRATIONS.enter(VehicleAudioChannel::Media);
    let kept = REGISTRATIONS.enter(VehicleAudioChannel::Media);
    let number = ended.registration().number();
    drop(ended);
    assert_eq!(REGISTRATIONS.find(number), None);
    assert_eq!(
        REGISTRATIONS.find(kept.registration().number()),
        Some(kept.registration())
    );
}

#[test]
fn a_number_never_handed_out_finds_nothing() {
    static REGISTRATIONS: LiveRegistrations = LiveRegistrations::new();
    let live = REGISTRATIONS.enter(VehicleAudioChannel::Media);
    assert_eq!(REGISTRATIONS.find(live.registration().number() + 1), None);
}

#[test]
fn ending_a_registration_advances_the_watermark_only_past_dead_registrations() {
    static REGISTRATIONS: LiveRegistrations = LiveRegistrations::new();
    let mut first = REGISTRATIONS.enter(VehicleAudioChannel::Media);
    let mut second = REGISTRATIONS.enter(VehicleAudioChannel::Guidance);
    let first_num = first.registration().number();
    let second_num = second.registration().number();
    assert_eq!(second.end(), first_num);
    assert_eq!(REGISTRATIONS.find(second_num), None);
    assert_eq!(REGISTRATIONS.find(first_num), Some(first.registration()));
    assert_eq!(first.end(), second_num + 1);
    assert_eq!(REGISTRATIONS.find(first_num), None);
}
