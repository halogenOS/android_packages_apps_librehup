// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::UiExt;
use lavashell_core::prelude::{Align, Color, Dp, Modifier, Ui};
use librehup_screens_controls::{compose_centered, compose_icon, compose_line, pill, whole};
use librehup_templated_apps::{
    Lane, Maneuver, ManeuverKind, ShownDistance, Step, TemplateColor, TravelEstimate,
};

use crate::draw::{
    Draw, IconRole, SurfaceInk, composite_over, oklab_distance, oklab_lightness_gap,
};
use crate::metrics::{DISTANCE, LANE, MANEUVER, MANEUVER_GLYPH, ROAD};
use crate::part::Part;

const PRIMARY_BLEND_LIGHTNESS_GAP: f64 = 0.20;
const PRIMARY_BLEND_DISTANCE: f64 = 0.22;

pub(crate) struct Turn<'a> {
    pub step: &'a Step,
    pub distance: Option<ShownDistance>,
    pub next: Option<&'a Step>,
    pub arrival: Option<&'a TravelEstimate>,
}

#[derive(Clone, Copy)]
enum ManeuverPlace {
    Disc,
    Line,
}

impl Draw<'_> {
    pub(crate) fn turn(&self, ui: &mut Ui, turn: &Turn<'_>, surface: SurfaceInk) {
        let (spacing, typography) = (self.theme.spacing, self.theme.typography);
        let column = Modifier::new().fill_max_width().gap(spacing.gap);
        ui.column(column, |ui| {
            let first = (Modifier::new().fill_max_width())
                .gap(spacing.gap)
                .align_items(Align::Center);
            ui.row(first, |ui| {
                self.maneuver(
                    ui,
                    turn.step.maneuver.as_ref(),
                    ManeuverPlace::Disc,
                    surface,
                );
                ui.column(Modifier::new().weight(1.0), |ui| {
                    let distance =
                        (turn.distance).and_then(|distance| self.text.distance(distance));
                    if let Some(distance) = distance {
                        compose_line(ui, distance, DISTANCE, surface.ink, Modifier::new());
                    }
                    if let Some(road) = shown_road(turn.step) {
                        compose_line(ui, road.to_owned(), ROAD, surface.ink, Modifier::new());
                    }
                });
            });
            if let Some(image) = &turn.step.lanes_image {
                ui.stack(Modifier::new().tag(Part::Lanes.tag()), |ui| {
                    self.icon(
                        ui,
                        image,
                        LANE * 2.0,
                        IconRole::Glyph,
                        surface.background,
                        surface.ink,
                    );
                });
            } else if !turn.step.lanes.is_empty() {
                self.lanes(ui, &turn.step.lanes, surface);
            }
            if let Some(next) = turn.next {
                let then = (Modifier::new().tag(Part::NextStep.tag()))
                    .fill_max_width()
                    .gap(spacing.gap / 2.0)
                    .align_items(Align::Center);
                let style = typography.body_large;
                ui.row(then, |ui| {
                    compose_line(
                        ui,
                        self.text.words.then,
                        style,
                        surface.muted,
                        Modifier::new(),
                    );
                    self.maneuver(ui, next.maneuver.as_ref(), ManeuverPlace::Line, surface);
                    if let Some(road) = shown_road(next) {
                        compose_line(
                            ui,
                            road.to_owned(),
                            style,
                            surface.muted,
                            Modifier::new().weight(1.0),
                        );
                    }
                });
            }
            if let Some(arrival) = turn.arrival {
                self.arrival(ui, arrival, surface);
            }
        });
    }

    pub(crate) fn arrival(&self, ui: &mut Ui, estimate: &TravelEstimate, surface: SurfaceInk) {
        let typography = self.theme.typography;
        let line = self.text.estimate(estimate, self.hour_cycle);
        if line.is_empty() {
            return;
        }
        let ink = estimate
            .remaining_time_color
            .filter(|color| *color != TemplateColor::Default)
            .map_or(surface.ink, |color| {
                surface.readable_or_ink(self.color_or(color, surface.ink))
            });
        let arrival = Modifier::new().tag(Part::Arrival.tag());
        compose_line(ui, line, typography.title_medium, ink, arrival);
    }

    fn maneuver(
        &self,
        ui: &mut Ui,
        maneuver: Option<&Maneuver>,
        place: ManeuverPlace,
        surface: SurfaceInk,
    ) {
        let colors = self.theme.colors;
        let (side, glyph_side, icon_bg, ink, modifier) = match place {
            ManeuverPlace::Disc => {
                let primary_blends = oklab_lightness_gap(colors.primary, surface.background)
                    < PRIMARY_BLEND_LIGHTNESS_GAP
                    && oklab_distance(colors.primary, surface.background) < PRIMARY_BLEND_DISTANCE;
                let (disc_bg, disc_ink) = if primary_blends {
                    (surface.ink.with_alpha(0.16), surface.ink)
                } else {
                    (colors.primary, colors.on_primary)
                };
                let icon_bg = composite_over(disc_bg, surface.background);
                (
                    MANEUVER,
                    MANEUVER_GLYPH,
                    icon_bg,
                    disc_ink,
                    (Modifier::new().tag(Part::Maneuver.tag()))
                        .clip(pill(MANEUVER))
                        .background(disc_bg),
                )
            }
            ManeuverPlace::Line => {
                let side = self.theme.spacing.icon;
                (
                    side,
                    side,
                    surface.background,
                    surface.muted,
                    Modifier::new(),
                )
            }
        };
        ui.stack(modifier.size(side, side), |ui| {
            compose_centered(ui, whole(), |ui| match maneuver {
                Some(Maneuver {
                    icon: Some(icon), ..
                }) => self.icon(ui, icon, glyph_side, IconRole::Glyph, icon_bg, ink),
                Some(Maneuver { kind, icon: None }) => {
                    self.maneuver_glyph(ui, *kind, glyph_side, ink);
                }
                None => self.maneuver_glyph(ui, ManeuverKind::Unknown, glyph_side, ink),
            });
        });
    }

    fn maneuver_glyph(&self, ui: &mut Ui, kind: ManeuverKind, side: Dp, ink: Color) {
        compose_icon(ui, self.icons.maneuver(kind), side, ink, Modifier::new());
    }

    fn lanes(&self, ui: &mut Ui, lanes: &[Lane], surface: SurfaceInk) {
        let (lit, dim) = (surface.ink, surface.muted);
        let height = LANE * 1.5;
        let strip = (Modifier::new().tag(Part::Lanes.tag()))
            .fill_max_width()
            .height(height)
            .clip(pill(height))
            .background(surface.ink.with_alpha(0.12))
            .align_items(Align::Center);
        ui.row(strip, |ui| {
            for lane in lanes {
                let way = (lane.directions.iter())
                    .find(|direction| direction.recommended)
                    .or_else(|| lane.directions.first());
                let ink = if lane.is_recommended() { lit } else { dim };
                compose_centered(ui, Modifier::new().weight(1.0).fill_max_height(), |ui| {
                    if let Some(way) = way {
                        compose_icon(ui, self.icons.lane(way.shape), LANE, ink, Modifier::new());
                    }
                });
            }
        });
    }
}

fn shown_road(step: &Step) -> Option<&str> {
    step.road.as_deref().or(step.cue.as_deref())
}
