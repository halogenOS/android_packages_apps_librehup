// SPDX-License-Identifier: GPL-3.0-only
use std::iter::successors;
use std::time::Duration;

use lavashell_components::UiExt;
use lavashell_core::animation::KeyframesError;
use lavashell_core::prelude::{
    Align, Animation, AnimationError, Color, Corners, Deferred, Dp, Drawing, Easing, Icon, Insets,
    Keyframe, Keyframes, Modifier, NodeRef, Playback, Radians, Rect, Repeat, Size, TEXT_SCALING,
    TextScaling, Ui,
};
use librehup_projection_api::{VehicleDisplay, VehicleScreen};
use librehup_screens_controls::{compose_icon, compose_text, pill};
use librehup_screens_theme::TypeStyle;
use librehup_wireless_transport::WirelessStage;

use crate::controls::{Device, outlined_disc};
use crate::copy;
use crate::metrics::{
    BROKEN_LINK, BROKEN_LINK_BOTTOM, DASH, DASH_GAP, HINT_END, HINT_TOP, LINE_CENTER, LINE_MINIMUM,
    LINE_VERTICAL, LINE_WIDTH, MARKER_LABEL_GAP, MARKER_TOP, OUTLINE, OVERVIEW_CORNERS,
    OVERVIEW_PADDING, SHORTEST_OVERVIEW, STAGE_DIVIDER, STAGE_DOT, STAGE_GAP, STAGE_GROUP_CORNERS,
    STAGE_LABEL_GAP, STAGE_MARK, STAGE_ROW, STAGE_ROW_END, STAGE_ROW_VERTICAL,
    VEHICLE_SCREEN_CAPTION, VEHICLE_SCREEN_HORIZONTAL, VEHICLE_SCREEN_ICON,
    VEHICLE_SCREEN_VERTICAL,
};
use crate::part::Part;
use crate::presentation::{Overview, StageProgress, stage_rows};

pub(crate) const LOADER_TURN: Duration = Duration::from_secs(1);

