// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::UiExt;
use lavashell_core::constant;
use lavashell_core::prelude::{
    Align, Backdrop, BoundsMotion, Color, Deferred, Dp, Glass, Insets, Key, Material, Modifier,
    NodeRef, NonNegative, NonNegativeDp, NumberError, Point, Presence, Rect, Role, Semantics,
    SemanticsMode, Shortcut, Size, Stroke, Transition, Tween, Ui,
};
use lavashell_core::ui::Bounds;
use librehup_screens_theme::VehicleTheme;

use crate::{STATE_CHANGE, pill, whole};

const GLASS_DISPERSION: NonNegativeDp = constant!(NonNegativeDp::try_new(Dp::new(0.5)));
const GLASS_RIM: NonNegative = constant!(NonNegative::try_new(0.24));
const GLASS_BORDER_WIDTH: NonNegativeDp = constant!(NonNegativeDp::try_new(Dp::new(1.0)));

/// # Errors
/// Returns an error when `blur` is negative or not finite.
pub const fn menu_backdrop(blur: Dp, refraction: NonNegativeDp) -> Result<Backdrop, NumberError> {
    Backdrop::glass(
        blur,
        Glass {
            refraction,
            dispersion: GLASS_DISPERSION,
            rim: GLASS_RIM,
        },
    )
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MenuRun {
    FromDiscStart,
    TowardMiddle,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MenuSide {
    Above,
    Below,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuStyle {
    pub post: Dp,
    pub post_width: Dp,
    pub fuse: Dp,
    pub radius: Dp,
    pub padding: Dp,
    pub margin: Dp,
    pub disc_column: Dp,
    pub backdrop: Backdrop,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnchoredPlate {
    pub plate: Rect,
    pub post: Point,
    pub disc: Point,
    pub side: MenuSide,
}

#[must_use]
pub fn place_anchored_plate(
    disc: Rect,
    bounds: Rect,
    plate_size: Size,
    run: MenuRun,
    style: MenuStyle,
) -> AnchoredPlate {
    let min_x = bounds.x + style.margin;
    let max_x = (bounds.x + bounds.width - style.margin - plate_size.width).max(min_x);
    let min_y = bounds.y + style.margin;

    let above_y = disc.y - style.post - plate_size.height;
    let (side, y) = if above_y >= min_y {
        (MenuSide::Above, above_y)
    } else {
        (MenuSide::Below, disc.y + disc.height + style.post)
    };

    let disc_center_x = disc.x + disc.width / 2.0;
    let bounds_center_x = bounds.x + bounds.width / 2.0;
    let runs_right = match run {
        MenuRun::FromDiscStart => true,
        MenuRun::TowardMiddle => disc_center_x <= bounds_center_x,
    };
    let raw_x = if runs_right {
        disc_center_x - style.disc_column / 2.0
    } else {
        disc_center_x + style.disc_column / 2.0 - plate_size.width
    };
    let x = raw_x.clamp(min_x, max_x);
    let plate = Rect::new(x, y, plate_size.width, plate_size.height);
    let post_x = disc_center_x - style.post_width / 2.0;
    let post_y = match side {
        MenuSide::Above => plate.y + plate.height,
        MenuSide::Below => disc.y + disc.height,
    };
    AnchoredPlate {
        plate,
        post: Point::new(post_x, post_y),
        disc: disc.origin(),
        side,
    }
}

pub struct AnchoredMenu<'a> {
    pub theme: &'a VehicleTheme,
    pub disc: &'a NodeRef,
    pub bounds: &'a NodeRef,
    pub disc_diameter: Dp,
    pub run: MenuRun,
    pub style: MenuStyle,
    pub clip_corners: Dp,
    pub veil_tag: String,
    pub veil_color: Color,
    pub plate_tag: String,
}

pub fn compose_anchored_menu(
    ui: &mut Ui,
    menu: AnchoredMenu<'_>,
    on_close: impl Fn() + Clone + 'static,
    disc_face: impl FnOnce(&mut Ui),
    choices: impl FnOnce(&mut Ui),
) {
    let AnchoredMenu {
        theme,
        disc,
        bounds,
        disc_diameter,
        run,
        style,
        clip_corners,
        veil_tag,
        veil_color,
        plate_tag,
    } = menu;
    let layer = whole().modal().semantics(Semantics {
        role: Some(Role::Menu),
        ..Semantics::default()
    });
    ui.stack(layer, |ui| {
        let escaping = on_close.clone();
        ui.on_shortcut(Shortcut::key(Key::Escape), escaping);
        let veil = whole()
            .tag(veil_tag)
            .clip(clip_corners)
            .background(veil_color)
            .transition(menu_presence())
            .on_activate(move |_| on_close())
            .focusable(false)
            .semantics(Semantics {
                mode: SemanticsMode::Hidden,
                ..Semantics::default()
            });
        ui.stack(veil, |_| {});

        let plate_node = NodeRef::new();
        let plate_size: Deferred<Size, Bounds> = plate_node.size().into();
        let placed = (disc.bounds().zip(&bounds.bounds()).zip(&plate_size)).map(
            move |((disc, bounds), size)| place_anchored_plate(disc, bounds, size, run, style),
        );
        let plate_at = placed.clone().map(|placed| placed.plate.origin());
        let post_at = placed.clone().map(|placed| placed.post);
        let disc_at = placed.map(|placed| placed.disc);

        let glass = menu_glass(theme, style);
        let group = whole()
            .clip(clip_corners)
            .material_group(glass, style.fuse)
            .transition(menu_presence());
        ui.stack(group, |ui| {
            ui.stack(
                Modifier::new()
                    .size(disc_diameter, disc_diameter)
                    .position(disc_at)
                    .island(pill(disc_diameter)),
                disc_face,
            );
            ui.spacer(
                style.post_width,
                style.post,
                Modifier::new().position(post_at).island(Dp::ZERO),
            );
            let plate = Modifier::new()
                .node_ref(&plate_node)
                .position(plate_at)
                .tag(plate_tag)
                .island(style.radius)
                .clip(style.radius)
                .insets(Insets::all(style.padding))
                .align_items(Align::Center);
            ui.row(plate, choices);
        });
    });
}

fn menu_glass(theme: &VehicleTheme, style: MenuStyle) -> Material {
    let colors = theme.colors;
    let border = Stroke::solid(colors.glass_border, GLASS_BORDER_WIDTH);
    let glass = Material::new(colors.glass)
        .backdrop(style.backdrop)
        .border(border);
    theme.elevation().floating(glass)
}

fn menu_presence() -> Transition {
    Transition {
        bounds: BoundsMotion::Instant,
        ..Transition::new(Tween::new(STATE_CHANGE))
            .enter(Presence::fade())
            .exit(Presence::fade())
    }
}
