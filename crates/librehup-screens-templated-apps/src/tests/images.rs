// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::image::ImageContent;
use lavashell_core::prelude::{Color, ColorScheme, Image, PixelFormat, PixelSize};
use librehup_screens_test_support::encloses;
use librehup_templated_apps::{
    Action, ActionFlags, ActionKind, Header, IconImage, ImageKey, Loadable, Pane, PaneTemplate,
    Template, TemplateColor, TemplateIcon,
};
use png::{BitDepth, ColorType, Encoder};

use super::fixtures::{action_id, navigation, strip};
use super::{Shown, TestResult, theme_for};
use crate::draw::IconRole;
use crate::{Part, TemplateImages};

fn encode_rgba_png(width: u32, height: u32, pixels: &[[u8; 4]]) -> Image {
    let mut bytes = Vec::new();
    let mut encoder = Encoder::new(&mut bytes, width, height);
    encoder.set_color(ColorType::Rgba);
    encoder.set_depth(BitDepth::Eight);
    let mut writer = match encoder.write_header() {
        Ok(writer) => writer,
        Err(error) => panic!("cannot write test PNG header: {error}"),
    };
    let flat: Vec<u8> = pixels.iter().copied().flatten().collect();
    if let Err(error) = writer.write_image_data(&flat) {
        panic!("cannot write test PNG data: {error}");
    }
    if let Err(error) = writer.finish() {
        panic!("cannot finish test PNG: {error}");
    }
    Image::encoded(bytes, width, height)
}

fn solid_glyph_png(rgb: [u8; 3]) -> Image {
    let [r, g, b] = rgb;
    encode_rgba_png(
        4,
        4,
        &[
            [0, 0, 0, 0],
            [r, g, b, 128],
            [r, g, b, 255],
            [0, 0, 0, 0],
            [r, g, b, 255],
            [r, g, b, 255],
            [r, g, b, 255],
            [r, g, b, 255],
            [r, g, b, 255],
            [r, g, b, 255],
            [r, g, b, 255],
            [r, g, b, 255],
            [0, 0, 0, 0],
            [r, g, b, 255],
            [r, g, b, 64],
            [0, 0, 0, 0],
        ],
    )
}

fn multicolor_png() -> Image {
    let red = [230, 30, 30, 255];
    let green = [30, 200, 50, 255];
    let blue = [30, 80, 230, 255];
    let yellow = [240, 210, 30, 255];
    encode_rgba_png(
        4,
        4,
        &[
            red, red, green, green, red, red, green, green, blue, blue, yellow, yellow, blue, blue,
            yellow, yellow,
        ],
    )
}

fn rgba_bytes(color: Color) -> [u8; 4] {
    let [a, r, g, b] = color.to_argb8().to_be_bytes();
    [r, g, b, a]
}

fn navigation_with_picture_action(key: ImageKey, tint: Option<TemplateColor>) -> Template {
    let mut nav = navigation();
    nav.action_strip = Some(strip(vec![Action {
        id: action_id(88),
        kind: ActionKind::Custom,
        title: None,
        icon: Some(TemplateIcon {
            image: IconImage::Picture(key),
            tint,
        }),
        background: None,
        enabled: true,
        flags: ActionFlags::default(),
    }]));
    Template::Navigation(nav)
}

fn drawn_action_image(shown: &Shown) -> Result<Image, super::TestError> {
    let button = shown.bounds(&Part::Action(action_id(88)))?;
    let found = shown
        .screen
        .images()
        .into_iter()
        .find_map(|(image, bounds)| encloses(button, bounds).then_some(image));
    let Some(image) = found else {
        panic!("no picture drawn inside action button {button:?}");
    };
    Ok(image)
}

