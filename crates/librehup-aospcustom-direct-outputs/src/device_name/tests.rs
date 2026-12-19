// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use super::{BlankDeviceName, MAX_DEVICE_NAME_BYTES, OutputDeviceName};

#[test]
fn trims_surrounding_whitespace_and_strips_control_characters() {
    let name = OutputDeviceName::new(" \t\n\u{001f}  My\0Car\r\nName  \u{001f} ");
    assert_eq!(name.as_ref().map(OutputDeviceName::as_str), Ok("MyCarName"));
}

#[test]
fn strips_interior_nul_and_newlines_without_truncating_valid_text() {
    let with_nul = OutputDeviceName::new("Car\0Stereo");
    assert_eq!(
        with_nul.as_ref().map(OutputDeviceName::as_str),
        Ok("CarStereo")
    );

    let with_newlines = OutputDeviceName::new("Line 1\nLine 2\r\nLine 3");
    assert_eq!(
        with_newlines.as_ref().map(OutputDeviceName::as_str),
        Ok("Line 1Line 2Line 3")
    );
}

#[test]
fn rejects_empty_whitespace_and_control_only_names() {
    for blank in [
        "",
        "   \t\n",
        "\u{001c}\u{001f}",
        "\u{00a0}",
        "\0\r\n\u{0085}",
    ] {
        assert_eq!(OutputDeviceName::new(blank), Err(BlankDeviceName));
    }
}

#[test]
fn clamps_ascii_names_to_the_audio_port_name_limit() {
    let exact = "a".repeat(MAX_DEVICE_NAME_BYTES);
    assert_eq!(
        OutputDeviceName::new(&exact)
            .as_ref()
            .map(OutputDeviceName::as_str),
        Ok(exact.as_str())
    );

    let longer = "a".repeat(MAX_DEVICE_NAME_BYTES + 10);
    assert_eq!(
        OutputDeviceName::new(&longer)
            .as_ref()
            .map(OutputDeviceName::as_str),
        Ok(exact.as_str())
    );
}

#[test]
fn clamps_on_a_character_boundary_and_trims_trailing_whitespace() {
    let mut multibyte = "a".repeat(MAX_DEVICE_NAME_BYTES - 1);
    multibyte.push('ä');
    let bounded = OutputDeviceName::new(&multibyte);
    assert_eq!(
        bounded.as_ref().map(OutputDeviceName::as_str),
        Ok("a".repeat(MAX_DEVICE_NAME_BYTES - 1).as_str())
    );

    let mut with_gap = "a".repeat(MAX_DEVICE_NAME_BYTES - 1);
    with_gap.push_str(" tail");
    let bounded = OutputDeviceName::new(&with_gap);
    assert_eq!(
        bounded.as_ref().map(OutputDeviceName::as_str),
        Ok("a".repeat(MAX_DEVICE_NAME_BYTES - 1).as_str())
    );
}

#[test]
fn bounds_four_byte_utf8_characters_to_the_utf8_byte_limit() {
    let cars = "🚗".repeat(40);
    let Ok(bounded) = OutputDeviceName::new(&cars) else {
        panic!("four-byte UTF-8 characters fit within the device name limit");
    };
    assert_eq!(bounded.as_str(), "🚗".repeat(31));
    assert_eq!(bounded.as_str().len(), 124);
    assert!(bounded.as_str().len() <= MAX_DEVICE_NAME_BYTES);
}

#[test]
fn new_or_fallback_prefers_non_blank_name_without_calling_fallback() {
    let name = OutputDeviceName::new_or_fallback(Some("  My Car  "), || {
        panic!("fallback must not be called when preferred name is usable");
    });
    assert_eq!(name.as_ref().map(OutputDeviceName::as_str), Ok("My Car"));
}

#[test]
fn new_or_fallback_uses_fallback_when_preferred_is_missing_or_blank() {
    let missing = OutputDeviceName::new_or_fallback(None, || "Vehicle");
    assert_eq!(
        missing.as_ref().map(OutputDeviceName::as_str),
        Ok("Vehicle")
    );

    let control_only = OutputDeviceName::new_or_fallback(Some("\0\u{001c} "), || "Fahrzeug");
    assert_eq!(
        control_only.as_ref().map(OutputDeviceName::as_str),
        Ok("Fahrzeug")
    );

    assert_eq!(
        OutputDeviceName::new_or_fallback(None, || "  \t "),
        Err(BlankDeviceName)
    );
}
