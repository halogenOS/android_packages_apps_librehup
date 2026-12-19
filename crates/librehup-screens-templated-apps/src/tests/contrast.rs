// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{
    Affine, Brush, Color, ColorScheme, DrawCommand, Gamut, Point, Rect, Segment,
};
use librehup_screens_test_support::{Wallpaper, encloses, rects_nearly_equal};
use librehup_screens_theme::VehicleTheme;
use librehup_templated_apps::{
    Action, ActionFlags, ActionKind, Loadable, NavigationInfo, NavigationMessage, Template,
    TemplateColor,
};

use super::fixtures::{ARRIVAL, action_id, arrival, navigation, strip};
use super::{Shown, TestResult};
use crate::draw::{MINIMUM_LIGHTNESS_GAP, SurfaceInk, oklab_lightness, readable_ink};
use crate::{Part, TemplateImages};

fn theme(scheme: ColorScheme) -> VehicleTheme {
    VehicleTheme::vehicle(&Wallpaper::default().palettes(), scheme)
}

fn lightness(color: Color) -> f64 {
    oklab_lightness(color)
}

fn linear_srgb_over(foreground: Color, backdrop: Color) -> Color {
    let alpha = foreground.alpha().clamp(0.0, 1.0);
    let fg = foreground.to_linear(Gamut::Srgb);
    let bg = backdrop.to_linear(Gamut::Srgb);
    Color::linear(
        std::array::from_fn(|i| bg[i] * (1.0 - alpha) + fg[i] * alpha),
        1.0,
        Gamut::Srgb,
    )
}

fn colors_match(actual: Color, expected: Color) -> bool {
    let actual_rgb = actual.to_linear(Gamut::Srgb);
    let expected_rgb = expected.to_linear(Gamut::Srgb);
    (actual.alpha() - expected.alpha()).abs() < 1e-6
        && actual_rgb
            .iter()
            .zip(expected_rgb)
            .all(|(a, b)| (a - b).abs() < 1e-6)
}

fn blended_lightness_gap(foreground: Color, background: Color) -> f64 {
    let effective = linear_srgb_over(foreground, background);
    (lightness(effective) - lightness(background)).abs()
}

fn walk_commands(shown: &Shown, mut visit: impl FnMut(&DrawCommand, Affine, f64)) {
    let mut state = (Affine::IDENTITY, 1.0_f64);
    let mut saved = Vec::new();
    for command in shown.screen.commands() {
        match &command {
            DrawCommand::Save | DrawCommand::EffectLayer { .. } => saved.push(state),
            DrawCommand::Opacity(alpha) | DrawCommand::OpacityLayer { alpha, .. } => {
                saved.push(state);
                state.1 *= *alpha;
            }
            DrawCommand::Restore => {
                let Some(previous) = saved.pop() else {
                    panic!("unbalanced DrawCommand::Restore in command stream");
                };
                state = previous;
            }
            DrawCommand::Transform(next) => state.0 = state.0.then(*next),
            _ => visit(&command, state.0, state.1),
        }
    }
}

fn text_colors_inside(shown: &Shown, container: Rect) -> Vec<(String, Color)> {
    let mut texts = Vec::new();
    walk_commands(shown, |command, transform, opacity| {
        if let DrawCommand::Text { text, rect, style } = command {
            let corners = [rect.origin(), rect.bottom_right()].map(|p| transform.map_point(p));
            if let Some(mapped) = Rect::bounding(corners)
                && encloses(container, mapped)
            {
                texts.push((
                    text.clone(),
                    style.color.with_alpha(style.color.alpha() * opacity),
                ));
            }
        }
    });
    texts
}

fn path_colors_inside(shown: &Shown, container: Rect) -> Vec<Color> {
    let mut colors = Vec::new();
    walk_commands(shown, |command, transform, opacity| {
        if let DrawCommand::Path {
            start,
            segments,
            brush: Brush::Solid(color),
            ..
        } = command
        {
            let points = std::iter::once(*start)
                .chain(segments.iter().copied().flat_map(Segment::points))
                .map(|p: Point| transform.map_point(p));
            if let Some(mapped) = Rect::bounding(points)
                && encloses(container, mapped)
            {
                colors.push(color.with_alpha(color.alpha() * opacity));
            }
        }
    });
    colors
}

