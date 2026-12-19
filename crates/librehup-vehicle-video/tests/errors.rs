// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::error::Error;
use std::io;
use std::iter::successors;

use librehup_projection_api::VehicleVideoError;
use librehup_vehicle_video::{DrawError, TimelineExhausted, Unstartable};

fn assert_chain(error: &(dyn Error + 'static), expected: &[String]) {
    let chain: Vec<String> = successors(Some(error), |&error| error.source())
        .map(ToString::to_string)
        .collect();
    assert_eq!(chain, expected);
    assert_eq!(chain.iter().collect::<BTreeSet<_>>().len(), chain.len());
}

#[test]
fn a_wrapper_lists_its_own_sentence_and_then_its_cause() {
    let video = VehicleVideoError::EmptyFrame;
    let unstartable = Unstartable::Display(video);
    assert_chain(&unstartable, &[unstartable.to_string(), video.to_string()]);

    let draw = DrawError::<io::Error>::Timeline(TimelineExhausted);
    assert_chain(&draw, &[draw.to_string(), TimelineExhausted.to_string()]);
}

#[test]
fn a_wrapper_lists_the_failure_of_its_port() {
    let port = io::Error::other("the encoder surface is gone");
    let port_text = port.to_string();
    let draw = DrawError::Port(port);
    assert_chain(&draw, &[draw.to_string(), port_text]);
}