impl Device<'_> {
    pub(crate) fn overview_minimum_height(&self, ui: &Ui, overview: Overview) -> Dp {
        let scaling = ui.local(&TEXT_SCALING);
        let typography = self.theme.typography;
        let marker = self
            .theme
            .spacing
            .touch
            .max(scaled_line_height(typography.label_large, &scaling));
        let frame =
            (OVERVIEW_PADDING * 2.0 + MARKER_TOP + marker + LINE_MINIMUM).max(SHORTEST_OVERVIEW);
        match overview {
            Overview::VehicleNotReached => frame,
            Overview::NoVehiclePaired => {
                let hint_line = scaled_line_height(typography.body_medium, &scaling);
                let hint = HINT_TOP * 2.0 + hint_line;
                OVERVIEW_PADDING * 2.0 + MARKER_TOP + marker + LINE_MINIMUM.max(hint)
            }
            Overview::BrokenLink => frame + BROKEN_LINK + BROKEN_LINK_BOTTOM,
            Overview::Stages {
                stages,
                current,
                progress,
            } => {
                let stage_row = STAGE_ROW.max(
                    STAGE_ROW_VERTICAL * 2.0 + scaled_line_height(typography.label_large, &scaling),
                );
                let (waiting, reached) = stage_rows(stages, current, progress);
                let waiting_height: Dp = waiting.iter().map(|_| STAGE_DIVIDER + stage_row).sum();
                let reached_height: Dp = reached.iter().map(|_| stage_row).sum::<Dp>()
                    + reached.iter().skip(1).map(|_| STAGE_GAP).sum::<Dp>();
                let boundary_gap = if waiting.is_empty() {
                    Dp::ZERO
                } else {
                    STAGE_GAP
                };
                frame + waiting_height + boundary_gap + reached_height
            }
            Overview::VehicleReached { stages, screen, .. } => {
                let dots: Dp = stages.iter().map(|_| STAGE_ROW + STAGE_GAP).sum();
                let size_line = if screen.is_some() {
                    scaled_line_height(typography.headline_small, &scaling)
                } else {
                    Dp::ZERO
                };
                let caption_line = scaled_line_height(typography.label_medium, &scaling);
                let vehicle_screen = VEHICLE_SCREEN_VERTICAL * 2.0
                    + VEHICLE_SCREEN_ICON
                    + VEHICLE_SCREEN_CAPTION
                    + size_line
                    + caption_line;
                OVERVIEW_PADDING * 2.0 + vehicle_screen + STAGE_GAP + dots
            }
        }
    }

    pub(crate) fn compose_overview(&self, ui: &mut Ui, overview: Overview, sizing: Modifier) {
        let min_height = self.overview_minimum_height(ui, overview);
        self.compose_overview_card(ui, min_height, sizing, |ui| match overview {
            Overview::VehicleNotReached => self.compose_weighted_vehicle_not_reached(ui),
            Overview::NoVehiclePaired => {
                self.compose_expanding_body(
                    ui,
                    &Deferred::from(min_height),
                    Some(self.words.no_vehicle_paired),
                    |_| {},
                );
            }
            Overview::BrokenLink => {
                self.compose_expanding_body(ui, &Deferred::from(min_height), None, |ui| {
                    self.compose_broken_link(ui);
                });
            }
            Overview::Stages {
                stages,
                current,
                progress,
            } => {
                self.compose_expanding_body(ui, &Deferred::from(min_height), None, |ui| {
                    self.compose_stage_lists(ui, stages, current, progress);
                });
            }
            Overview::VehicleReached {
                stages,
                display,
                screen,
            } => self.compose_vehicle_reached(ui, stages, display, screen),
        });
    }

    pub(crate) fn compose_sized_overview(
        &self,
        ui: &mut Ui,
        overview: Overview,
        available: &Deferred<Dp>,
    ) {
        let min_height = self.overview_minimum_height(ui, overview);
        match overview {
            Overview::VehicleReached {
                stages,
                display,
                screen: Some(screen),
            } => {
                let height = available.map(move |room| room.max(min_height));
                self.compose_overview_card(ui, min_height, Modifier::new().height(height), |ui| {
                    self.compose_vehicle_reached(ui, stages, display, Some(screen));
                });
            }
            Overview::VehicleReached {
                stages,
                display,
                screen: None,
            } => {
                self.compose_overview_card(ui, min_height, Modifier::new(), |ui| {
                    self.compose_vehicle_reached_unbounded(ui, stages, display, available);
                });
            }
            Overview::VehicleNotReached => {
                self.compose_overview_card(ui, min_height, Modifier::new(), |ui| {
                    self.compose_expanding_body(ui, available, None, |_| {});
                });
            }
            Overview::NoVehiclePaired => {
                self.compose_overview_card(ui, min_height, Modifier::new(), |ui| {
                    self.compose_expanding_body(
                        ui,
                        available,
                        Some(self.words.no_vehicle_paired),
                        |_| {},
                    );
                });
            }
            Overview::BrokenLink => {
                self.compose_overview_card(ui, min_height, Modifier::new(), |ui| {
                    self.compose_expanding_body(ui, available, None, |ui| {
                        self.compose_broken_link(ui);
                    });
                });
            }
            Overview::Stages {
                stages,
                current,
                progress,
            } => {
                self.compose_overview_card(ui, min_height, Modifier::new(), |ui| {
                    self.compose_expanding_body(ui, available, None, |ui| {
                        self.compose_stage_lists(ui, stages, current, progress);
                    });
                });
            }
        }
    }

    fn compose_overview_card(
        &self,
        ui: &mut Ui,
        min_height: Dp,
        sizing: Modifier,
        content: impl FnOnce(&mut Ui),
    ) {
        let card = sizing
            .tag(Part::Overview.tag())
            .fill_max_width()
            .min_size(Dp::ZERO, min_height)
            .clip(OVERVIEW_CORNERS)
            .background(self.theme.colors.surface_container_lowest)
            .padding(OVERVIEW_PADDING);
        ui.column(card, content);
    }

    fn compose_vehicle_marker(&self, ui: &mut Ui, modifier: Modifier) {
        let (colors, typography) = (self.theme.colors, self.theme.typography);
        let (icon, marker) = (self.theme.spacing.icon, self.theme.spacing.touch);
        let marker_row = modifier
            .insets(Insets {
                top: MARKER_TOP,
                left: on_line(marker),
                ..Insets::default()
            })
            .align_items(Align::Center)
            .gap(MARKER_LABEL_GAP);
        ui.row(marker_row, |ui| {
            let ring = outlined_disc(icon, marker, colors.outline_variant);
            compose_icon(ui, self.icons.vehicle, icon, colors.outline, ring);
            compose_text(
                ui,
                self.words.vehicle,
                typography.label_large,
                colors.outline,
                Modifier::new(),
            );
        });
    }

    fn compose_weighted_vehicle_not_reached(&self, ui: &mut Ui) {
        let column = Modifier::new().weight(1.0).fill_max_width();
        ui.column(column, |ui| {
            self.compose_vehicle_marker(ui, Modifier::new());
            let line_area = Modifier::new()
                .weight(1.0)
                .fill_max_width()
                .min_size(Dp::ZERO, LINE_MINIMUM);
            ui.stack(line_area, |ui| {
                self.compose_dashed_line(ui, Modifier::new().padding_xy(Dp::ZERO, LINE_VERTICAL));
            });
        });
    }

    fn compose_expanding_body(
        &self,
        ui: &mut Ui,
        available: &Deferred<Dp>,
        hint: Option<&str>,
        below: impl FnOnce(&mut Ui),
    ) {
        let (colors, typography) = (self.theme.colors, self.theme.typography);
        let marker = self.theme.spacing.touch;
        let (marker_ref, below_ref) = (NodeRef::new(), NodeRef::new());
        let line_target = available
            .zip(&marker_ref.height())
            .zip(&below_ref.height())
            .map(|((room, top), bottom)| {
                (room - OVERVIEW_PADDING * 2.0 - top - bottom).max(LINE_MINIMUM)
            });
        self.compose_vehicle_marker(ui, Modifier::new().node_ref(&marker_ref).fill_max_width());
        ui.stack(Modifier::new().fill_max_width(), |ui| {
            if let Some(hint) = hint {
                let hint_ref = NodeRef::new();
                let dashed_height = line_target
                    .clone()
                    .zip(&hint_ref.height())
                    .map(|(target, hint_h)| target.max(hint_h));
                self.compose_dashed_line(
                    ui,
                    Modifier::new()
                        .height(dashed_height)
                        .padding_xy(Dp::ZERO, LINE_VERTICAL),
                );
                let text_box =
                    Modifier::new()
                        .node_ref(&hint_ref)
                        .fill_max_width()
                        .insets(Insets {
                            top: HINT_TOP,
                            right: HINT_END,
                            bottom: HINT_TOP,
                            left: on_line(marker) + marker + MARKER_LABEL_GAP,
                        });
                compose_text(
                    ui,
                    hint,
                    typography.body_medium,
                    colors.on_surface_variant,
                    text_box,
                );
            } else {
                self.compose_dashed_line(
                    ui,
                    Modifier::new()
                        .height(line_target)
                        .padding_xy(Dp::ZERO, LINE_VERTICAL),
                );
            }
        });
        ui.column(Modifier::new().node_ref(&below_ref).fill_max_width(), below);
    }

    fn compose_stage_lists(
        &self,
        ui: &mut Ui,
        stages: &[WirelessStage],
        current: WirelessStage,
        progress: StageProgress,
    ) {
        let (waiting, reached) = stage_rows(stages, current, progress);
        let has_waiting = !waiting.is_empty();
        for stage in waiting {
            self.compose_stage_row(ui, stage, StageProgress::Waiting);
        }
        if has_waiting {
            ui.spacer(Dp::ZERO, STAGE_GAP, Modifier::new());
        }
        let group = Modifier::new()
            .fill_max_width()
            .clip(STAGE_GROUP_CORNERS)
            .gap(STAGE_GAP);
        ui.column(group, |ui| {
            for (stage, shown) in reached {
                self.compose_stage_row(ui, stage, shown);
            }
        });
    }

    fn compose_vehicle_reached_unbounded(
        &self,
        ui: &mut Ui,
        stages: &[WirelessStage],
        display: VehicleDisplay,
        available: &Deferred<Dp>,
    ) {
        let dots: Dp = stages.iter().map(|_| STAGE_ROW + STAGE_GAP).sum();
        let screen_ref = NodeRef::new();
        let passed_height = available
            .zip(&screen_ref.height())
            .map(move |(room, frame)| {
                (room - OVERVIEW_PADDING * 2.0 - frame - STAGE_GAP).max(dots)
            });
        let group = Modifier::new()
            .fill_max_width()
            .clip(STAGE_GROUP_CORNERS)
            .gap(STAGE_GAP)
            .align_items(Align::Center);
        ui.column(group, |ui| {
            let dummy_room = NodeRef::new();
            self.compose_vehicle_screen(
                ui,
                display,
                None,
                &dummy_room,
                dots + STAGE_GAP,
                Some(&screen_ref),
            );
            self.compose_passed_stages(ui, stages, Modifier::new().height(passed_height));
        });
    }

    fn compose_passed_stages(&self, ui: &mut Ui, stages: &[WirelessStage], sizing: Modifier) {
        let colors = self.theme.colors;
        let passed = sizing.fill_max_width().background(colors.primary_container);
        ui.stack(passed, |ui| {
            self.compose_passed_line(ui);
            let column = Modifier::new().fill_max_height().gap(STAGE_GAP);
            ui.column(column, |ui| {
                ui.space(Modifier::new());
                for _ in stages {
                    let dot = Modifier::new()
                        .height(STAGE_ROW)
                        .insets(start(on_line(STAGE_DOT)))
                        .align_items(Align::Center);
                    ui.row(dot, |ui| {
                        let disc = Modifier::new()
                            .clip(pill(STAGE_DOT))
                            .background(colors.primary);
                        ui.spacer(STAGE_DOT, STAGE_DOT, disc);
                    });
                }
            });
        });
    }

    fn compose_dashed_line(&self, ui: &mut Ui, modifier: Modifier) {
        let color = self.theme.colors.outline_variant;
        let canvas = modifier
            .insets(start(on_line(LINE_WIDTH)))
            .fill_max_height();
        ui.canvas(
            Size::new(LINE_WIDTH, Dp::ZERO),
            canvas,
            move |drawing: &mut Drawing<'_>| {
                let Size { width, height } = drawing.size();
                let period = DASH + DASH_GAP;
                let tops = successors(Some(Dp::ZERO), |top| Some(*top + period));
                for top in tops.take_while(|top| *top < height) {
                    let dash = Rect::new(Dp::ZERO, top, width, DASH.min(height - top));
                    drawing.fill(dash, color);
                }
            },
        );
    }

    fn compose_passed_line(&self, ui: &mut Ui) {
        let line = Modifier::new()
            .insets(start(on_line(LINE_WIDTH)))
            .fill_max_height()
            .background(self.theme.colors.primary);
        ui.spacer(LINE_WIDTH, Dp::ZERO, line);
    }

    fn compose_broken_link(&self, ui: &mut Ui) {
        let mark = Modifier::new().insets(Insets {
            left: on_line(BROKEN_LINK),
            bottom: BROKEN_LINK_BOTTOM,
            ..Insets::default()
        });
        let color = self.theme.colors.error;
        compose_icon(ui, self.icons.broken_link, BROKEN_LINK, color, mark);
    }

    fn compose_stage_row(&self, ui: &mut Ui, stage: WirelessStage, progress: StageProgress) {
        let colors = self.theme.colors;
        let icon = self.theme.spacing.icon;
        let (container, content) = match progress {
            StageProgress::Waiting => (None, colors.outline),
            StageProgress::Running => (Some(colors.primary), colors.on_primary),
            StageProgress::Done => (Some(colors.primary_container), colors.on_primary_container),
            StageProgress::Failed => (Some(colors.error_container), colors.on_error_container),
        };
        if container.is_none() {
            let divider = Modifier::new()
                .fill_max_width()
                .background(colors.surface_container_high);
            ui.spacer(Dp::ZERO, STAGE_DIVIDER, divider);
        }
        let row = Modifier::new()
            .tag(Part::Stage(stage).tag())
            .fill_max_width()
            .min_size(Dp::ZERO, STAGE_ROW);
        let row = match container {
            Some(fill) => row.background(fill),
            None => row,
        };
        let row = row
            .insets(Insets {
                top: STAGE_ROW_VERTICAL,
                right: STAGE_ROW_END,
                bottom: STAGE_ROW_VERTICAL,
                left: on_line(icon),
            })
            .align_items(Align::Center)
            .gap(STAGE_LABEL_GAP);
        ui.row(row, |ui| {
            compose_icon(ui, self.icons.stage(stage), icon, content, Modifier::new());
            let label = Modifier::new().weight(1.0);
            let style = self.theme.typography.label_large;
            compose_text(
                ui,
                copy::stage_label(self.words, stage),
                style,
                content,
                label,
            );
            match progress {
                StageProgress::Waiting => {}
                StageProgress::Running => {
                    let loader = Loader {
                        icon: self.icons.loader,
                        turn: self.loader_turn,
                    };
                    loader.compose(ui, icon, content);
                }
                StageProgress::Done => {
                    compose_icon(ui, self.icons.done, STAGE_MARK, content, Modifier::new());
                }
                StageProgress::Failed => {
                    compose_icon(ui, self.icons.failed, STAGE_MARK, content, Modifier::new());
                }
            }
        });
    }

    fn compose_vehicle_reached(
        &self,
        ui: &mut Ui,
        stages: &[WirelessStage],
        display: VehicleDisplay,
        screen: Option<VehicleScreen>,
    ) {
        let room = NodeRef::new();
        let group = Modifier::new()
            .fill_max_width()
            .fill_max_height()
            .clip(STAGE_GROUP_CORNERS)
            .gap(STAGE_GAP)
            .align_items(Align::Center);
        ui.column(group, |ui| {
            let probe = Modifier::new()
                .out_of_flow()
                .fill_max_width()
                .fill_max_height()
                .node_ref(&room);
            ui.spacer(Dp::ZERO, Dp::ZERO, probe);
            let dots: Dp = stages.iter().map(|_| STAGE_ROW + STAGE_GAP).sum();
            self.compose_vehicle_screen(ui, display, screen, &room, dots + STAGE_GAP, None);
            self.compose_passed_stages(ui, stages, Modifier::new().weight(1.0));
        });
    }

    fn compose_vehicle_screen(
        &self,
        ui: &mut Ui,
        display: VehicleDisplay,
        screen: Option<VehicleScreen>,
        room: &NodeRef,
        below: Dp,
        screen_ref: Option<&NodeRef>,
    ) {
        let (colors, typography) = (self.theme.colors, self.theme.typography);
        let top = STAGE_GROUP_CORNERS;
        let corners = Corners::new(top, top, Dp::ZERO, Dp::ZERO);
        let frame = Modifier::new().tag(Part::VehicleScreen.tag());
        let frame = match screen_ref {
            Some(node_ref) => frame.node_ref(node_ref),
            None => frame,
        };
        let frame = match screen {
            Some(screen) => {
                let ratio = screen.aspect_ratio();
                let fitted = room.size().map(move |room| fit(room, below, ratio));
                frame.size(
                    fitted.map(|size| size.width),
                    fitted.map(|size| size.height),
                )
            }
            None => frame.fill_max_width(),
        };
        let (frame, ink) = match display {
            VehicleDisplay::Device => (
                frame.clip(corners).background(colors.primary),
                colors.on_primary,
            ),
            VehicleDisplay::OwnScreen => (
                frame.border(colors.outline, OUTLINE, corners),
                colors.on_surface_variant,
            ),
        };
        let frame = frame.padding_xy(VEHICLE_SCREEN_HORIZONTAL, VEHICLE_SCREEN_VERTICAL);
        ui.column(frame, |ui| {
            compose_icon(
                ui,
                self.icons.vehicle,
                VEHICLE_SCREEN_ICON,
                ink,
                Modifier::new(),
            );
            ui.space(Modifier::new().min_size(Dp::ZERO, VEHICLE_SCREEN_CAPTION));
            if let Some(screen) = screen {
                let size = copy::vehicle_screen_size(self.words, screen);
                compose_text(ui, size, typography.headline_small, ink, Modifier::new());
            }
            let caption = typography.label_medium;
            compose_text(ui, self.words.vehicle_screen, caption, ink, Modifier::new());
        });
    }
}