fn panel_fill(shown: &Shown, bounds: Rect) -> Option<Color> {
    shown
        .screen
        .fills_inside(bounds)
        .into_iter()
        .find(|fill| rects_nearly_equal(fill.outline.rect, bounds))
        .map(|fill| fill.color)
}

#[test]
fn a_button_in_the_default_color_of_the_app_gets_the_ink_that_reads_on_it_in_both_schemes() {
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let colors = theme(scheme).colors;
        let ink = readable_ink(colors.raised, &colors);
        let apart = (lightness(ink) - lightness(colors.raised)).abs();
        assert!(
            ink == colors.on_surface && apart > 0.5,
            "{scheme:?}: ink {ink:?} on the raised fill {:?} is only {apart} apart",
            colors.raised,
        );
    }
}

#[test]
fn a_light_button_of_the_app_gets_dark_ink_and_a_dark_one_light_ink_in_both_schemes() {
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let colors = theme(scheme).colors;
        let on_light = readable_ink(Color::rgb(0x00FF_EB3B), &colors);
        let on_dark = readable_ink(Color::rgb(0x0012_1212), &colors);
        assert!(
            lightness(on_light) < 0.5 && lightness(on_dark) > 0.5,
            "{scheme:?}: ink on a light button {on_light:?}, on a dark button {on_dark:?}",
        );
    }
}

#[test]
fn secondary_turn_panel_uses_neutral_container_surface_polarity_in_both_schemes() -> TestResult {
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let colors = theme(scheme).colors;
        let mut nav = navigation();
        nav.background = Some(TemplateColor::Secondary);
        let shown = Shown::in_scheme(Template::Navigation(nav), scheme, TemplateImages::default())?;
        let panel = shown.bounds(&Part::TurnPanel)?;
        let Some(fill) = panel_fill(&shown, panel) else {
            panic!("{scheme:?}: no panel fill drawn for {panel:?}");
        };
        assert_eq!(fill, colors.neutral_container, "{scheme:?}");
        match scheme {
            ColorScheme::Dark => assert!(lightness(fill) < 0.6, "dark secondary fill {fill:?}"),
            ColorScheme::Light => assert!(lightness(fill) > 0.6, "light secondary fill {fill:?}"),
        }
    }
    Ok(())
}

