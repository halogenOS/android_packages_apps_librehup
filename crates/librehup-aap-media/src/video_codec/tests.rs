// SPDX-License-Identifier: GPL-3.0-only
use std::iter;

use super::VideoCodec;

const fn listed_after(codec: VideoCodec) -> Option<VideoCodec> {
    match codec {
        VideoCodec::H264Baseline => Some(VideoCodec::H265),
        VideoCodec::H265 => None,
    }
}

#[test]
fn all_lists_every_codec_once() {
    let chain: Vec<VideoCodec> =
        iter::successors(Some(VideoCodec::H264Baseline), |codec| listed_after(*codec))
            .take(VideoCodec::ALL.len() + 1)
            .collect();
    assert_eq!(chain, VideoCodec::ALL);
}