fn scaled_line_height(style: TypeStyle, scaling: &TextScaling) -> Dp {
    style
        .line_height_under(scaling)
        .unwrap_or_else(|| scaling.to_dp(style.size))
}

fn fit(room: Size, below: Dp, ratio: f64) -> Size {
    let height = (room.width / ratio).min(room.height - below).max(Dp::ZERO);
    Size::new(height * ratio, height)
}

fn on_line(side: Dp) -> Dp {
    LINE_CENTER - side / 2.0
}

fn start(gap: Dp) -> Insets {
    Insets {
        left: gap,
        ..Insets::default()
    }
}

pub(crate) fn loader_turn() -> Result<Keyframes<Radians>, KeyframesError> {
    Keyframes::new([
        Keyframe::new(Duration::ZERO, Radians::ZERO).easing(Easing::Linear),
        Keyframe::new(LOADER_TURN, Radians::TAU),
    ])
}

struct Loader<'a> {
    icon: &'static Icon,
    turn: &'a Keyframes<Radians>,
}

impl Loader<'_> {
    fn compose(&self, ui: &mut Ui, side: Dp, color: Color) {
        let remembered = ui.state("loader-turn", || None::<Animation<Radians>>);
        let angle = match remembered.peek() {
            Some(angle) => angle,
            None => match self.start_turning(ui) {
                Ok(angle) => {
                    remembered.set(Some(angle.clone()));
                    angle
                }
                Err(error) => {
                    ui.fail(error);
                    return;
                }
            },
        };
        compose_icon(
            ui,
            self.icon,
            side,
            color,
            Modifier::new().animated_rotation(angle),
        );
    }

    fn start_turning(&self, ui: &Ui) -> Result<Animation<Radians>, AnimationError> {
        let angle = ui.motion().animation(Radians::ZERO)?;
        let forever = Playback {
            repeat: Repeat::Forever,
            ..Playback::default()
        };
        angle.play(self.turn.clone(), forever);
        Ok(angle)
    }
}
