// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use librehup_permissions::Grant;

use crate::model::{
    AnswerError, Permission, PermissionResponse, PromptAnswer, Rationale, RequestId, StoredRefusal,
};
use crate::no_longer_asked::{grants_without_prompt, no_longer_asked_after};
use crate::tracker::{Pending, TrackError, Tracker};

type Answers = Receiver<Result<PermissionResponse, AnswerError>>;

fn permissions() -> BTreeSet<Permission> {
    BTreeSet::from([Permission::PostNotifications, Permission::BluetoothConnect])
}

fn shown_on(host: u8, expected: BTreeSet<Permission>) -> (Pending<u8>, Answers) {
    let (answers, receive) = channel();
    let pending = Pending {
        host,
        expected,
        rationale_before: BTreeSet::new(),
        no_longer_asked: BTreeSet::new(),
        answers: Some(answers),
    };
    (pending, receive)
}

fn tracked(tracker: &mut Tracker<u8>, pending: Pending<u8>) -> Result<RequestId, TrackError> {
    tracker.insert(pending).map(|(id, _)| id)
}

#[test]
fn an_empty_request_is_rejected_before_an_identifier_is_used() {
    let (pending, _receive) = shown_on(0, BTreeSet::new());
    let mut tracker = Tracker::default();

    assert_eq!(
        tracked(&mut tracker, pending),
        Err(TrackError::EmptyRequest)
    );
    assert_eq!(tracker.next, RequestId::new(0));
}

#[test]
fn identifiers_wrap_without_reusing_a_pending_request() {
    let mut tracker = Tracker {
        next: RequestId::new(u16::MAX),
        ..Tracker::default()
    };
    let (first, _first_receive) = shown_on(0, permissions());
    let (second, _second_receive) = shown_on(0, permissions());
    let (third, _third_receive) = shown_on(0, permissions());

    assert_eq!(tracked(&mut tracker, first), Ok(RequestId::new(u16::MAX)));
    assert_eq!(tracked(&mut tracker, second), Ok(RequestId::new(0)));
    assert_eq!(tracked(&mut tracker, third), Ok(RequestId::new(1)));
}

#[test]
fn an_aosp_answer_becomes_typed_grants_for_its_request() {
    let response = PermissionResponse::new(
        RequestId::new(7),
        permissions(),
        vec![
            (Permission::PostNotifications, Grant::Granted),
            (Permission::BluetoothConnect, Grant::Denied),
        ],
    );

    let response = match response {
        Ok(response) => response,
        Err(error) => panic!("valid answer was rejected: {error}"),
    };
    assert_eq!(response.request_id(), RequestId::new(7));
    assert_eq!(
        response.answers(),
        &BTreeMap::from([
            (Permission::PostNotifications, Grant::Granted),
            (Permission::BluetoothConnect, Grant::Denied),
        ])
    );
}

#[test]
fn invalid_typed_answers_have_specific_failures() {
    let id = RequestId::new(3);
    let cases = [
        (
            vec![
                (Permission::PostNotifications, Grant::Granted),
                (Permission::PostNotifications, Grant::Denied),
            ],
            AnswerError::DuplicatePermission(Permission::PostNotifications),
        ),
        (
            vec![(Permission::NearbyWifiDevices, Grant::Denied)],
            AnswerError::PermissionsChanged {
                expected: permissions(),
                answered: BTreeSet::from([Permission::NearbyWifiDevices]),
            },
        ),
    ];

    for (answers, expected) in cases {
        assert_eq!(
            PermissionResponse::new(id, permissions(), answers),
            Err(expected)
        );
    }
}

#[test]
fn removing_a_pending_request_hands_its_answer_to_the_waiting_channel() {
    let (pending, receive) = shown_on(0, permissions());
    let mut tracker = Tracker::default();
    let id = match tracked(&mut tracker, pending) {
        Ok(id) => id,
        Err(error) => panic!("request was not tracked: {error:?}"),
    };
    let Some(pending) = tracker.remove(id) else {
        panic!("request was not pending")
    };
    let response = PermissionResponse::new(
        id,
        pending.expected.clone(),
        vec![
            (Permission::PostNotifications, Grant::Granted),
            (Permission::BluetoothConnect, Grant::Granted),
        ],
    );

    pending.answer(response.clone());

    assert_eq!(receive.recv().ok(), Some(response));
}

#[test]
fn a_lost_host_fails_only_the_requests_shown_on_it() {
    let (first, first_receive) = shown_on(1, permissions());
    let (second, second_receive) = shown_on(1, permissions());
    let (other, other_receive) = shown_on(2, permissions());
    let mut tracker = Tracker::default();
    for pending in [first, second, other] {
        assert!(tracked(&mut tracker, pending).is_ok());
    }

    let failed = tracker.fail_shown_on(&AnswerError::HostLost, |host| {
        Ok::<_, Infallible>(*host == 1)
    });

    assert_eq!(failed, Ok(()));
    assert_eq!(first_receive.recv(), Ok(Err(AnswerError::HostLost)));
    assert_eq!(second_receive.recv(), Ok(Err(AnswerError::HostLost)));
    assert!(other_receive.try_recv().is_err());
    assert_eq!(tracker.pending.len(), 1);
}