#[test]
fn turn_panel_keeps_legible_contrast_on_secondary_primary_and_custom_backgrounds() -> TestResult {
    let custom_light = TemplateColor::Custom {
        light: 0xFF_F4_F4_F4,
        dark: 0xFF_F4_F4_F4,
    };
    let custom_dark = TemplateColor::Custom {
        light: 0xFF_18_1A_1E,
        dark: 0xFF_18_1A_1E,
    };
    let backgrounds = [
        TemplateColor::Secondary,
        TemplateColor::Primary,
        custom_light,
        custom_dark,
    ];
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let colors = theme(scheme).colors;
        for background in backgrounds {
            let mut nav = navigation();
            nav.background = Some(background);
            let shown =
                Shown::in_scheme(Template::Navigation(nav), scheme, TemplateImages::default())?;
            let panel = shown.bounds(&Part::TurnPanel)?;
            let Some(fill) = panel_fill(&shown, panel) else {
                panic!("{scheme:?} {background:?}: no panel fill");
            };
            let surface_ink = SurfaceInk::of(fill, &colors);

            let texts = text_colors_inside(&shown, panel);
            assert!(!texts.is_empty(), "{scheme:?} {background:?}: no texts");
            for (text, color) in &texts {
                let gap = blended_lightness_gap(*color, fill);
                assert!(
                    gap >= MINIMUM_LIGHTNESS_GAP,
                    "{scheme:?} {background:?}: text {text:?} color {color:?} lacks contrast against {fill:?} (gap {gap})"
                );
            }

            let maneuver = shown.bounds(&Part::Maneuver)?;
            let Some(disc_fill) = panel_fill(&shown, maneuver) else {
                panic!("{scheme:?} {background:?}: no maneuver disc fill");
            };
            if background == TemplateColor::Primary {
                assert_eq!(disc_fill, surface_ink.ink.with_alpha(0.16), "{scheme:?}");
                let glyph_colors = path_colors_inside(&shown, maneuver);
                assert!(
                    !glyph_colors.is_empty() && glyph_colors.iter().all(|&c| c == surface_ink.ink),
                    "{scheme:?}: maneuver glyph colors {glyph_colors:?}"
                );
            } else {
                let disc_effective = linear_srgb_over(disc_fill, fill);
                let glyph_colors = path_colors_inside(&shown, maneuver);
                assert!(
                    !glyph_colors.is_empty(),
                    "{scheme:?} {background:?}: no maneuver glyph paths drawn"
                );
                for color in glyph_colors {
                    let gap = blended_lightness_gap(color, disc_effective);
                    assert!(
                        gap >= 0.35,
                        "{scheme:?} {background:?}: maneuver glyph {color:?} blends into {disc_effective:?} (gap {gap})"
                    );
                }
            }

            let lanes = shown.bounds(&Part::Lanes)?;
            let Some(lanes_fill) = panel_fill(&shown, lanes) else {
                panic!("{scheme:?} {background:?}: no lanes pill fill");
            };
            assert_eq!(lanes_fill, surface_ink.ink.with_alpha(0.12), "{scheme:?}");
            let lane_colors = path_colors_inside(&shown, lanes);
            assert!(
                lane_colors.contains(&surface_ink.ink) && lane_colors.contains(&surface_ink.muted),
                "{scheme:?} {background:?}: expected lit & dim lane inks in {lane_colors:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn turn_panel_arrival_falls_back_when_remaining_time_color_lacks_contrast() -> TestResult {
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let colors = theme(scheme).colors;
        let same_as_panel = TemplateColor::Custom {
            light: 0xFF_20_24_28,
            dark: 0xFF_20_24_28,
        };
        let mut nav = navigation();
        nav.background = Some(same_as_panel);
        let mut est = arrival();
        est.remaining_time_color = Some(same_as_panel);
        nav.destination_estimate = Some(est);

        let shown = Shown::in_scheme(Template::Navigation(nav), scheme, TemplateImages::default())?;
        let panel = shown.bounds(&Part::TurnPanel)?;
        let Some(fill) = panel_fill(&shown, panel) else {
            panic!("{scheme:?}: no panel fill");
        };
        let expected_ink = SurfaceInk::of(fill, &colors).ink;
        let arrival_texts = text_colors_inside(&shown, shown.bounds(&Part::Arrival)?);
        let Some((_, drawn_color)) = arrival_texts.iter().find(|(t, _)| t == ARRIVAL) else {
            panic!("{scheme:?}: arrival text not drawn: {arrival_texts:?}");
        };
        assert_eq!(*drawn_color, expected_ink, "{scheme:?}");
    }
    Ok(())
}

#[test]
fn turn_panel_loading_and_message_use_readable_ink_on_primary_background() -> TestResult {
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let colors = theme(scheme).colors;
        let mut loading_nav = navigation();
        loading_nav.background = Some(TemplateColor::Primary);
        loading_nav.info = Some(NavigationInfo::Routing(Loadable::Loading));
        let shown = Shown::in_scheme(
            Template::Navigation(loading_nav),
            scheme,
            TemplateImages::default(),
        )?;
        let expected = SurfaceInk::of(colors.primary, &colors);
        let spinner_colors = path_colors_inside(&shown, shown.bounds(&Part::Loading)?);
        assert!(
            !spinner_colors.is_empty() && spinner_colors.iter().all(|&c| c == expected.ink),
            "{scheme:?}: spinner colors {spinner_colors:?} expected {:?}",
            expected.ink
        );

        let mut msg_nav = navigation();
        msg_nav.background = Some(TemplateColor::Primary);
        msg_nav.info = Some(NavigationInfo::Message(NavigationMessage {
            title: "Rerouting".to_owned(),
            text: Some("Finding faster route".to_owned()),
            image: None,
        }));
        let shown = Shown::in_scheme(
            Template::Navigation(msg_nav),
            scheme,
            TemplateImages::default(),
        )?;
        let panel = shown.bounds(&Part::TurnPanel)?;
        let texts = text_colors_inside(&shown, panel);
        assert!(
            texts
                .iter()
                .any(|(t, c)| t == "Rerouting" && *c == expected.ink),
            "{scheme:?}: message title not in primary ink: {texts:?}"
        );
        assert!(
            texts
                .iter()
                .any(|(t, c)| t == "Finding faster route" && *c == expected.muted),
            "{scheme:?}: message subtitle not in muted ink: {texts:?}"
        );
    }
    Ok(())
}

