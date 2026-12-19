// SPDX-License-Identifier: GPL-3.0-only
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use librehup_media_core::{Media, MediaAction, PlaybackState, Player};
use librehup_projection_api::SessionId;

use super::{HostedApps, HostingError, Link, Refusal, TrackFeed};
use crate::{
    AppBinder, BindingId, CallFailure, Change, Contract, DeclaredParts, HostedTrack, ListedService,
    PartDeclaration, PendingTracks, ServiceName, TrackOffer, Version,
};

mod cards;
mod media_control;
mod text_fields;
mod tracks;
mod windows;

const VERSION: Version = Version::new(8);
const PERMISSION: &str = "org.example.permission.BIND_PROJECTED_APP";
const VEHICLE: SessionId = SessionId::new(1);

#[derive(Clone, Debug, Eq, PartialEq)]
enum Call {
    List,
    Bind(i64, ServiceName, Duration),
    Attach(i64),
    Control(i64, MediaAction),
    Unbind(i64),
    Close,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Refused;

type Refuses = fn(&Call) -> bool;

#[derive(Clone, Default)]
struct FakeBinder {
    calls: Rc<RefCell<Vec<Call>>>,
    refused: Rc<Cell<Option<Refuses>>>,
}

impl FakeBinder {
    fn take(&self) -> Vec<Call> {
        self.calls.take()
    }

    fn refuse(&self, calls: Refuses) {
        self.refused.set(Some(calls));
    }

    fn record(&self, call: Call) -> Result<(), Refused> {
        let refused = self.refused.get().is_some_and(|refused| refused(&call));
        self.calls.borrow_mut().push(call);
        if refused { Err(Refused) } else { Ok(()) }
    }
}

impl AppBinder for FakeBinder {
    type Error = Refused;

    fn list_apps(&mut self) -> Result<(), Self::Error> {
        self.record(Call::List)
    }

    fn bind(
        &mut self,
        binding: BindingId,
        app: &ServiceName,
        pause: Duration,
    ) -> Result<(), Self::Error> {
        self.record(Call::Bind(binding.as_i64(), app.clone(), pause))
    }

    fn attach(&mut self, binding: BindingId) -> Result<(), Self::Error> {
        self.record(Call::Attach(binding.as_i64()))
    }

    fn control_media(
        &mut self,
        binding: BindingId,
        action: MediaAction,
    ) -> Result<(), Self::Error> {
        self.record(Call::Control(binding.as_i64(), action))
    }

    fn unbind(&mut self, binding: BindingId) -> Result<(), Self::Error> {
        self.record(Call::Unbind(binding.as_i64()))
    }

    fn close(self) -> Result<(), Self::Error> {
        self.record(Call::Close)
    }
}

fn contract() -> Contract {
    Contract {
        version: VERSION,
        bind_permission: PERMISSION.to_owned(),
    }
}

fn music() -> ServiceName {
    ServiceName::new("org.example.music", "org.example.music.Projected")
}

fn radio() -> ServiceName {
    ServiceName::new("org.example.radio", "org.example.radio.Projected")
}

fn hosted(name: ServiceName) -> ListedService<Refused> {
    ListedService {
        name,
        permission: Some(PERMISSION.to_owned()),
        parts: PartDeclaration::Read(DeclaredParts::default()),
    }
}

fn bind(binding: i64, app: ServiceName) -> Call {
    Call::Bind(binding, app, Duration::ZERO)
}

fn rebind(binding: i64, app: ServiceName, pause_seconds: u64) -> Call {
    Call::Bind(binding, app, Duration::from_secs(pause_seconds))
}

fn connected(binding: i64) -> Change<Refused> {
    Change::Connected {
        binding: BindingId::new(binding),
        version: VERSION,
    }
}

fn attached(binding: i64, track: TrackOffer) -> Change<Refused> {
    Change::Attached {
        binding: BindingId::new(binding),
        track,
    }
}

fn track(title: &str) -> HostedTrack {
    track_in(Some(PlaybackState::Playing), title)
}

fn track_in(state: Option<PlaybackState>, title: &str) -> HostedTrack {
    HostedTrack {
        player: Player::Loaded {
            state,
            media: Media {
                title: Some(title.to_owned()),
                artist: None,
                album: None,
                cover: None,
                progress: None,
            },
        },
        actions: BTreeSet::new(),
    }
}

struct Vehicle {
    apps: HostedApps<FakeBinder>,
    binder: FakeBinder,
    tracks: Arc<PendingTracks>,
}

impl Vehicle {
    fn connect() -> Self {
        let binder = FakeBinder::default();
        let mut apps = HostedApps::new(contract());
        assert!(apps.vehicle_connected(VEHICLE, binder.clone()).is_empty());
        Self {
            apps,
            binder,
            tracks: Arc::default(),
        }
    }

