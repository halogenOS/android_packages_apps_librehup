// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::num::TryFromIntError;

use super::{CalendarDate, ContextTag, Der, Ia5String, ObjectIdentifier};

type TestResult = Result<(), TryFromIntError>;

#[test]
fn lengths_below_128_use_the_short_form_and_longer_lengths_the_minimal_long_form() -> TestResult {
    for (length, header) in [
        (0, vec![0x04, 0x00]),
        (127, vec![0x04, 0x7f]),
        (128, vec![0x04, 0x81, 0x80]),
        (255, vec![0x04, 0x81, 0xff]),
        (256, vec![0x04, 0x82, 0x01, 0x00]),
    ] {
        let content = vec![0x7f; length];
        let encoded = Der::OctetStringOf(Box::new(Der::Encoded(&content))).encode()?;
        assert_eq!(encoded[..header.len()], header);
        assert_eq!(encoded[header.len()..], content);
    }
    Ok(())
}

#[test]
fn unsigned_integers_drop_leading_zeros_and_stay_positive() -> TestResult {
    for (magnitude, encoded) in [
        (&[][..], &[0x02, 0x01, 0x00][..]),
        (&[0x00, 0x00], &[0x02, 0x01, 0x00]),
        (&[0x00, 0x7f], &[0x02, 0x01, 0x7f]),
        (&[0x80], &[0x02, 0x02, 0x00, 0x80]),
        (&[0x00, 0xff, 0x01], &[0x02, 0x03, 0x00, 0xff, 0x01]),
    ] {
        assert_eq!(Der::UnsignedInteger(magnitude).encode()?, encoded);
    }
    Ok(())
}

#[test]
fn object_identifiers_combine_the_first_two_arcs_and_encode_base128() -> TestResult {
    const ECDSA_WITH_SHA256: ObjectIdentifier = ObjectIdentifier::new(&[1, 2, 840, 10045, 4, 3, 2]);
    const COMMON_NAME: ObjectIdentifier = ObjectIdentifier::new(&[2, 5, 4, 3]);
    const LARGE_ARC: ObjectIdentifier = ObjectIdentifier::new(&[1, 3, u32::MAX]);
    assert_eq!(
        Der::ObjectIdentifier(&ECDSA_WITH_SHA256).encode()?,
        [0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02]
    );
    assert_eq!(
        Der::ObjectIdentifier(&COMMON_NAME).encode()?,
        [0x06, 0x03, 0x55, 0x04, 0x03]
    );
    assert_eq!(
        Der::ObjectIdentifier(&LARGE_ARC).encode()?,
        [0x06, 0x06, 0x2b, 0x8f, 0xff, 0xff, 0xff, 0x7f]
    );
    Ok(())
}

#[test]
fn set_of_elements_are_ordered_by_their_encoding() -> TestResult {
    let set = Der::SetOf(vec![
        Der::Utf8String("b"),
        Der::Utf8String("ab"),
        Der::Utf8String("a"),
    ]);
    assert_eq!(
        set.encode()?,
        [
            0x31, 0x0a, 0x0c, 0x01, 0x61, 0x0c, 0x01, 0x62, 0x0c, 0x02, 0x61, 0x62
        ]
    );
    Ok(())
}

#[test]
fn times_are_written_as_midnight_utc_in_their_string_form() -> TestResult {
    let date = CalendarDate::new(1975, 1, 2);
    assert_eq!(Der::UtcTime(&date).encode()?, b"\x17\x0d750102000000Z");
    let date = CalendarDate::new(4096, 12, 31);
    assert_eq!(
        Der::GeneralizedTime(&date).encode()?,
        b"\x18\x0f40961231000000Z"
    );
    Ok(())
}

#[test]
fn context_tags_wrap_explicitly_or_replace_the_universal_tag() -> TestResult {
    const TAG: ContextTag = ContextTag::new(3);
    const NAME: Ia5String = Ia5String::new("a.b");
    assert_eq!(
        Der::Explicit(&TAG, Box::new(Der::Sequence(Vec::new()))).encode()?,
        [0xa3, 0x02, 0x30, 0x00]
    );
    assert_eq!(
        Der::ImplicitIa5String(&TAG, &NAME).encode()?,
        [0x83, 0x03, b'a', b'.', b'b']
    );
    Ok(())
}

#[test]
fn bit_strings_declare_no_unused_bits_and_encoded_values_pass_through() -> TestResult {
    assert_eq!(Der::BitString(&[0xff]).encode()?, [0x03, 0x02, 0x00, 0xff]);
    assert_eq!(Der::Encoded(&[0x05, 0x00]).encode()?, [0x05, 0x00]);
    Ok(())
}