#[test]
fn forgetting_a_request_ends_its_channel_without_an_answer() {
    let (pending, receive) = shown_on(0, permissions());
    let mut tracker = Tracker::default();
    let Ok(id) = tracked(&mut tracker, pending) else {
        panic!("the request is tracked");
    };

    tracker.forget(id);

    assert_eq!(receive.try_recv(), Err(TryRecvError::Disconnected));
    assert!(tracker.pending.is_empty());
}

const REFUSED_WITHOUT_RATIONALE: PromptAnswer = PromptAnswer::Refused {
    rationale_after: Rationale::Hidden,
};
const REFUSED_WITH_RATIONALE: PromptAnswer = PromptAnswer::Refused {
    rationale_after: Rationale::Shown,
};

#[test]
fn a_dismissed_first_prompt_is_an_ordinary_denial() {
    assert_eq!(
        REFUSED_WITHOUT_RATIONALE.grant(Rationale::Hidden, StoredRefusal::Unknown),
        Grant::Denied
    );
}

#[test]
fn a_denial_after_the_rationale_stopped_means_the_system_no_longer_asks() {
    assert_eq!(
        REFUSED_WITHOUT_RATIONALE.grant(Rationale::Shown, StoredRefusal::Unknown),
        Grant::DeniedNoLongerAsked
    );
}

#[test]
fn a_denial_without_a_prompt_stays_final_once_stored() {
    assert_eq!(
        REFUSED_WITHOUT_RATIONALE.grant(Rationale::Hidden, StoredRefusal::NoLongerAsked),
        Grant::DeniedNoLongerAsked
    );
}

#[test]
fn a_rationale_after_the_denial_means_the_system_asks_again() {
    for before in [Rationale::Hidden, Rationale::Shown] {
        for stored in [StoredRefusal::Unknown, StoredRefusal::NoLongerAsked] {
            assert_eq!(REFUSED_WITH_RATIONALE.grant(before, stored), Grant::Denied);
        }
    }
}

#[test]
fn a_grant_is_granted_whatever_the_rationale() {
    assert_eq!(
        PromptAnswer::Allowed.grant(Rationale::Shown, StoredRefusal::NoLongerAsked),
        Grant::Granted
    );
}

#[test]
fn a_request_answers_with_the_rationale_and_the_refusals_known_before_it() {
    let (mut pending, _receive) = shown_on(0, permissions());
    pending.rationale_before = BTreeSet::from([Permission::PostNotifications]);
    pending.no_longer_asked = BTreeSet::from([Permission::BluetoothConnect]);

    assert_eq!(
        pending.grant(Permission::PostNotifications, REFUSED_WITHOUT_RATIONALE),
        Grant::DeniedNoLongerAsked
    );
    assert_eq!(
        pending.grant(Permission::BluetoothConnect, REFUSED_WITHOUT_RATIONALE),
        Grant::DeniedNoLongerAsked
    );
    assert_eq!(
        pending.grant(Permission::NearbyWifiDevices, REFUSED_WITHOUT_RATIONALE),
        Grant::Denied
    );
}

#[test]
fn the_stored_permissions_follow_the_last_answers() {
    let earlier = BTreeSet::from([Permission::RecordAudio, Permission::BluetoothConnect]);
    let grants = BTreeMap::from([
        (Permission::RecordAudio, Grant::Granted),
        (Permission::PostNotifications, Grant::DeniedNoLongerAsked),
        (Permission::NearbyWifiDevices, Grant::Denied),
    ]);

    assert_eq!(
        no_longer_asked_after(&earlier, &grants),
        BTreeSet::from([Permission::BluetoothConnect, Permission::PostNotifications])
    );
}

#[test]
fn a_read_without_a_prompt_keeps_only_the_refusals_still_in_force() {
    let permissions = BTreeSet::from(Permission::NEARBY_DEVICES);
    let granted = BTreeSet::from([Permission::BluetoothConnect]);
    let stored = BTreeSet::from([Permission::BluetoothConnect, Permission::NearbyWifiDevices]);

    let grants = grants_without_prompt(&permissions, &granted, &stored);

    assert_eq!(
        grants,
        BTreeMap::from([
            (Permission::BluetoothConnect, Grant::Granted),
            (Permission::NearbyWifiDevices, Grant::DeniedNoLongerAsked),
        ])
    );
    assert_eq!(
        no_longer_asked_after(&stored, &grants),
        BTreeSet::from([Permission::NearbyWifiDevices])
    );
    assert_eq!(
        grants_without_prompt(&permissions, &BTreeSet::new(), &BTreeSet::new()),
        BTreeMap::from([
            (Permission::BluetoothConnect, Grant::Denied),
            (Permission::NearbyWifiDevices, Grant::Denied),
        ])
    );
}