#[test]
fn explicit_tints_apply_src_in_preserving_alpha() -> TestResult {
    let key = ImageKey::new(1);
    let base = solid_glyph_png([255, 255, 255]);
    let images = TemplateImages::from_iter([(key, base)]);

    let dark = theme_for(ColorScheme::Dark);
    let default_shown = Shown::in_scheme(
        navigation_with_picture_action(key, Some(TemplateColor::Default)),
        ColorScheme::Dark,
        images.clone(),
    )?;
    let default_img = drawn_action_image(&default_shown)?;
    let expected_default = rgba_bytes(dark.colors.on_surface);
    let ImageContent::Pixels {
        pixels,
        format: PixelFormat::StraightSrgbRgba8,
    } = default_img.content()
    else {
        panic!(
            "expected straight RGBA8 pixels, got {:?}",
            default_img.content()
        );
    };
    assert_eq!(pixels[0], [0, 0, 0, 0]);
    assert_eq!(
        pixels[1],
        [
            expected_default[0],
            expected_default[1],
            expected_default[2],
            128
        ]
    );
    assert_eq!(pixels[2], expected_default);

    let red_shown = Shown::in_scheme(
        navigation_with_picture_action(key, Some(TemplateColor::Red)),
        ColorScheme::Dark,
        images,
    )?;
    let red_img = drawn_action_image(&red_shown)?;
    let expected_red = rgba_bytes(dark.colors.danger);
    let ImageContent::Pixels {
        pixels,
        format: PixelFormat::StraightSrgbRgba8,
    } = red_img.content()
    else {
        panic!(
            "expected straight RGBA8 pixels, got {:?}",
            red_img.content()
        );
    };
    assert_eq!(pixels[0], [0, 0, 0, 0]);
    assert_eq!(pixels[2], expected_red);
    assert_eq!(
        pixels[14],
        [expected_red[0], expected_red[1], expected_red[2], 64]
    );
    Ok(())
}

#[test]
fn untinted_low_contrast_monochrome_icons_auto_tint_in_both_schemes() -> TestResult {
    let white_key = ImageKey::new(2);
    let white_base = solid_glyph_png([255, 255, 255]);
    let white_id = white_base.id();
    let white_images = TemplateImages::from_iter([(white_key, white_base)]);

    let light = theme_for(ColorScheme::Light);
    let on_light = Shown::in_scheme(
        navigation_with_picture_action(white_key, None),
        ColorScheme::Light,
        white_images.clone(),
    )?;
    let light_img = drawn_action_image(&on_light)?;
    assert_ne!(light_img.id(), white_id);
    let ImageContent::Pixels { pixels, .. } = light_img.content() else {
        panic!("expected tinted pixel image");
    };
    assert_eq!(pixels[2], rgba_bytes(light.colors.on_surface));

    let on_dark = Shown::in_scheme(
        navigation_with_picture_action(white_key, None),
        ColorScheme::Dark,
        white_images,
    )?;
    let dark_img = drawn_action_image(&on_dark)?;
    assert_eq!(
        dark_img.id(),
        white_id,
        "contrasting white glyph on dark button should stay untouched"
    );

    let black_key = ImageKey::new(3);
    let black_base = solid_glyph_png([20, 20, 20]);
    let black_id = black_base.id();
    let black_images = TemplateImages::from_iter([(black_key, black_base)]);

    let dark = theme_for(ColorScheme::Dark);
    let black_on_dark = Shown::in_scheme(
        navigation_with_picture_action(black_key, None),
        ColorScheme::Dark,
        black_images.clone(),
    )?;
    let tinted_dark = drawn_action_image(&black_on_dark)?;
    assert_ne!(tinted_dark.id(), black_id);
    let ImageContent::Pixels { pixels, .. } = tinted_dark.content() else {
        panic!("expected tinted pixel image");
    };
    assert_eq!(pixels[2], rgba_bytes(dark.colors.on_surface));

    let black_on_light = Shown::in_scheme(
        navigation_with_picture_action(black_key, None),
        ColorScheme::Light,
        black_images,
    )?;
    assert_eq!(
        drawn_action_image(&black_on_light)?.id(),
        black_id,
        "contrasting dark glyph on light button should stay untouched"
    );
    Ok(())
}

#[test]
fn untinted_multicolor_icons_are_never_auto_tinted() -> TestResult {
    let key = ImageKey::new(4);
    let base = multicolor_png();
    let base_id = base.id();
    let images = TemplateImages::from_iter([(key, base)]);

    for scheme in [ColorScheme::Light, ColorScheme::Dark] {
        let shown = Shown::in_scheme(
            navigation_with_picture_action(key, None),
            scheme,
            images.clone(),
        )?;
        let drawn = drawn_action_image(&shown)?;
        assert_eq!(
            drawn.id(),
            base_id,
            "{scheme:?}: multi-color icon should stay untouched"
        );
    }
    Ok(())
}

