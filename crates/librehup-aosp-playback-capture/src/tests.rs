// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_hosted_audio::{
    StreamId, VehicleAudioChannel, VehicleChannels, VehicleEncoding, VehicleFormat,
};

use librehup_aosp_permissions::Abilities;

use crate::{
    AnsweredScreen, AskId, AudioPath, CaptureAction, CaptureFlow, ConsentAnswer, ConsentFollowUp,
    ConsentRefusal, DirectOutputsApi, OpenedScreen,
};

const MEDIA: VehicleAudioChannel = VehicleAudioChannel::Media;
const GUIDANCE: VehicleAudioChannel = VehicleAudioChannel::Guidance;
const SYSTEM: VehicleAudioChannel = VehicleAudioChannel::System;
const FIRST: u8 = 1;
const SECOND: u8 = 2;

fn vehicle() -> VehicleFormat {
    VehicleFormat::new(48_000, VehicleEncoding::Pcm16, VehicleChannels::Stereo)
        .unwrap_or_else(|_| panic!("the vehicle plays 48 kHz"))
}

fn offered_to(session: u8) -> CaptureFlow<u8> {
    let mut flow = CaptureFlow::default();
    assert_eq!(
        flow.vehicle_channel_ready(session, MEDIA, vehicle(), AudioPath::NeedsCapture),
        [CaptureAction::ShowOffer]
    );
    flow
}

fn reroute(flow: &mut CaptureFlow<u8>, channels: &[VehicleAudioChannel]) {
    for channel in channels {
        assert_eq!(
            flow.vehicle_channel_ready(FIRST, *channel, vehicle(), AudioPath::Routed),
            [CaptureAction::Reroute(*channel)]
        );
    }
}

fn asked(flow: &mut CaptureFlow<u8>) -> AskId {
    let OpenedScreen::Ask(ask) = flow.consent_opened() else {
        panic!("the opened screen asks for the consent");
    };
    ask
}

fn asking_in(session: u8) -> (CaptureFlow<u8>, AskId) {
    let mut flow = offered_to(session);
    let ask = asked(&mut flow);
    (flow, ask)
}

fn starting_in(session: u8) -> CaptureFlow<u8> {
    let (mut flow, ask) = asking_in(session);
    assert_eq!(
        flow.consent_answered(ask, ConsentAnswer::Given),
        ConsentFollowUp {
            screen: AnsweredScreen::Close,
            actions: vec![CaptureAction::StartCapture],
        }
    );
    flow
}

fn capturing(stream: StreamId) -> CaptureFlow<u8> {
    let mut flow = starting_in(FIRST);
    assert_eq!(flow.capture_started(stream), [CaptureAction::RemoveOffer]);
    flow
}

#[test]
fn a_launch_without_an_offer_removes_an_offer_left_by_an_earlier_process() {
    let flow = CaptureFlow::<u8>::default();

    assert_eq!(flow.launched(), [CaptureAction::RemoveOffer]);
}

#[test]
fn a_launch_while_an_offer_is_shown_keeps_it() {
    let flow = offered_to(FIRST);

    assert_eq!(flow.launched(), []);
}

#[test]
fn a_session_whose_audio_is_routed_reroutes_the_media_and_gets_no_offer() {
    let mut flow = CaptureFlow::default();

    assert_eq!(
        flow.vehicle_channel_ready(FIRST, MEDIA, vehicle(), AudioPath::Routed),
        [CaptureAction::Reroute(MEDIA)]
    );
    assert_eq!(
        flow.consent_opened(),
        OpenedScreen::Close(vec![CaptureAction::RemoveOffer])
    );
}

#[test]
fn each_ready_channel_of_the_vehicle_gets_its_own_reroute_once() {
    let mut flow = CaptureFlow::default();
    for channel in [MEDIA, GUIDANCE, SYSTEM] {
        assert_eq!(
            flow.vehicle_channel_ready(FIRST, channel, vehicle(), AudioPath::Routed),
            [CaptureAction::Reroute(channel)]
        );
    }

    assert_eq!(
        flow.vehicle_channel_ready(FIRST, GUIDANCE, vehicle(), AudioPath::Routed),
        []
    );
}