    fn with_binding() -> Self {
        let mut vehicle = Self::connect();
        vehicle.apply(Change::Listed(vec![hosted(music())]));
        assert_eq!(vehicle.binder.take(), [Call::List, bind(1, music())]);
        vehicle
    }

    fn attached() -> Self {
        let mut vehicle = Self::with_binding();
        vehicle.apply(connected(1));
        vehicle.apply(attached(1, TrackOffer::Offered));
        assert_eq!(vehicle.binder.take(), [Call::Attach(1)]);
        vehicle
    }

    fn apply(&mut self, change: Change<Refused>) {
        assert!(self.apps.apply(change).is_empty());
    }

    fn send_track(&mut self, binding: i64, title: &str) {
        self.send(binding, track(title));
    }

    fn send(&mut self, binding: i64, track: HostedTrack) {
        let arrival = self
            .tracks
            .replace(BindingId::new(binding), track)
            .unwrap_or_else(|| panic!("a track of binding {binding} is still pending"));
        self.apply(Change::Track(arrival));
    }

    fn link(&self, app: &ServiceName) -> Option<&Link> {
        self.apps
            .apps()
            .find(|(name, _)| *name == app)
            .map(|(_, link)| link)
    }

    fn title(&self, app: &ServiceName) -> Option<String> {
        match self.link(app) {
            Some(Link::Attached {
                track: TrackFeed::Newest(track),
                ..
            }) => match &track.player {
                Player::Loaded { media, .. } => media.title.clone(),
                Player::NoMedia => None,
            },
            _ => None,
        }
    }
}

#[test]
fn a_connected_vehicle_binds_attaches_and_collects_the_track_of_the_app() {
    let mut vehicle = Vehicle::with_binding();
    assert!(matches!(
        vehicle.link(&music()),
        Some(Link::Binding(binding)) if binding.as_i64() == 1
    ));

    vehicle.apply(connected(1));
    assert_eq!(vehicle.binder.take(), [Call::Attach(1)]);
    assert!(matches!(
        vehicle.link(&music()),
        Some(Link::Attaching { .. })
    ));

    vehicle.apply(attached(1, TrackOffer::Offered));
    assert!(matches!(
        vehicle.link(&music()),
        Some(Link::Attached {
            track: TrackFeed::Waiting,
            ..
        })
    ));

    vehicle.send_track(1, "First Song");
    assert_eq!(vehicle.title(&music()).as_deref(), Some("First Song"));
    assert_eq!(vehicle.binder.take(), Vec::<Call>::new());
}

#[test]
fn only_services_that_require_the_bind_permission_are_bound() {
    let mut vehicle = Vehicle::connect();
    let player = ServiceName::new("org.example.player", "org.example.player.Projected");

    vehicle.apply(Change::Listed(vec![
        ListedService {
            name: radio(),
            permission: None,
            parts: PartDeclaration::Read(DeclaredParts::default()),
        },
        ListedService {
            name: player.clone(),
            permission: Some("org.example.permission.OTHER".to_owned()),
            parts: PartDeclaration::Read(DeclaredParts::default()),
        },
        hosted(music()),
    ]));

    assert_eq!(vehicle.binder.take(), [Call::List, bind(1, music())]);
    assert!(vehicle.link(&radio()).is_none());
    assert!(vehicle.link(&player).is_none());
}

#[test]
fn tracks_sent_before_the_record_applies_them_leave_only_the_newest() {
    let mut vehicle = Vehicle::attached();
    let arrival = vehicle
        .tracks
        .replace(BindingId::new(1), track("First Song"));
    assert!(
        vehicle
            .tracks
            .replace(BindingId::new(1), track("Second Song"))
            .is_none()
    );

    vehicle.apply(Change::Track(
        arrival.unwrap_or_else(|| panic!("no arrival for the first track")),
    ));

    assert_eq!(vehicle.title(&music()).as_deref(), Some("Second Song"));
}

#[test]
fn an_app_whose_process_died_is_attached_again_once_it_restarts() {
    let mut vehicle = Vehicle::attached();
    vehicle.send_track(1, "First Song");

    vehicle.apply(Change::Disconnected(BindingId::new(1)));
    assert!(matches!(
        vehicle.link(&music()),
        Some(Link::Restarting(binding)) if binding.as_i64() == 1
    ));
    assert_eq!(vehicle.binder.take(), Vec::<Call>::new());

    vehicle.apply(connected(1));
    vehicle.apply(attached(1, TrackOffer::Offered));
    vehicle.send_track(1, "Second Song");
    assert_eq!(vehicle.binder.take(), [Call::Attach(1)]);
    assert_eq!(vehicle.title(&music()).as_deref(), Some("Second Song"));
}

#[test]
fn a_track_while_the_process_restarts_is_dropped() {
    let mut vehicle = Vehicle::attached();
    vehicle.apply(Change::Disconnected(BindingId::new(1)));

    vehicle.send_track(1, "First Song");

    assert!(matches!(vehicle.link(&music()), Some(Link::Restarting(_))));
}

#[test]
fn a_track_while_the_app_is_attaching_is_dropped() {
    let mut vehicle = Vehicle::with_binding();
    vehicle.apply(connected(1));

    vehicle.send_track(1, "First Song");

    assert!(matches!(
        vehicle.link(&music()),
        Some(Link::Attaching { .. })
    ));
}

#[test]
fn an_attach_while_the_process_restarts_is_ignored() {
    let mut vehicle = Vehicle::attached();
    vehicle.apply(Change::Disconnected(BindingId::new(1)));

    vehicle.apply(attached(1, TrackOffer::Offered));

    assert!(matches!(
        vehicle.link(&music()),
        Some(Link::Restarting(binding)) if binding.as_i64() == 1
    ));
}

#[test]
fn a_dead_binding_is_bound_anew_and_its_late_track_is_dropped() {
    let mut vehicle = Vehicle::attached();

    vehicle.apply(Change::Died(BindingId::new(1)));
    assert_eq!(
        vehicle.binder.take(),
        [Call::Unbind(1), rebind(2, music(), 1)]
    );
    assert!(matches!(
        vehicle.link(&music()),
        Some(Link::Binding(binding)) if binding.as_i64() == 2
    ));

    vehicle.send_track(1, "First Song");
    vehicle.apply(connected(1));
    assert_eq!(vehicle.binder.take(), Vec::<Call>::new());
    assert!(matches!(
        vehicle.link(&music()),
        Some(Link::Binding(binding)) if binding.as_i64() == 2
    ));
}

#[test]
fn a_binding_that_dies_while_the_process_restarts_is_bound_anew() {
    let mut vehicle = Vehicle::attached();
    vehicle.apply(Change::Disconnected(BindingId::new(1)));

    vehicle.apply(Change::Died(BindingId::new(1)));

    assert_eq!(
        vehicle.binder.take(),
        [Call::Unbind(1), rebind(2, music(), 1)]
    );
}

#[test]
fn each_death_in_a_row_doubles_the_pause_before_the_rebind_up_to_a_minute() {
    let mut vehicle = Vehicle::with_binding();
    let mut pauses = Vec::new();

    for binding in 1..=8 {
        vehicle.apply(Change::Died(BindingId::new(binding)));
        pauses.extend(
            vehicle
                .binder
                .take()
                .into_iter()
                .filter_map(|call| match call {
                    Call::Bind(_, _, pause) => Some(pause.as_secs()),
                    _ => None,
                }),
        );
    }

    assert_eq!(pauses, [1, 2, 4, 8, 16, 32, 60, 60]);
}

#[test]
fn an_attach_ends_the_deaths_in_a_row() {
    let mut vehicle = Vehicle::with_binding();
    vehicle.apply(Change::Died(BindingId::new(1)));
    vehicle.apply(Change::Died(BindingId::new(2)));
    vehicle.apply(connected(3));
    vehicle.apply(attached(3, TrackOffer::Offered));
    let _pauses_checked_by_the_doubling_test = vehicle.binder.take();

    vehicle.apply(Change::Died(BindingId::new(3)));

    assert_eq!(
        vehicle.binder.take(),
        [Call::Unbind(3), rebind(4, music(), 1)]
    );
}

#[test]
fn an_app_that_cannot_be_hosted_is_unbound_and_refused() {
    let refusals = [
        (
            Change::Connected {
                binding: BindingId::new(1),
                version: Version::new(7),
            },
            Refusal::Version(Version::new(7)),
        ),
        (Change::NoBinder(BindingId::new(1)), Refusal::NoBinder),
        (Change::BindDenied(BindingId::new(1)), Refusal::BindDenied),
    ];
    for (change, refusal) in refusals {
        let mut vehicle = Vehicle::with_binding();

        vehicle.apply(change);

        assert_eq!(vehicle.binder.take(), [Call::Unbind(1)]);
        assert!(matches!(
            vehicle.link(&music()),
            Some(Link::Refused(refused)) if *refused == refusal
        ));
    }
}

#[test]
fn a_call_that_threw_is_returned_and_marks_the_app_refused() {
    let mut vehicle = Vehicle::with_binding();

    let failures = vehicle.apps.apply(Change::CallFailed {
        binding: BindingId::new(1),
        failure: CallFailure::Threw(Refused),
    });

    assert!(matches!(
        failures.as_slice(),
        [HostingError::Call { app, error: Refused }] if *app == music()
    ));
    assert_eq!(vehicle.binder.take(), [Call::Unbind(1)]);
    assert!(matches!(
        vehicle.link(&music()),
        Some(Link::Refused(Refusal::CallThrew))
    ));
}

#[test]
fn a_refused_app_remains_unbound_until_its_package_changes() {
    let mut vehicle = Vehicle::with_binding();
    vehicle.apply(Change::NoBinder(BindingId::new(1)));
    let _unbind_checked_by_the_refusal_test = vehicle.binder.take();

    vehicle.apply(Change::Died(BindingId::new(1)));
    vehicle.apply(Change::PackageChanged(radio().package().to_owned()));
    vehicle.apply(Change::Listed(vec![hosted(music())]));
    assert_eq!(vehicle.binder.take(), [Call::List]);

    vehicle.apply(Change::PackageChanged(music().package().to_owned()));
    vehicle.apply(Change::Listed(vec![hosted(music())]));
    assert_eq!(vehicle.binder.take(), [Call::List, bind(2, music())]);
}

#[test]
fn a_call_that_finds_the_process_gone_changes_nothing_until_the_disconnect() {
    let mut vehicle = Vehicle::with_binding();
    vehicle.apply(connected(1));
    let _attach_checked_by_the_connect_test = vehicle.binder.take();

    vehicle.apply(Change::CallFailed {
        binding: BindingId::new(1),
        failure: CallFailure::ProcessGone,
    });

    assert_eq!(vehicle.binder.take(), Vec::<Call>::new());
    assert!(matches!(
        vehicle.link(&music()),
        Some(Link::Attaching { .. })
    ));
}

#[test]
fn an_app_without_a_track_flow_remains_hosted() {
    let mut vehicle = Vehicle::with_binding();
    vehicle.apply(connected(1));

    vehicle.apply(attached(1, TrackOffer::NotOffered));
    vehicle.send_track(1, "First Song");

    assert_eq!(vehicle.binder.take(), [Call::Attach(1)]);
    assert!(matches!(
        vehicle.link(&music()),
        Some(Link::Attached {
            track: TrackFeed::NotOffered,
            ..
        })
    ));
}

#[test]
fn a_package_change_binds_a_new_app_and_unbinds_a_removed_one() {
    let mut vehicle = Vehicle::attached();

    vehicle.apply(Change::PackageChanged(radio().package().to_owned()));
    vehicle.apply(Change::Listed(vec![hosted(radio())]));

    assert_eq!(
        vehicle.binder.take(),
        [Call::List, Call::Unbind(1), bind(2, radio())]
    );
    assert!(vehicle.link(&music()).is_none());
    assert!(matches!(vehicle.link(&radio()), Some(Link::Binding(_))));
}

#[test]
fn a_package_change_does_not_unbind_a_hosted_app() {
    let mut vehicle = Vehicle::attached();

    vehicle.apply(Change::PackageChanged(music().package().to_owned()));
    vehicle.apply(Change::Listed(vec![hosted(music())]));

    assert_eq!(vehicle.binder.take(), [Call::List]);
    assert!(matches!(
        vehicle.link(&music()),
        Some(Link::Attached { .. })
    ));
}

#[test]
fn a_disconnected_vehicle_unbinds_every_binding_closes_the_binder_and_empties_the_record() {
    let mut vehicle = Vehicle::attached();
    vehicle.apply(Change::Listed(vec![hosted(music()), hosted(radio())]));
    vehicle.apply(Change::NoBinder(BindingId::new(2)));
    let _listing_checked_by_the_package_tests = vehicle.binder.take();

    assert!(vehicle.apps.vehicle_disconnected(VEHICLE).is_empty());

    assert_eq!(vehicle.binder.take(), [Call::Unbind(1), Call::Close]);
    assert_eq!(vehicle.apps.apps().count(), 0);
}

#[test]
fn a_disconnect_of_another_vehicle_changes_nothing() {
    let mut vehicle = Vehicle::attached();

    assert!(
        vehicle
            .apps
            .vehicle_disconnected(SessionId::new(2))
            .is_empty()
    );

    assert_eq!(vehicle.binder.take(), Vec::<Call>::new());
    assert!(vehicle.link(&music()).is_some());
}

#[test]
fn late_callbacks_after_the_vehicle_left_change_nothing() {
    let mut vehicle = Vehicle::attached();
    assert!(vehicle.apps.vehicle_disconnected(VEHICLE).is_empty());
    let _unbind_checked_by_the_disconnect_test = vehicle.binder.take();

    for change in [
        Change::PackageChanged(music().package().to_owned()),
        Change::Listed(vec![hosted(music())]),
        connected(1),
        Change::Died(BindingId::new(1)),
    ] {
        vehicle.apply(change);
    }
    vehicle.send_track(1, "First Song");

    assert_eq!(vehicle.binder.take(), Vec::<Call>::new());
    assert_eq!(vehicle.apps.apps().count(), 0);
    assert!(
        vehicle
            .tracks
            .replace(BindingId::new(1), track("Second Song"))
            .is_some()
    );
}

#[test]
fn bindings_of_an_earlier_vehicle_never_match_the_next_vehicle() {
    let mut vehicle = Vehicle::attached();
    assert!(vehicle.apps.vehicle_disconnected(VEHICLE).is_empty());
    let binder = FakeBinder::default();
    assert!(
        vehicle
            .apps
            .vehicle_connected(SessionId::new(2), binder.clone())
            .is_empty()
    );
    vehicle.apply(Change::Listed(vec![hosted(music())]));

    vehicle.apply(connected(1));

    assert_eq!(binder.take(), [Call::List, bind(2, music())]);
}

#[test]
fn a_vehicle_connected_while_another_is_recorded_releases_the_earlier_vehicle_first() {
    let mut vehicle = Vehicle::attached();
    let binder = FakeBinder::default();

    assert!(
        vehicle
            .apps
            .vehicle_connected(SessionId::new(2), binder.clone())
            .is_empty()
    );

    assert_eq!(vehicle.binder.take(), [Call::Unbind(1), Call::Close]);
    assert_eq!(binder.take(), [Call::List]);
    assert_eq!(vehicle.apps.apps().count(), 0);
}

#[test]
fn a_failed_bind_is_returned_and_marks_the_app_refused() {
    let mut vehicle = Vehicle::connect();
    vehicle.binder.refuse(|call| matches!(call, Call::Bind(..)));

    let failures = vehicle.apps.apply(Change::Listed(vec![hosted(music())]));

    assert!(matches!(
        failures.as_slice(),
        [HostingError::Bind { app, error: Refused }] if *app == music()
    ));
    assert!(matches!(
        vehicle.link(&music()),
        Some(Link::Refused(Refusal::BindFailed))
    ));
}

#[test]
fn a_failed_attach_unbinds_the_app() {
    let mut vehicle = Vehicle::with_binding();
    vehicle
        .binder
        .refuse(|call| matches!(call, Call::Attach(_)));

    let failures = vehicle.apps.apply(connected(1));

    assert!(matches!(failures.as_slice(), [HostingError::Attach { .. }]));
    assert_eq!(vehicle.binder.take(), [Call::Attach(1), Call::Unbind(1)]);
    assert!(matches!(
        vehicle.link(&music()),
        Some(Link::Refused(Refusal::AttachFailed))
    ));
}

#[test]
fn a_dead_binding_whose_unbind_failed_is_returned_and_bound_anew() {
    let mut vehicle = Vehicle::attached();
    vehicle.binder.refuse(|call| *call == Call::Unbind(1));

    let failures = vehicle.apps.apply(Change::Died(BindingId::new(1)));

    assert!(matches!(
        failures.as_slice(),
        [HostingError::Unbind { app, .. }] if *app == music()
    ));
    assert_eq!(
        vehicle.binder.take(),
        [Call::Unbind(1), rebind(2, music(), 1)]
    );
}

#[test]
fn every_binding_is_unbound_even_after_one_unbind_failed() {
    let mut vehicle = Vehicle::with_binding();
    vehicle.apply(Change::Listed(vec![hosted(music()), hosted(radio())]));
    let _listing_checked_by_the_package_tests = vehicle.binder.take();
    vehicle.binder.refuse(|call| *call == Call::Unbind(1));

    let failures = vehicle.apps.vehicle_disconnected(VEHICLE);

    assert!(matches!(
        failures.as_slice(),
        [HostingError::Unbind { app, .. }] if *app == music()
    ));
    assert_eq!(
        vehicle.binder.take(),
        [Call::Unbind(1), Call::Unbind(2), Call::Close]
    );
}

#[test]
fn a_failed_listing_is_returned() {
    let binder = FakeBinder::default();
    binder.refuse(|call| *call == Call::List);
    let mut apps = HostedApps::<FakeBinder>::new(contract());

    let failures = apps.vehicle_connected(VEHICLE, binder);

    assert!(matches!(failures.as_slice(), [HostingError::List(Refused)]));
}

#[test]
fn a_failed_close_is_returned() {
    let vehicle = Vehicle::attached();
    vehicle.binder.refuse(|call| *call == Call::Close);
    let mut apps = vehicle.apps;

    let failures = apps.vehicle_disconnected(VEHICLE);

    assert!(matches!(
        failures.as_slice(),
        [HostingError::Close(Refused)]
    ));
}
