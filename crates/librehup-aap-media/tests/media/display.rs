// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_aap_media::{
    CornerRadii, Insets, Rect, Theme, UiConfigRejection, VideoCommand, VideoEvent, VideoSink,
};
use librehup_aap_protocol::{Message, Outbox, Service};

use super::support::{
    OutputOffer, VideoConfigurationOffer, config, every_offer, focus, incoming, insets, int,
    joined, message_field, offer, output, uint, update, video,
};

fn corner_radii() -> Vec<u8> {
    joined(&[&uint(1, 24), &uint(2, 0), &uint(3, 0), &uint(4, 0)])
}

fn cutout(left: u32) -> Vec<u8> {
    message_field(1, &insets(0, 200, left, left + 200))
}

fn native_element(top: u32) -> Vec<u8> {
    joined(&[
        &message_field(1, &insets(top, top + 50, 0, 300)),
        &int(2, 1),
    ])
}

fn blended(native: &[u8]) -> Vec<u8> {
    joined(&[
        &message_field(1, &corner_radii()),
        &message_field(2, native),
    ])
}

fn initial_ui(theme: i32) -> Vec<u8> {
    joined(&[
        &message_field(1, &insets(10, 20, 30, 40)),
        &message_field(2, &insets(0, 80, 100, 0)),
        &message_field(3, &insets(1, 2, 3, 4)),
        &int(4, theme),
        &message_field(7, &cutout(1500)),
        &message_field(8, &blended(&native_element(900))),
    ])
}

fn selected(theme: i32) -> VideoSink {
    let configuration = VideoConfigurationOffer {
        resolution: 3,
        ui: Some(initial_ui(theme)),
        pixel_aspect_ratio_e4: Some(9_600),
        ..VideoConfigurationOffer::new(3)
    };
    let offered = OutputOffer {
        display_id: Some(5),
        ..OutputOffer::video(video(&configuration))
    };
    let offers = [offer(3, &output(&offered))];
    match VideoSink::select(&offers, &every_offer()) {
        Ok((_, sink)) => sink,
        Err(error) => panic!("test offer must select video: {error}"),
    }
}

fn started(theme: i32) -> VideoSink {
    let mut sink = selected(theme);
    let mut out = Outbox::new(sink.channel());
    assert!(sink.opened(Duration::ZERO, &mut out).is_ok());
    assert!(
        sink.receive(
            &incoming(sink.channel(), 0x8003, config(2, Some(4), &[0])),
            Duration::ZERO,
            &mut out,
        )
        .is_ok()
    );
    assert!(
        sink.receive(
            &incoming(sink.channel(), 0x8008, focus(1)),
            Duration::ZERO,
            &mut out,
        )
        .is_ok()
    );
    sink
}

fn receive(sink: &mut VideoSink, id: u16, body: Vec<u8>) -> (Vec<Message>, Vec<VideoEvent>) {
    let mut out = Outbox::new(sink.channel());
    assert!(
        sink.receive(
            &incoming(sink.channel(), id, body),
            Duration::ZERO,
            &mut out
        )
        .is_ok()
    );
    out.into_parts()
}

fn frame(sink: &mut VideoSink) -> Vec<Message> {
    let mut out = Outbox::new(sink.channel());
    assert!(
        sink.command(
            VideoCommand::Frame {
                timestamp: Duration::ZERO,
                bytes: vec![1],
            },
            Duration::ZERO,
            &mut out,
        )
        .is_ok()
    );
    out.into_parts().0
}

#[test]
fn display_reports_geometry_and_typed_ui_values() {
    let sink = started(2);
    let Some(display) = sink.display() else {
        panic!("configured display is missing");
    };
    assert_eq!(display.display_id, 5);
    assert_eq!(display.frame.width, 1920);
    assert_eq!(display.frame.height, 1080);
    assert_eq!(display.frames_per_second.get(), 30);
    assert_eq!(
        display.shown,
        Rect {
            left: 30,
            top: 10,
            right: 1880,
            bottom: 1060,
        }
    );
    assert_eq!(
        display.content,
        Rect {
            left: 130,
            top: 10,
            right: 1880,
            bottom: 980,
        }
    );
    assert_eq!(display.pixel_aspect_ratio.scaled_by_ten_thousand(), 9_600);
    assert_eq!(
        display.stable_insets,
        Some(Insets {
            top: 1,
            bottom: 2,
            left: 3,
            right: 4
        })
    );
    assert_eq!(display.theme, Some(Theme::Dark));
    assert_eq!(
        display.cutout,
        Some(Rect {
            left: 1500,
            top: 0,
            right: 1700,
            bottom: 200
        })
    );
    assert_eq!(
        display.corner_radii,
        Some(CornerRadii {
            top_left: 24,
            top_right: 0,
            bottom_left: 0,
            bottom_right: 0
        })
    );
    assert_eq!(display.receiver_elements.len(), 1);
}