#[test]
fn the_end_of_a_channel_stops_only_its_reroute() {
    let mut flow = CaptureFlow::default();
    reroute(&mut flow, &[MEDIA, GUIDANCE]);

    assert_eq!(
        flow.vehicle_channel_ended(FIRST, GUIDANCE),
        [CaptureAction::StopReroute(GUIDANCE)]
    );
    assert_eq!(flow.vehicle_channel_ended(FIRST, GUIDANCE), []);
    assert_eq!(
        flow.vehicle_ended(FIRST),
        [CaptureAction::StopReroute(MEDIA)]
    );
}

#[test]
fn a_reroute_that_ended_on_its_own_starts_again_once_its_channel_is_ready_again() {
    let mut flow = CaptureFlow::default();
    reroute(&mut flow, &[SYSTEM]);

    flow.diversion_ended(SYSTEM);

    assert_eq!(
        flow.vehicle_channel_ready(FIRST, SYSTEM, vehicle(), AudioPath::Routed),
        [CaptureAction::Reroute(SYSTEM)]
    );
}

#[test]
fn the_end_of_the_vehicle_stops_every_reroute() {
    let mut flow = CaptureFlow::default();
    reroute(&mut flow, &[MEDIA, GUIDANCE, SYSTEM]);

    assert_eq!(
        flow.vehicle_ended(FIRST),
        [
            CaptureAction::StopReroute(MEDIA),
            CaptureAction::StopReroute(GUIDANCE),
            CaptureAction::StopReroute(SYSTEM)
        ]
    );
}

#[test]
fn the_plain_capture_is_offered_only_for_the_media_channel() {
    let mut flow = CaptureFlow::default();

    assert_eq!(
        flow.vehicle_channel_ready(FIRST, GUIDANCE, vehicle(), AudioPath::NeedsCapture),
        []
    );
    assert_eq!(
        flow.vehicle_channel_ready(FIRST, MEDIA, vehicle(), AudioPath::NeedsCapture),
        [CaptureAction::ShowOffer]
    );
    assert_eq!(flow.vehicle_channel_ended(FIRST, SYSTEM), []);
    assert_eq!(
        flow.vehicle_channel_ended(FIRST, MEDIA),
        [CaptureAction::RemoveOffer]
    );
}

#[test]
fn direct_outputs_register_again_in_the_new_format_of_their_channel() {
    let mut flow = CaptureFlow::default();
    assert_eq!(
        flow.vehicle_channel_ready(FIRST, GUIDANCE, vehicle(), AudioPath::DirectOutputs),
        [CaptureAction::UseDirectOutputs {
            channel: GUIDANCE,
            vehicle: vehicle()
        }]
    );

    assert_eq!(
        flow.vehicle_channel_ready(FIRST, GUIDANCE, vehicle(), AudioPath::DirectOutputs),
        [CaptureAction::UseDirectOutputs {
            channel: GUIDANCE,
            vehicle: vehicle()
        }]
    );
}

#[test]
fn audio_that_librehup_may_route_goes_through_direct_outputs_where_the_system_offers_them() {
    let routing = Abilities {
        audio_routing: true,
        hosted_display: false,
    };
    assert_eq!(
        AudioPath::choose(routing, || Ok::<_, ProbeFailed>(DirectOutputsApi::Offered)),
        Ok(AudioPath::DirectOutputs)
    );
    assert_eq!(
        AudioPath::choose(routing, || Ok::<_, ProbeFailed>(DirectOutputsApi::Missing)),
        Ok(AudioPath::Routed)
    );
    assert_eq!(
        AudioPath::choose(routing, || Err(ProbeFailed)),
        Err(ProbeFailed)
    );
}

#[test]
fn audio_that_librehup_may_not_route_needs_the_capture_whatever_the_probe_would_say() {
    let capturing = Abilities {
        audio_routing: false,
        hosted_display: false,
    };
    assert_eq!(
        AudioPath::choose(capturing, || Err(ProbeFailed)),
        Ok(AudioPath::NeedsCapture)
    );
}

