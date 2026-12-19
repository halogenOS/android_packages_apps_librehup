// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_aap_media::{Size, VideoOffer};
use librehup_ndk_encoder::{
    ChosenEncoder, CodecDiscoveryError, EncoderPriority, EncoderSettings, choose_encoders,
};
use librehup_vehicle_video::StreamPlan;

pub(crate) fn encoder_settings(plan: StreamPlan, size: Size) -> EncoderSettings {
    EncoderSettings {
        level: plan.level,
        size,
        frames_per_second: plan.frames_per_second.get(),
        bits_per_second: plan.bits_per_second,
        i_frame_interval_seconds: plan.key_frame_interval_seconds,
        max_b_frames: plan.max_b_frames,
        priority: EncoderPriority::RealTime,
        latency: plan.latency_frames,
        operating_frames_per_second: plan.operating_frames_per_second.get(),
    }
}

#[derive(Clone, Debug)]
pub(crate) struct OfferEncoders(Vec<(VideoOffer, ChosenEncoder)>);

impl OfferEncoders {
    pub(crate) fn offers(&self) -> Vec<VideoOffer> {
        self.0.iter().map(|(offer, _)| *offer).collect()
    }

    pub(crate) fn chosen_for(&self, wanted: VideoOffer) -> Option<&ChosenEncoder> {
        (self.0.iter()).find_map(|(offer, chosen)| (*offer == wanted).then_some(chosen))
    }
}

pub(crate) fn offer_encoders() -> Result<OfferEncoders, CodecDiscoveryError> {
    let (offers, settings): (Vec<VideoOffer>, Vec<EncoderSettings>) = VideoOffer::every()
        .filter_map(|offer| {
            let plan = StreamPlan::choose(offer).ok()?;
            Some((offer, encoder_settings(plan, offer.frame)))
        })
        .unzip();
    Ok(OfferEncoders(
        (offers.into_iter().zip(choose_encoders(&settings)?))
            .filter_map(|(offer, chosen)| Some((offer, chosen?)))
            .collect(),
    ))
}
