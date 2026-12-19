// SPDX-License-Identifier: GPL-3.0-only
use librehup_audio_format::VehicleEncoding;

use super::Settled;

#[test]
fn a_gain_settles_within_half_a_step_of_the_vehicle() {
    let sixteen = Settled::of(VehicleEncoding::Pcm16);
    assert!(sixteen.settles(1.0 - 1.0 / 131_072.0));
    assert!(!sixteen.settles(1.0 - 1.0 / 65_536.0));
    let twenty_four = Settled::of(VehicleEncoding::Pcm24Packed);
    assert!(!twenty_four.settles(1.0 - 1.0 / 131_072.0));
    assert!(twenty_four.settles(1.0 - 1.0 / 33_554_432.0));
}
