// SPDX-License-Identifier: GPL-3.0-only
use crate::{ChannelLayout, ChannelPosition};

#[test]
fn lists_every_position_in_the_order_of_its_rank() {
    let ranks = ChannelPosition::ALL.map(ChannelPosition::rank);
    assert!(ranks.is_sorted_by(|lower, higher| lower < higher));
}

#[test]
fn orders_the_channels_by_rank() {
    let channels = ChannelLayout::new([
        ChannelPosition::SideRight,
        ChannelPosition::FrontLeft,
        ChannelPosition::LowFrequency,
    ]);
    let ranks: Vec<u32> = channels
        .positions()
        .into_iter()
        .map(ChannelPosition::rank)
        .collect();
    assert!(ranks.is_sorted());
    assert_eq!(ranks.len(), 3);
}