#[test]
fn premultiplied_pixels_and_corrupt_pngs_are_handled_cleanly() -> TestResult {
    let premul_key = ImageKey::new(5);
    let premul_bytes = vec![
        128, 128, 128, 128, 255, 255, 255, 255, 0, 0, 0, 0, 255, 255, 255, 255,
    ];
    let premul = match Image::from_pixels(
        premul_bytes,
        PixelSize::new(2, 2),
        PixelFormat::PremultipliedSrgbRgba8,
    ) {
        Ok(image) => image,
        Err(error) => panic!("cannot build premultiplied test image: {error}"),
    };
    let premul_id = premul.id();

    let corrupt_key = ImageKey::new(6);
    let corrupt = Image::encoded(b"not a png".as_slice(), 4, 4);
    let corrupt_id = corrupt.id();

    let images = TemplateImages::from_iter([(premul_key, premul), (corrupt_key, corrupt)]);

    let light = theme_for(ColorScheme::Light);
    let shown_premul = Shown::in_scheme(
        navigation_with_picture_action(premul_key, None),
        ColorScheme::Light,
        images.clone(),
    )?;
    let drawn_premul = drawn_action_image(&shown_premul)?;
    assert_ne!(drawn_premul.id(), premul_id);
    let ImageContent::Pixels { pixels, .. } = drawn_premul.content() else {
        panic!("expected tinted premultiplied image");
    };
    assert_eq!(pixels[1], rgba_bytes(light.colors.on_surface));

    let shown_corrupt = Shown::in_scheme(
        navigation_with_picture_action(corrupt_key, Some(TemplateColor::Red)),
        ColorScheme::Light,
        images,
    )?;
    assert_eq!(drawn_action_image(&shown_corrupt)?.id(), corrupt_id);
    Ok(())
}

#[test]
fn template_images_equality_compares_only_base_image_ids_after_caching() -> TestResult {
    let key = ImageKey::new(7);
    let base = solid_glyph_png([255, 255, 255]);
    let base_id = base.id();
    let other_base = solid_glyph_png([255, 255, 255]);

    let first = TemplateImages::from_iter([(key, base.clone())]);
    let same = TemplateImages::from_iter([(key, base)]);
    let different = TemplateImages::from_iter([(key, other_base)]);

    let shown = Shown::in_scheme(
        navigation_with_picture_action(key, None),
        ColorScheme::Light,
        first.clone(),
    )?;
    assert_ne!(drawn_action_image(&shown)?.id(), base_id);
    assert!(first == same);
    assert!(first != different);
    Ok(())
}

fn encode_png(
    width: u32,
    height: u32,
    color: ColorType,
    depth: BitDepth,
    palette: Option<&[u8]>,
    trns: Option<&[u8]>,
    data: &[u8],
) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = Encoder::new(&mut bytes, width, height);
    encoder.set_color(color);
    encoder.set_depth(depth);
    if let Some(palette) = palette {
        encoder.set_palette(palette);
    }
    if let Some(trns) = trns {
        encoder.set_trns(trns);
    }
    let mut writer = match encoder.write_header() {
        Ok(writer) => writer,
        Err(error) => panic!("cannot write test PNG header: {error}"),
    };
    if let Err(error) = writer.write_image_data(data) {
        panic!("cannot write test PNG data: {error}");
    }
    if let Err(error) = writer.finish() {
        panic!("cannot finish test PNG: {error}");
    }
    bytes
}

