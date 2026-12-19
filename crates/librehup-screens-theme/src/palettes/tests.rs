// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::Color;
use material_colors::color::Rgb;
use material_colors::palette::TonalPalette;

use super::{ShadeTone, SystemPalette};

fn greys() -> SystemPalette {
    let grey = TonalPalette::of(0.0, 0.0);
    SystemPalette::from_fn(|shade| Color::rgb(grey.tone(i32::from(shade.tone())).as_u32()))
}

fn lstar(color: Color) -> f64 {
    Rgb::from_u32(color.to_argb8()).as_lstar()
}

#[test]
fn a_tone_on_a_shade_is_that_shade() {
    let palette = SystemPalette::from_fn(|shade| Color::rgb(u32::from(shade.tone())));

    assert_eq!(palette.tone::<100>(), Color::rgb(100));
    assert_eq!(palette.tone::<40>(), Color::rgb(40));
    assert_eq!(palette.tone::<0>(), Color::rgb(0));
}

#[test]
fn a_tone_between_two_grey_shades_is_the_grey_of_that_tone() {
    let palette = greys();
    let between = [
        (3, palette.tone::<3>()),
        (6, palette.tone::<6>()),
        (7, palette.tone::<7>()),
        (14, palette.tone::<14>()),
        (94, palette.tone::<94>()),
        (96, palette.tone::<96>()),
    ];
    for (tone, color) in between {
        assert!((lstar(color) - f64::from(tone)).abs() < 0.5, "{tone}");
    }
}

#[test]
fn a_tone_between_a_coloured_shade_and_black_fades_the_shade_towards_black() {
    let red = Color::rgb(0x0060_0000);
    let palette = SystemPalette::from_fn(|shade| match shade {
        ShadeTone::T10 => red,
        ShadeTone::T0 => Color::rgb(0),
        other => greys().shade(other),
    });

    let [lightness, chroma, hue] = palette.tone::<7>().to_oklch();
    let [red_lightness, red_chroma, red_hue] = red.to_oklch();
    assert!((hue - red_hue).abs() < 1e-9);
    assert!(0.0 < chroma && chroma < red_chroma);
    assert!(0.0 < lightness && lightness < red_lightness);
}
