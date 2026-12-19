// SPDX-License-Identifier: GPL-3.0-only
use std::iter::once;

use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Align, Axis, Color, Corners, Dp, Drawing, Icon, IconStyle, Modifier, NonNegativeDp, Point,
    Presence, Rect, RoundedRect, ScaleFactor, Semantics, SemanticsMode, Shape, Size, Transition,
    Ui, UnionMember, constant,
};
use librehup_screens_controls::motion::{GEOMETRY, PRESENCE, crossfading};
use librehup_screens_controls::{
    compose_centered, compose_icon, compose_line, icon_options, pill, state_layer,
};

use crate::copy;
use crate::island::{Island, across, filling, padding_along, sized};
use crate::metrics::{
    BACK_DISC, BELT, DISC, DISC_GLYPH, DISC_OVERLAP, LOCK_GLYPH, LOCK_LABEL_GAP, MARGIN, THICKNESS,
};
use crate::part::Part;
use crate::{BackButton, LauncherButton, TaskbarAction};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Outer {
    Start,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Disc {
    center: Dp,
    diameter: Dp,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct DiscPiece {
    length: Dp,
    launcher: Disc,
    back: Option<Disc>,
    split: Option<Dp>,
}

impl DiscPiece {
    fn new(back: BackButton) -> Self {
        let launcher_end = MARGIN + DISC;
        let launcher = Disc {
            center: MARGIN + DISC / 2.0,
            diameter: DISC,
        };
        match back {
            BackButton::Hidden => Self {
                length: launcher_end + MARGIN,
                launcher,
                back: None,
                split: None,
            },
            BackButton::Shown => {
                let back_start = launcher_end - DISC_OVERLAP;
                Self {
                    length: back_start + BACK_DISC + MARGIN,
                    launcher,
                    back: Some(Disc {
                        center: back_start + BACK_DISC / 2.0,
                        diameter: BACK_DISC,
                    }),
                    split: Some(launcher_end - DISC_OVERLAP / 2.0),
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Placement {
    axis: Axis,
    outer: Outer,
    length: Dp,
}

impl Placement {
    fn center(self, disc: Disc) -> Point {
        let along = match self.outer {
            Outer::Start => disc.center,
            Outer::End => self.length - disc.center,
        };
        let across = THICKNESS / 2.0;
        match self.axis {
            Axis::Horizontal => Point::new(along, across),
            Axis::Vertical => Point::new(across, along),
        }
    }

    fn square(self, disc: Disc, side: Dp) -> Rect {
        let center = self.center(disc);
        Rect::new(center.x - side / 2.0, center.y - side / 2.0, side, side)
    }

    fn circle(self, disc: Disc, margin: Dp) -> RoundedRect {
        let side = disc.diameter + margin * 2.0;
        RoundedRect::new(self.square(disc, side), Corners::all(side / 2.0))
    }
}

const BACK_GONE: ScaleFactor = constant!(ScaleFactor::try_new(0.5));

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum DiscShows {
    Launcher(LauncherButton),
    Back,
}

impl DiscShows {
    fn transition(self) -> Transition {
        match self {
            Self::Launcher(_) => Transition::new(GEOMETRY),
            Self::Back => {
                let gone = Presence::fade().scale(BACK_GONE);
                Transition::new(GEOMETRY)
                    .enter(gone)
                    .exit_with(gone, PRESENCE)
            }
        }
    }
}

struct DiscFace<A> {
    shows: DiscShows,
    part: Part,
    action: TaskbarAction<A>,
    label: &'static str,
    fill: Color,
    ink: Color,
    glyph: &'static Icon,
}

impl<A: Clone + 'static> Island<'_, A> {
    pub(crate) fn compose_discs(
        &self,
        ui: &mut Ui,
        axis: Axis,
        outer: Outer,
        back: BackButton,
        launcher: LauncherButton,
    ) {
        let piece = DiscPiece::new(back);
        let placement = Placement {
            axis,
            outer,
            length: piece.length,
        };
        let colors = self.theme.colors;
        let launcher_face = DiscFace {
            shows: DiscShows::Launcher(launcher),
            part: Part::LauncherDisc,
            action: TaskbarAction::Launcher(launcher),
            label: copy::launcher_label(launcher),
            fill: colors.launcher_button,
            ink: colors.on_surface,
            glyph: self.icons.launcher(launcher),
        };
        let back = DiscFace {
            shows: DiscShows::Back,
            part: Part::BackDisc,
            action: TaskbarAction::Back,
            label: copy::BACK,
            fill: colors.primary,
            ink: colors.on_primary,
            glyph: self.icons.back,
        };
        let line = || sized(axis, piece.length, THICKNESS);
        ui.stack(line(), |ui| {
            ui.canvas(Size::new(Dp::ZERO, Dp::ZERO), line(), move |drawing| {
                paint_belt(drawing, placement, piece, colors.belt);
            });
            ui.layout(axis, line(), |ui| {
                self.compose_disc_touch_targets(ui, axis, outer, piece, launcher);
            });
            self.compose_disc(ui, placement, piece.launcher, launcher_face);
            if let Some(disc) = piece.back {
                self.compose_disc(ui, placement, disc, back);
            }
        });
    }

    fn compose_disc_touch_targets(
        &self,
        ui: &mut Ui,
        axis: Axis,
        outer: Outer,
        piece: DiscPiece,
        launcher_button: LauncherButton,
    ) {
        let launcher_area = match piece.split {
            Some(split) => sized(axis, split, THICKNESS),
            None => Modifier::new().weight(1.0).then(across(axis, THICKNESS)),
        };
        let back = (piece.split).map(|_| {
            let rest = Modifier::new().weight(1.0).then(across(axis, THICKNESS));
            (Part::Back, TaskbarAction::Back, rest)
        });
        let launcher = (
            Part::Launcher,
            TaskbarAction::Launcher(launcher_button),
            launcher_area,
        );
        let mut targets: Vec<_> = once(launcher).chain(back).collect();
        if outer == Outer::End {
            targets.reverse();
        }
        for (part, action, area) in targets {
            self.compose_touch_target(ui, area.tag(part.tag()), action, true);
        }
    }

    pub(crate) fn compose_lock_indicator(
        &self,
        ui: &mut Ui,
        axis: Axis,
        outer: Outer,
        label: &str,
    ) {
        let colors = self.theme.colors;
        let visible_label = (!label.is_empty()).then_some(label);
        let container = padding_along(axis, MARGIN)
            .then(across(axis, THICKNESS))
            .tag(Part::LockIndicator.tag())
            .gap(LOCK_LABEL_GAP)
            .align_items(Align::Center)
            .semantics(Semantics {
                mode: SemanticsMode::ClearDescendants,
                name: visible_label.map(str::to_owned),
                ..Semantics::default()
            });
        let compose_disc = |ui: &mut Ui| {
            let disc = Modifier::new()
                .tag(Part::LockDisc.tag())
                .size(DISC, DISC)
                .clip(pill(DISC))
                .background(colors.launcher_button);
            compose_centered(ui, disc, |ui| {
                compose_icon(
                    ui,
                    self.icons.lock,
                    LOCK_GLYPH,
                    colors.on_surface_variant,
                    Modifier::new(),
                );
            });
        };
        let compose_label = |ui: &mut Ui, text: &str| {
            compose_line(
                ui,
                text.to_owned(),
                self.theme.typography.label_large.selected(),
                colors.on_surface_variant,
                Modifier::new().tag(Part::LockLabel.tag()),
            );
        };
        ui.layout(axis, container, |ui| match (axis, outer, visible_label) {
            (Axis::Horizontal, Outer::Start, Some(text)) => {
                compose_disc(ui);
                compose_label(ui, text);
            }
            (Axis::Horizontal, Outer::End, Some(text)) => {
                compose_label(ui, text);
                compose_disc(ui);
            }
            _ => compose_disc(ui),
        });
    }

    fn compose_disc(&self, ui: &mut Ui, placement: Placement, disc: Disc, face: DiscFace<A>) {
        let diameter = disc.diameter;
        let square = placement.square(disc, diameter);
        let button = Modifier::new()
            .tag(face.part.tag())
            .offset(square.x, square.y)
            .size(diameter, diameter)
            .clip(pill(diameter))
            .background(face.fill)
            .accessible_name(face.label)
            .then(state_layer(face.ink, pill(diameter)))
            .transition(face.shows.transition());
        let glyph = icon_options(DISC_GLYPH, IconStyle::Outlined);
        ui.button(button, self.taps.on(face.action), |ui| {
            compose_centered(ui, filling(), |ui| {
                let shown = Modifier::new().transition(crossfading());
                ui.key(face.shows, shown, |ui| {
                    ui.icon(face.glyph, glyph, Modifier::new().color(face.ink));
                });
            });
        });
    }
}

fn paint_belt(drawing: &mut Drawing<'_>, placement: Placement, piece: DiscPiece, belt: Color) {
    let discs = once(piece.launcher).chain(piece.back);
    let belted = discs.map(|disc| UnionMember::from(placement.circle(disc, BELT)));
    if let Some(shape) = Shape::union(belted, NonNegativeDp::ZERO) {
        drawing.fill(shape, belt);
    }
}