#[test]
fn grayscale_alpha_16bit_and_indexed_pngs_decode_and_tint_cleanly() -> TestResult {
    let dark = theme_for(ColorScheme::Dark);
    let expected_red = rgba_bytes(dark.colors.danger);

    let ga_bytes = encode_png(
        2,
        2,
        ColorType::GrayscaleAlpha,
        BitDepth::Eight,
        None,
        None,
        &[0, 0, 20, 128, 20, 255, 20, 255],
    );
    let ga_key = ImageKey::new(10);

    let rgba16_data: Vec<u8> = [
        [0_u16, 0, 0, 0],
        [65535, 65535, 65535, 32896],
        [65535, 65535, 65535, 65535],
        [65535, 65535, 65535, 65535],
    ]
    .into_iter()
    .flatten()
    .flat_map(u16::to_be_bytes)
    .collect();
    let rgba16_bytes = encode_png(
        2,
        2,
        ColorType::Rgba,
        BitDepth::Sixteen,
        None,
        None,
        &rgba16_data,
    );
    let rgba16_key = ImageKey::new(11);

    let indexed_bytes = encode_png(
        2,
        2,
        ColorType::Indexed,
        BitDepth::Eight,
        Some(&[0, 0, 0, 255, 255, 255]),
        Some(&[0, 255]),
        &[0, 1, 1, 1],
    );
    let indexed_key = ImageKey::new(12);

    let images = TemplateImages::from_iter([
        (ga_key, Image::encoded(ga_bytes, 2, 2)),
        (rgba16_key, Image::encoded(rgba16_bytes, 2, 2)),
        (indexed_key, Image::encoded(indexed_bytes, 2, 2)),
    ]);

    for (key, mid_alpha) in [
        (ga_key, 128_u8),
        (rgba16_key, 128_u8),
        (indexed_key, 255_u8),
    ] {
        let shown = Shown::in_scheme(
            navigation_with_picture_action(key, Some(TemplateColor::Red)),
            ColorScheme::Dark,
            images.clone(),
        )?;
        let img = drawn_action_image(&shown)?;
        let ImageContent::Pixels {
            pixels,
            format: PixelFormat::StraightSrgbRgba8,
        } = img.content()
        else {
            panic!("expected tinted straight RGBA8 pixels for {key:?}");
        };
        assert_eq!(pixels[0], [0, 0, 0, 0], "{key:?}");
        assert_eq!(
            pixels[1],
            [expected_red[0], expected_red[1], expected_red[2], mid_alpha],
            "{key:?}"
        );
        assert_eq!(pixels[2], expected_red, "{key:?}");
    }
    Ok(())
}

#[test]
fn png_with_declared_dimensions_mismatch_is_rejected() -> TestResult {
    let key = ImageKey::new(13);
    let raw_bytes = encode_png(
        2,
        2,
        ColorType::Rgba,
        BitDepth::Eight,
        None,
        None,
        &[
            255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
        ],
    );
    let mismatched = Image::encoded(raw_bytes, 4, 4);
    let mismatched_id = mismatched.id();
    let images = TemplateImages::from_iter([(key, mismatched)]);

    let shown = Shown::in_scheme(
        navigation_with_picture_action(key, Some(TemplateColor::Red)),
        ColorScheme::Dark,
        images,
    )?;
    assert_eq!(drawn_action_image(&shown)?.id(), mismatched_id);
    Ok(())
}

#[test]
fn disabled_action_scales_explicit_tint_alpha() -> TestResult {
    let key = ImageKey::new(14);
    let base = solid_glyph_png([255, 255, 255]);
    let images = TemplateImages::from_iter([(key, base)]);

    let dark = theme_for(ColorScheme::Dark);
    let mut nav = navigation();
    nav.action_strip = Some(strip(vec![Action {
        id: action_id(88),
        kind: ActionKind::Custom,
        title: None,
        icon: Some(TemplateIcon {
            image: IconImage::Picture(key),
            tint: Some(TemplateColor::Red),
        }),
        background: None,
        enabled: false,
        flags: ActionFlags::default(),
    }]));

    let shown = Shown::in_scheme(Template::Navigation(nav), ColorScheme::Dark, images)?;
    let img = drawn_action_image(&shown)?;
    let expected_disabled = rgba_bytes(dark.colors.danger.with_alpha(0.38));
    let ImageContent::Pixels {
        pixels,
        format: PixelFormat::StraightSrgbRgba8,
    } = img.content()
    else {
        panic!("expected straight RGBA8 pixels, got {:?}", img.content());
    };
    assert_eq!(pixels[0], [0, 0, 0, 0]);
    assert_eq!(pixels[2], expected_disabled);
    assert!(
        pixels[1][3] < pixels[2][3] && pixels[1][3] > 0,
        "semi-transparent pixel alpha {:?} should scale below opaque disabled alpha {:?}",
        pixels[1],
        pixels[2]
    );
    Ok(())
}