#[derive(Debug, Eq, PartialEq)]
struct ProbeFailed;

#[test]
fn a_session_with_direct_outputs_uses_them_in_its_vehicle_format_and_gets_no_offer() {
    let mut flow = CaptureFlow::default();

    assert_eq!(
        flow.vehicle_channel_ready(FIRST, MEDIA, vehicle(), AudioPath::DirectOutputs),
        [CaptureAction::UseDirectOutputs {
            channel: MEDIA,
            vehicle: vehicle()
        }]
    );
    assert_eq!(
        flow.consent_opened(),
        OpenedScreen::Close(vec![CaptureAction::RemoveOffer])
    );
}

#[test]
fn the_end_of_the_vehicle_media_stops_the_direct_outputs() {
    let mut flow = CaptureFlow::default();
    assert_eq!(
        flow.vehicle_channel_ready(FIRST, MEDIA, vehicle(), AudioPath::DirectOutputs),
        [CaptureAction::UseDirectOutputs {
            channel: MEDIA,
            vehicle: vehicle()
        }]
    );

    assert_eq!(
        flow.vehicle_ended(FIRST),
        [CaptureAction::StopDirectOutputs(MEDIA)]
    );
}

#[test]
fn a_new_session_moves_the_direct_outputs_to_its_vehicle() {
    let mut flow = CaptureFlow::default();
    assert_eq!(
        flow.vehicle_channel_ready(FIRST, MEDIA, vehicle(), AudioPath::DirectOutputs),
        [CaptureAction::UseDirectOutputs {
            channel: MEDIA,
            vehicle: vehicle()
        }]
    );

    assert_eq!(
        flow.vehicle_channel_ready(SECOND, MEDIA, vehicle(), AudioPath::DirectOutputs),
        [
            CaptureAction::StopDirectOutputs(MEDIA),
            CaptureAction::UseDirectOutputs {
                channel: MEDIA,
                vehicle: vehicle()
            }
        ]
    );
}

#[test]
fn a_new_session_ends_the_offer_of_the_earlier_one() {
    let mut flow = offered_to(FIRST);

    assert_eq!(
        flow.vehicle_channel_ready(SECOND, MEDIA, vehicle(), AudioPath::NeedsCapture),
        [CaptureAction::RemoveOffer, CaptureAction::ShowOffer]
    );
}

#[test]
fn a_screen_opened_without_an_offer_is_closed_and_removes_the_offer() {
    let mut flow = CaptureFlow::<u8>::default();

    assert_eq!(
        flow.consent_opened(),
        OpenedScreen::Close(vec![CaptureAction::RemoveOffer])
    );
}

#[test]
fn a_screen_opened_while_a_consent_is_asked_is_closed() {
    let (mut flow, _ask) = asking_in(FIRST);

    assert_eq!(flow.consent_opened(), OpenedScreen::Close(Vec::new()));
}

#[test]
fn a_screen_opened_while_the_capture_runs_is_closed() {
    let mut flow = capturing(StreamId::new(3));

    assert_eq!(flow.consent_opened(), OpenedScreen::Close(Vec::new()));
}

#[test]
fn an_answer_to_an_earlier_ask_of_the_same_session_starts_nothing() {
    let (mut flow, earlier) = asking_in(FIRST);
    assert_eq!(
        flow.vehicle_ended(FIRST),
        [CaptureAction::RemoveOffer, CaptureAction::CloseAskedScreen]
    );
    assert_eq!(
        flow.vehicle_channel_ready(FIRST, MEDIA, vehicle(), AudioPath::NeedsCapture),
        [CaptureAction::ShowOffer]
    );
    let current = asked(&mut flow);

    assert_eq!(
        flow.consent_answered(earlier, ConsentAnswer::Given),
        ConsentFollowUp {
            screen: AnsweredScreen::Close,
            actions: Vec::new(),
        }
    );
    assert_eq!(
        flow.consent_answered(current, ConsentAnswer::Given).actions,
        [CaptureAction::StartCapture]
    );
}