#[test]
fn translucent_custom_backgrounds_composite_over_surface_before_contrast_checks() -> TestResult {
    let fully_transparent = TemplateColor::Custom {
        light: 0x00FF_FFFF,
        dark: 0x00FF_FFFF,
    };
    let semi_transparent = TemplateColor::Custom {
        light: 0x40FF_FFFF,
        dark: 0x40FF_FFFF,
    };
    let cases = [
        (fully_transparent, Color::rgba(0x00FF_FFFF, 0x00)),
        (semi_transparent, Color::rgba(0x00FF_FFFF, 0x40)),
    ];
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let colors = theme(scheme).colors;
        for (background, raw_color) in cases {
            let expected_panel_fill = linear_srgb_over(raw_color, colors.surface);
            let expected_panel_ink = SurfaceInk::of(expected_panel_fill, &colors);
            let expected_action_fill = linear_srgb_over(raw_color, colors.raised);

            let mut nav = navigation();
            nav.background = Some(background);
            nav.action_strip = Some(strip(vec![Action {
                id: action_id(77),
                kind: ActionKind::Custom,
                title: Some("Go".to_owned()),
                icon: None,
                background: Some(background),
                enabled: true,
                flags: ActionFlags::default(),
            }]));
            let shown =
                Shown::in_scheme(Template::Navigation(nav), scheme, TemplateImages::default())?;

            let panel = shown.bounds(&Part::TurnPanel)?;
            let Some(drawn_panel_fill) = panel_fill(&shown, panel) else {
                panic!("{scheme:?} {background:?}: no panel fill");
            };
            assert!(
                (drawn_panel_fill.alpha() - 1.0).abs() < 1e-6
                    && colors_match(drawn_panel_fill, expected_panel_fill),
                "{scheme:?} {background:?}: panel fill {drawn_panel_fill:?} did not match opaque linear-sRGB composite {expected_panel_fill:?}"
            );
            let texts = text_colors_inside(&shown, panel);
            assert!(
                !texts.is_empty(),
                "{scheme:?} {background:?}: no panel texts"
            );
            for (text, color) in &texts {
                let gap = blended_lightness_gap(*color, drawn_panel_fill);
                assert!(
                    gap >= MINIMUM_LIGHTNESS_GAP,
                    "{scheme:?} {background:?}: panel text {text:?} color {color:?} lacks contrast over {drawn_panel_fill:?} (gap {gap})"
                );
            }
            assert!(
                texts
                    .iter()
                    .any(|(_, color)| *color == expected_panel_ink.ink),
                "{scheme:?} {background:?}: expected primary ink {:?} in {texts:?}",
                expected_panel_ink.ink
            );

            let button = shown.bounds(&Part::Action(action_id(77)))?;
            let Some(drawn_action_fill) = panel_fill(&shown, button) else {
                panic!("{scheme:?} {background:?}: no action fill");
            };
            assert!(
                (drawn_action_fill.alpha() - 1.0).abs() < 1e-6
                    && colors_match(drawn_action_fill, expected_action_fill),
                "{scheme:?} {background:?}: action fill {drawn_action_fill:?} did not match opaque linear-sRGB composite {expected_action_fill:?}"
            );
            let action_texts = text_colors_inside(&shown, button);
            let Some((_, action_ink)) = action_texts.iter().find(|(t, _)| t == "Go") else {
                panic!("{scheme:?} {background:?}: action title not drawn: {action_texts:?}");
            };
            assert_eq!(
                *action_ink,
                readable_ink(expected_action_fill, &colors),
                "{scheme:?} {background:?}"
            );
            assert!(
                blended_lightness_gap(*action_ink, drawn_action_fill) >= MINIMUM_LIGHTNESS_GAP,
                "{scheme:?} {background:?}: action ink {action_ink:?} lacks contrast over {drawn_action_fill:?}"
            );
        }
    }
    Ok(())
}
