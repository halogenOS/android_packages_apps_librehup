// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_input::Input;
use librehup_aap_protocol::{ChannelId, Offer};

use super::support::{channel_record, input_source};

fn offer(channel: u32, record: Vec<u8>) -> Offer {
    Offer {
        channel: ChannelId::advertised(channel).unwrap_or_else(|| panic!("invalid test channel")),
        record,
    }
}

#[test]
fn the_first_touchscreen_on_the_selected_display_wins() {
    let offers = [
        offer(2, channel_record(&input_source(&[], Some(1), 1, 0))),
        offer(3, channel_record(&input_source(&[], Some(0), 0, 1))),
        offer(4, channel_record(&input_source(&[3, 4], Some(0), 1, 0))),
        offer(5, channel_record(&input_source(&[84], Some(0), 1, 0))),
    ];
    let (channel, _input) =
        Input::select(&offers, 0).unwrap_or_else(|| panic!("failed to select touchscreen"));
    assert_eq!(channel.number(), 4);
}

#[test]
fn a_missing_display_id_belongs_to_the_default_display() {
    let offers = [offer(9, channel_record(&input_source(&[], None, 1, 0)))];
    assert!(Input::select(&offers, 0).is_some());
    assert!(Input::select(&offers, 1).is_none());
}

#[test]
fn malformed_and_touchpad_only_offers_are_skipped() {
    let offers = [
        offer(2, vec![0xff]),
        offer(3, channel_record(&input_source(&[], None, 0, 2))),
        offer(4, channel_record(&input_source(&[], None, 1, 0))),
    ];
    let (channel, _input) =
        Input::select(&offers, 0).unwrap_or_else(|| panic!("failed to select touchscreen"));
    assert_eq!(channel.number(), 4);
}

#[test]
fn a_zero_sized_touchscreen_still_selects_input() {
    let touchscreen = [8, 0, 16, 0];
    let mut source = super::support::bytes_field(2, &touchscreen);
    source.extend(super::support::varint_field(5, 0));
    let offers = [offer(6, channel_record(&source))];
    assert!(Input::select(&offers, 0).is_some());
}

#[test]
fn no_matching_touchscreen_means_no_input_service() {
    let offers = [
        offer(2, channel_record(&input_source(&[], Some(1), 1, 0))),
        offer(3, channel_record(&input_source(&[], Some(0), 0, 1))),
        offer(4, Vec::new()),
    ];
    assert!(Input::select(&offers, 0).is_none());
}