#[test]
fn low_contrast_explicit_tint_falls_back_to_readable_ink() -> TestResult {
    let key = ImageKey::new(15);
    let base = solid_glyph_png([255, 255, 255]);
    let images = TemplateImages::from_iter([(key, base)]);

    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let colors = theme_for(scheme).colors;

        let mut primary_nav = navigation();
        primary_nav.action_strip = Some(strip(vec![Action {
            id: action_id(88),
            kind: ActionKind::Custom,
            title: None,
            icon: Some(TemplateIcon {
                image: IconImage::Picture(key),
                tint: Some(TemplateColor::Secondary),
            }),
            background: Some(TemplateColor::Primary),
            enabled: true,
            flags: ActionFlags::default(),
        }]));
        let shown = Shown::in_scheme(Template::Navigation(primary_nav), scheme, images.clone())?;
        let img = drawn_action_image(&shown)?;
        let expected_ink = rgba_bytes(crate::draw::readable_ink(colors.primary, &colors));
        let ImageContent::Pixels { pixels, .. } = img.content() else {
            panic!("{scheme:?}: expected tinted pixel image");
        };
        assert_eq!(
            pixels[2], expected_ink,
            "{scheme:?}: Secondary tint on Primary button"
        );

        let neutral_argb = colors.neutral_container.to_argb8();
        let matching_secondary = TemplateColor::Custom {
            light: neutral_argb,
            dark: neutral_argb,
        };
        let mut secondary_nav = navigation();
        secondary_nav.action_strip = Some(strip(vec![Action {
            id: action_id(88),
            kind: ActionKind::Custom,
            title: None,
            icon: Some(TemplateIcon {
                image: IconImage::Picture(key),
                tint: Some(matching_secondary),
            }),
            background: Some(TemplateColor::Secondary),
            enabled: true,
            flags: ActionFlags::default(),
        }]));
        let shown = Shown::in_scheme(Template::Navigation(secondary_nav), scheme, images.clone())?;
        let img = drawn_action_image(&shown)?;
        let expected_ink = rgba_bytes(crate::draw::readable_ink(colors.neutral_container, &colors));
        let ImageContent::Pixels { pixels, .. } = img.content() else {
            panic!("{scheme:?}: expected tinted pixel image");
        };
        assert_eq!(
            pixels[2], expected_ink,
            "{scheme:?}: low-contrast tint on Secondary button"
        );
    }
    Ok(())
}

#[test]
fn untinted_monochrome_pictures_are_preserved_untouched() -> TestResult {
    let key = ImageKey::new(16);
    let base = solid_glyph_png([20, 20, 20]);
    let base_id = base.id();
    let images = TemplateImages::from_iter([(key, base)]);
    let dark = theme_for(ColorScheme::Dark).colors;

    let resolved_picture =
        images.resolve(key, IconRole::Picture, None, dark.surface, dark.on_surface);
    let Some(resolved_picture) = resolved_picture else {
        panic!("expected picture image");
    };
    assert_eq!(
        resolved_picture.id(),
        base_id,
        "IconRole::Picture must not auto-tint untinted monochrome pictures"
    );

    let pane = Template::Pane(PaneTemplate {
        header: Header::titled("Artwork"),
        pane: Loadable::Loaded(Pane {
            rows: Vec::new(),
            actions: Vec::new(),
            image: Some(TemplateIcon {
                image: IconImage::Picture(key),
                tint: None,
            }),
        }),
        action_strip: None,
    });
    let shown = Shown::in_scheme(pane, ColorScheme::Dark, images)?;
    let drawn = shown.screen.images();
    assert!(
        !drawn.is_empty() && drawn.iter().all(|(image, _)| image.id() == base_id),
        "Pane::image should preserve untinted monochrome picture untouched"
    );
    Ok(())
}
