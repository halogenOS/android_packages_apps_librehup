// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_protocol::{Message, Offer};
use librehup_aap_sensors::SensorService;
use librehup_vehicle_data::vehicle_data_flow;

use super::support::{channel_id, offer_record};

#[test]
fn the_first_offer_with_a_supported_sensor_is_selected() {
    let offers = vec![
        Offer {
            channel: channel_id(2),
            record: offer_record(&[9, 19, 20]),
        },
        Offer {
            channel: channel_id(3),
            record: vec![0x12, 0xff],
        },
        Offer {
            channel: channel_id(4),
            record: offer_record(&[2, 21]),
        },
        Offer {
            channel: channel_id(5),
            record: offer_record(&[1]),
        },
    ];

    let Some((channel, _service)) = SensorService::select(&offers, vehicle_data_flow().0) else {
        panic!("supported sensor offer was not selected");
    };
    assert_eq!(channel, channel_id(4));
    assert!(SensorService::select(&offers[..2], vehicle_data_flow().0).is_none());
}

#[test]
fn requests_use_fixed_type_order_and_exact_required_zero_periods() {
    let offer = Offer {
        channel: channel_id(7),
        record: offer_record(&[21, 20, 8, 7, 6, 3, 1, 13, 10, 19, 3]),
    };
    let Some((channel, mut service)) = SensorService::select(&[offer], vehicle_data_flow().0)
    else {
        panic!("sensor offer was not selected");
    };
    let mut out = librehup_aap_protocol::Outbox::new(channel);
    assert!(
        librehup_aap_protocol::Service::opened(&mut service, std::time::Duration::ZERO, &mut out)
            .is_ok()
    );
    let (messages, events) = out.into_parts();
    assert_eq!(events, []);

    let expected: Vec<Message> = [10, 1, 3, 6, 7, 8, 21]
        .into_iter()
        .map(|sensor| Message::new(7, 0x8001, false, true, vec![8, sensor, 16, 0]))
        .collect();
    assert_eq!(messages, expected);
}
