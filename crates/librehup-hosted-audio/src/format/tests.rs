// SPDX-License-Identifier: GPL-3.0-only
use crate::test_support::stereo;
use crate::{
    ChannelLayout, FormatRefusal, Malformed, PcmFormat, SampleEncoding, SentFormat,
    SentFormatRefusal,
};

fn sent(sample_rate: u32, encoding: SampleEncoding, channels: ChannelLayout) -> SentFormat {
    SentFormat {
        sample_rate: Ok(sample_rate),
        encoding: Some(encoding),
        channels: Some(channels),
    }
}

#[test]
fn reads_a_sent_format_that_librehup_plays() {
    assert_eq!(
        PcmFormat::try_from(sent(44_100, SampleEncoding::Float, stereo())),
        PcmFormat::new(44_100, SampleEncoding::Float, stereo()).map_err(SentFormatRefusal::Format)
    );
}

#[test]
fn refuses_rates_outside_the_contract() {
    assert_eq!(
        PcmFormat::try_from(sent(384_000, SampleEncoding::Float, stereo())),
        Err(SentFormatRefusal::Format(FormatRefusal::SampleRate(
            384_000
        )))
    );
    let negative = SentFormat {
        sample_rate: Err(Malformed),
        ..sent(48_000, SampleEncoding::Pcm16, stereo())
    };
    assert_eq!(
        PcmFormat::try_from(negative),
        Err(SentFormatRefusal::MalformedSampleRate(Malformed))
    );
}

#[test]
fn refuses_codes_that_name_nothing_of_the_contract() {
    let unknown_encoding = SentFormat {
        encoding: None,
        ..sent(48_000, SampleEncoding::Pcm16, stereo())
    };
    let unknown_channel = SentFormat {
        channels: None,
        ..sent(48_000, SampleEncoding::Pcm16, stereo())
    };
    assert_eq!(
        PcmFormat::try_from(unknown_encoding),
        Err(SentFormatRefusal::UnknownEncoding)
    );
    assert_eq!(
        PcmFormat::try_from(unknown_channel),
        Err(SentFormatRefusal::UnknownChannel)
    );
}

#[test]
fn a_sent_format_names_the_parts_of_its_format() {
    let Ok(format) = PcmFormat::new(96_000, SampleEncoding::Pcm24Packed, stereo()) else {
        panic!("librehup plays 96 kHz");
    };
    assert_eq!(PcmFormat::try_from(SentFormat::from(format)), Ok(format));
}