#[test]
fn symmetric_margins_center_the_shown_area_with_the_remainder_on_top() {
    let configuration = VideoConfigurationOffer {
        resolution: 3,
        margin_width: 559,
        margin_height: 385,
        ..VideoConfigurationOffer::new(3)
    };
    let offered = OutputOffer::video(video(&configuration));
    let offers = [offer(3, &output(&offered))];
    let Ok((_, mut sink)) = VideoSink::select(&offers, &every_offer()) else {
        panic!("test offer must select video");
    };
    let mut out = Outbox::new(sink.channel());
    assert!(sink.opened(Duration::ZERO, &mut out).is_ok());
    assert!(
        sink.receive(
            &incoming(sink.channel(), 0x8003, config(2, Some(1), &[0])),
            Duration::ZERO,
            &mut out,
        )
        .is_ok()
    );
    assert_eq!(
        sink.display().map(|display| display.shown),
        Some(Rect {
            left: 279,
            top: 193,
            right: 1640,
            bottom: 888,
        })
    );
    assert_eq!(
        sink.display()
            .map(|display| display.pixel_aspect_ratio.scaled_by_ten_thousand()),
        Some(10_000)
    );
}

#[test]
fn unknown_theme_is_explicit() {
    let sink = started(9);
    assert_eq!(
        sink.display().map(|display| display.theme),
        Some(Some(Theme::Unknown(9)))
    );
}

#[test]
fn updates_merge_and_each_is_answered_after_the_next_video_frame() {
    let mut sink = started(2);
    let first = joined(&[
        &message_field(1, &uint(3, 40)),
        &message_field(3, &uint(1, 30)),
    ]);
    let second = joined(&[
        &message_field(7, &cutout(1200)),
        &message_field(8, &message_field(2, &native_element(700))),
    ]);
    let _first = receive(&mut sink, 0x8009, update(Some(&first)));
    let _second = receive(&mut sink, 0x8009, update(Some(&second)));

    let merged = joined(&[
        &message_field(1, &insets(10, 20, 40, 40)),
        &message_field(2, &insets(0, 80, 100, 0)),
        &message_field(3, &insets(30, 2, 3, 4)),
        &int(4, 2),
        &message_field(7, &cutout(1200)),
        &message_field(8, &blended(&native_element(700))),
    ]);
    let messages = frame(&mut sink);
    assert_eq!(messages.len(), 3);
    assert_eq!(messages[0].id(), 0);
    assert_eq!(messages[1].id(), 0x800a);
    assert_eq!(messages[2].id(), 0x800a);
    assert_eq!(messages[1].body(), update(Some(&merged)));
    assert_eq!(messages[2].body(), update(Some(&merged)));
    assert_eq!(sink.display().map(|display| display.margins.left), Some(40));
    assert_eq!(
        sink.display()
            .and_then(|display| display.stable_insets)
            .map(|v| v.top),
        Some(30)
    );
}

#[test]
fn codec_configuration_does_not_answer_a_ui_update() {
    let mut sink = started(2);
    let update_body = message_field(3, &uint(1, 30));
    let _updated = receive(&mut sink, 0x8009, update(Some(&update_body)));
    let mut out = Outbox::new(sink.channel());
    assert!(
        sink.command(
            VideoCommand::CodecConfiguration { bytes: vec![1] },
            Duration::ZERO,
            &mut out,
        )
        .is_ok()
    );
    let (messages, _) = out.into_parts();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].id(), 1);
}

#[test]
fn rejected_updates_keep_the_display_and_get_no_reply() {
    for (body, reason) in [
        (Vec::new(), UiConfigRejection::MissingUiConfig),
        (update(Some(&int(4, 1))), UiConfigRejection::ThemeChange),
        (
            update(Some(&message_field(1, &insets(5000, 5000, 5000, 5000)))),
            UiConfigRejection::OutsideFrame,
        ),
        (vec![0xff], UiConfigRejection::Undecodable),
    ] {
        let mut sink = started(2);
        let before = sink.display().cloned();
        let (messages, events) = receive(&mut sink, 0x8009, body);
        assert_eq!(messages, []);
        assert_eq!(events, [VideoEvent::UiConfigUpdateRejected(reason)]);
        assert_eq!(sink.display(), before.as_ref());
        assert_eq!(frame(&mut sink).len(), 1);
    }
}

#[test]
fn update_before_configuration_is_rejected() {
    let mut sink = selected(2);
    let mut out = Outbox::new(sink.channel());
    assert!(sink.opened(Duration::ZERO, &mut out).is_ok());
    let (messages, events) = receive(&mut sink, 0x8009, update(Some(&Vec::new())));
    assert_eq!(messages, []);
    assert_eq!(
        events,
        [VideoEvent::UiConfigUpdateRejected(
            UiConfigRejection::BeforeVideoConfiguration
        )]
    );
}

#[test]
fn an_unchanged_theme_is_merged_and_acknowledged() {
    let mut sink = started(2);
    let (messages, events) = receive(&mut sink, 0x8009, update(Some(&int(4, 2))));
    assert_eq!(messages, []);
    assert!(matches!(events.as_slice(), [VideoEvent::DisplayChanged(_)]));

    let messages = frame(&mut sink);
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[1].id(), 0x800a);
}