#[test]
fn a_microphone_the_phone_no_longer_asks_for_opens_the_app_settings() {
    let (mut flow, ask) = asking_in(FIRST);

    assert_eq!(
        flow.consent_answered(
            ask,
            ConsentAnswer::Refused(ConsentRefusal::MicrophoneNoLongerAsked)
        ),
        ConsentFollowUp {
            screen: AnsweredScreen::OpenAppSettings,
            actions: vec![CaptureAction::ShowOffer],
        }
    );
}

#[test]
fn any_other_refusal_closes_the_screen_and_offers_again() {
    for refusal in [
        ConsentRefusal::MicrophoneDenied,
        ConsentRefusal::ProjectionDeclined,
        ConsentRefusal::ScreenClosed,
    ] {
        let (mut flow, ask) = asking_in(FIRST);

        assert_eq!(
            flow.consent_answered(ask, ConsentAnswer::Refused(refusal)),
            ConsentFollowUp {
                screen: AnsweredScreen::Close,
                actions: vec![CaptureAction::ShowOffer],
            },
            "{refusal:?}"
        );
        assert!(matches!(flow.consent_opened(), OpenedScreen::Ask(_)));
    }
}

#[test]
fn a_failed_consent_lets_the_next_screen_ask() {
    let (mut flow, ask) = asking_in(FIRST);

    flow.consent_failed(ask);

    assert!(matches!(flow.consent_opened(), OpenedScreen::Ask(_)));
}

#[test]
fn a_failure_of_an_earlier_ask_leaves_the_current_one_asking() {
    let (mut flow, earlier) = asking_in(FIRST);
    flow.consent_failed(earlier);
    let current = asked(&mut flow);

    flow.consent_failed(earlier);

    assert_eq!(
        flow.consent_answered(current, ConsentAnswer::Given).actions,
        [CaptureAction::StartCapture]
    );
}

#[test]
fn a_start_that_fails_before_opening_the_stream_offers_again() {
    let mut flow = starting_in(FIRST);

    assert_eq!(flow.capture_start_failed(None), [CaptureAction::ShowOffer]);
}

#[test]
fn a_start_that_fails_after_opening_the_stream_closes_it_and_offers_again() {
    let mut flow = starting_in(FIRST);

    assert_eq!(
        flow.capture_start_failed(Some(StreamId::new(4))),
        [
            CaptureAction::StopCapture(StreamId::new(4)),
            CaptureAction::ShowOffer,
        ]
    );
    assert!(matches!(flow.consent_opened(), OpenedScreen::Ask(_)));
}

#[test]
fn an_end_of_the_running_capture_stops_it_and_offers_again() {
    let mut flow = capturing(StreamId::new(4));

    assert_eq!(
        flow.capture_ended(StreamId::new(4)),
        [
            CaptureAction::StopCapture(StreamId::new(4)),
            CaptureAction::ShowOffer,
        ]
    );
}

#[test]
fn an_end_of_another_stream_leaves_the_running_capture() {
    let mut flow = capturing(StreamId::new(4));

    assert_eq!(flow.capture_ended(StreamId::new(9)), []);
    assert_eq!(
        flow.vehicle_ended(FIRST),
        [CaptureAction::StopCapture(StreamId::new(4))]
    );
}

#[test]
fn an_end_of_a_capture_already_stopped_does_nothing() {
    let mut flow = capturing(StreamId::new(5));
    assert_eq!(
        flow.vehicle_ended(FIRST),
        [CaptureAction::StopCapture(StreamId::new(5))]
    );

    assert_eq!(flow.capture_ended(StreamId::new(5)), []);
}

#[test]
fn the_end_of_the_vehicle_media_of_another_session_changes_nothing() {
    let mut flow = capturing(StreamId::new(6));

    assert_eq!(flow.vehicle_ended(SECOND), []);
}

#[test]
fn a_capture_that_starts_after_the_vehicle_media_ended_is_stopped() {
    let mut flow = starting_in(FIRST);
    assert_eq!(flow.vehicle_ended(FIRST), [CaptureAction::RemoveOffer]);

    assert_eq!(
        flow.capture_started(StreamId::new(7)),
        [CaptureAction::StopCapture(StreamId::new(7))]
    );
}
