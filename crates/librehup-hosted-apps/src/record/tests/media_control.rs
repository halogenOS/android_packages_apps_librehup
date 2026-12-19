// SPDX-License-Identifier: GPL-3.0-only
use librehup_media_core::MediaAction;

use super::tracks::{MUSIC, RADIO, both_attached};
use super::{Call, FakeBinder, Vehicle, connected, contract, music};
use crate::{BindingId, Change, HostedApps, HostingError, Link};

#[test]
fn a_track_control_without_a_vehicle_sends_nothing() {
    let mut apps = HostedApps::<FakeBinder>::new(contract());

    assert!(
        apps.control_track(BindingId::new(MUSIC), MediaAction::Play)
            .is_ok()
    );
}

#[test]
fn a_track_control_goes_to_the_attached_app_of_its_binding() {
    let mut vehicle = both_attached();

    let sent = vehicle
        .apps
        .control_track(BindingId::new(RADIO), MediaAction::SkipToNext);

    assert!(sent.is_ok());
    assert_eq!(
        vehicle.binder.take(),
        [Call::Control(RADIO, MediaAction::SkipToNext)]
    );
}

#[test]
fn nothing_is_sent_to_an_app_that_is_not_attached() {
    let mut vehicle = Vehicle::with_binding();
    vehicle.apply(connected(MUSIC));
    let _attach_checked_by_the_hosting_tests = vehicle.binder.take();

    assert!(
        vehicle
            .apps
            .control_track(BindingId::new(MUSIC), MediaAction::Play)
            .is_ok()
    );
    let mut vehicle = both_attached();
    vehicle.apply(Change::Disconnected(BindingId::new(MUSIC)));
    assert!(
        vehicle
            .apps
            .control_track(BindingId::new(MUSIC), MediaAction::Play)
            .is_ok()
    );

    assert_eq!(vehicle.binder.take(), Vec::<Call>::new());
}

#[test]
fn a_failed_control_call_is_returned_and_the_app_stays_attached() {
    let mut vehicle = Vehicle::attached();
    vehicle
        .binder
        .refuse(|call| matches!(call, Call::Control(_, MediaAction::Pause)));

    let failed = vehicle
        .apps
        .control_track(BindingId::new(MUSIC), MediaAction::Pause);

    assert!(matches!(
        failed,
        Err(HostingError::Control { app, .. }) if app == music()
    ));
    assert!(matches!(
        vehicle.link(&music()),
        Some(Link::Attached { .. })
    ));
}
