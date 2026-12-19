// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Axis, Color, ColorScheme, Corners, Density, Dp, Insets, MOTION, Modifier, MotionPreference,
    Point, Radius, Rect, State, View, Viewport,
};
use librehup_screens_controls::{Taps, pill, whole};
use librehup_screens_test_support::{
    OutlineOnScreen, Screen, Wallpaper, fill_index_around, has_stroke_around, rects_nearly_equal,
};
use librehup_screens_theme::VehicleTheme;
use librehup_settings_core::{Side, TaskbarEdge};

use super::{MOTION_SETTLES_WITHIN, TestApp, TestError, TestResult, VEHICLE, settings, taskbar};
use crate::metrics::{DEPTH, MARGIN, THICKNESS};
use crate::part::Part;
use crate::{
    BackButton, IslandGlass, ScreenEdge, Taskbar, TaskbarDock, TaskbarFrame, TaskbarMenu,
    TaskbarMode, TaskbarState,
};

const MOTION_STEPS: [Duration; 4] = [
    Duration::from_millis(40),
    Duration::from_millis(60),
    Duration::from_millis(100),
    Duration::from_millis(160),
];

struct Anchored {
    screen: Screen,
    state: State<TaskbarState<TestApp>>,
    theme: VehicleTheme,
    compositions: Rc<Cell<usize>>,
}

impl Anchored {
    fn new(
        placement: (TaskbarEdge, Side),
        glass: IslandGlass,
        state: TaskbarState<TestApp>,
        motion: MotionPreference,
    ) -> Result<Self, TestError> {
        let state = State::new(state);
        let shown_state = state.clone();
        let compositions = Rc::new(Cell::new(0));
        let counted = Rc::clone(&compositions);
        let theme = VehicleTheme::vehicle(&Wallpaper::default().palettes(), ColorScheme::Light);
        let shown_theme = theme.clone();
        let taps = Taps::new(|_| {});
        let bar = Taskbar::new()?;
        let menu = TaskbarMenu::default();
        let edge = ScreenEdge::of(placement.0, placement.1);
        let view = View::new(lavashell_test_fixtures::facts(), move |ui| {
            counted.set(counted.get() + 1);
            shown_state.with(|state| {
                let compose_bar = |ui: &mut _| {
                    bar.compose(
                        ui,
                        TaskbarFrame {
                            theme: &shown_theme,
                            state,
                            menu: &menu,
                            taps: &taps,
                        },
                        settings(placement),
                        glass,
                    );
                };
                match edge {
                    ScreenEdge::Bottom => ui.layout(Axis::Vertical, whole(), |ui| {
                        ui.space(Modifier::new());
                        compose_bar(ui);
                    }),
                    ScreenEdge::Left => ui.layout(Axis::Horizontal, whole(), |ui| {
                        compose_bar(ui);
                        ui.space(Modifier::new());
                    }),
                    ScreenEdge::Right => ui.layout(Axis::Horizontal, whole(), |ui| {
                        ui.space(Modifier::new());
                        compose_bar(ui);
                    }),
                }
            });
        });
        view.provide(&MOTION, motion);
        let mut screen = Screen::new(view, Viewport::new(VEHICLE, Density::ONE));
        screen.advance(MOTION_SETTLES_WITHIN)?;
        Ok(Self {
            screen,
            state,
            theme,
            compositions,
        })
    }

    fn set_dock(&self, dock: TaskbarDock) {
        self.state.update(|state| {
            if let TaskbarMode::Interactive {
                dock: current_dock, ..
            } = &mut state.mode
            {
                *current_dock = dock;
            }
        });
    }

    fn compositions(&self) -> usize {
        self.compositions.get()
    }

    fn island(&self) -> Result<Rect, TestError> {
        Ok(self.screen.bounds(&Part::Island.tag())?)
    }

    fn part(&self, part: Part) -> Result<Rect, TestError> {
        Ok(self.screen.bounds(&part.tag())?)
    }

    fn island_outline(&self) -> Result<OutlineOnScreen, TestError> {
        let bounds = self.island()?;
        let fills = self.screen.fills_at_centre_of(&Part::Island.tag())?;
        let outline = fills
            .into_iter()
            .find(|fill| rects_nearly_equal(fill.outline.rect, bounds))
            .map(|fill| fill.outline);
        let Some(outline) = outline else {
            panic!("no glass fill matching island bounds {bounds:?}");
        };
        Ok(outline)
    }

    fn assert_floating_border(&self, island: Rect, context: &str) {
        let border = self.theme.colors.glass_border;
        let commands = self.screen.commands();
        assert!(
            has_stroke_around(&commands, island, border),
            "{context}: floating island should carry a 4-sided glass border"
        );
        assert!(
            self.screen
                .view()
                .bounds_of(&Part::TopBorder.tag())
                .is_none(),
            "{context}: floating island must not render the docked top hairline"
        );
    }

    fn assert_docked_top_border(&self, island: Rect, context: &str) -> TestResult {
        let border = self.theme.colors.glass_border;
        let commands = self.screen.commands();
        assert!(
            !has_stroke_around(&commands, island, border),
            "{context}: docked island must not carry a 4-sided glass border"
        );
        let hairline = self.part(Part::TopBorder)?;
        assert_eq!(
            hairline,
            Rect::new(island.x, island.y, island.width, Dp::new(1.0)),
            "{context}: docked top hairline should span the top edge of the island"
        );
        assert!(
            fill_index_around(&commands, hairline, border).is_some(),
            "{context}: docked top hairline should be painted in glass_border"
        );
        Ok(())
    }
}

fn floating_corners() -> Corners<Radius> {
    Corners::all(pill(THICKNESS)).into()
}

fn docked_corners() -> Corners<Radius> {
    Corners::all(Dp::ZERO).into()
}

fn assert_corners_close(actual: Corners<Radius>, expected: Corners<Radius>, context: &str) {
    let tolerance = 0.01;
    for (got, want) in actual.to_array().into_iter().zip(expected.to_array()) {
        assert!(
            (got.x - want.x).get().abs() <= tolerance && (got.y - want.y).get().abs() <= tolerance,
            "{context}: corners {actual:?} != {expected:?}"
        );
    }
}

struct PieceInsets {
    start: Dp,
    end: Dp,
    launcher_y: Dp,
    status_y: Dp,
}

impl PieceInsets {
    fn measure(bar: &Anchored, island: Rect, side: Side) -> Result<Self, TestError> {
        let launcher = bar.part(Part::Launcher)?;
        let status = bar.part(Part::Status)?;
        let (start_piece, end_piece) = match side {
            Side::Left => (launcher, status),
            Side::Right => (status, launcher),
        };
        Ok(Self {
            start: start_piece.x - island.x,
            end: (island.x + island.width) - (end_piece.x + end_piece.width),
            launcher_y: launcher.y - island.y,
            status_y: status.y - island.y,
        })
    }

    fn assert_locked(&self, bar: &Anchored, island: Rect, side: Side, context: &str) -> TestResult {
        let current = Self::measure(bar, island, side)?;
        let tolerance = 0.01;
        assert!(
            (current.start - self.start).get().abs() <= tolerance,
            "{context}: start piece inset {:?} drifted from {:?}",
            current.start,
            self.start
        );
        assert!(
            (current.end - self.end).get().abs() <= tolerance,
            "{context}: end piece inset {:?} drifted from {:?}",
            current.end,
            self.end
        );
        assert!(
            (current.launcher_y - self.launcher_y).get().abs() <= tolerance,
            "{context}: launcher y offset {:?} drifted from {:?}",
            current.launcher_y,
            self.launcher_y
        );
        assert!(
            (current.status_y - self.status_y).get().abs() <= tolerance,
            "{context}: status y offset {:?} drifted from {:?}",
            current.status_y,
            self.status_y
        );
        Ok(())
    }
}

fn sample_dock_transition(
    bar: &mut Anchored,
    target: TaskbarDock,
    side: Side,
    insets: &PieceInsets,
    context: &str,
) -> Result<Vec<OutlineOnScreen>, TestError> {
    let before = bar.compositions();
    bar.set_dock(target);
    let mut samples = Vec::with_capacity(MOTION_STEPS.len());
    for step in MOTION_STEPS {
        bar.screen.advance(step)?;
        let outline = bar.island_outline()?;
        assert_eq!(outline.rect.height, THICKNESS, "{context}");
        insets.assert_locked(bar, outline.rect, side, &format!("{context} {step:?}"))?;
        samples.push(outline);
    }
    assert_eq!(
        bar.compositions(),
        before + 1,
        "{context}: transition must not recompose during animation ticks"
    );
    bar.screen.advance(MOTION_SETTLES_WITHIN)?;
    assert_eq!(
        bar.compositions(),
        before + 1,
        "{context}: settling must not recompose"
    );
    Ok(samples)
}

fn assert_monotonic_ease_out(samples: &[OutlineOnScreen], target: TaskbarDock, context: &str) {
    let pill_radius = pill(THICKNESS);
    let (at_40, at_100) = (samples[0], samples[1]);
    assert!(
        at_40.rect.x > Dp::ZERO && at_40.rect.x < MARGIN,
        "{context}: {samples:?}"
    );
    assert!(
        at_40.corners.top_left.x > Dp::ZERO && at_40.corners.top_left.x < pill_radius,
        "{context}: {at_40:?}"
    );
    assert!(
        at_40.corners.bottom_left.x > Dp::ZERO && at_40.corners.bottom_left.x < pill_radius,
        "{context}: {at_40:?}"
    );
    match target {
        TaskbarDock::Docked => {
            for pair in samples.windows(2) {
                assert!(pair[1].rect.x <= pair[0].rect.x, "{context}: {samples:?}");
                assert!(pair[1].rect.y >= pair[0].rect.y, "{context}: {samples:?}");
                assert!(
                    pair[1].rect.width >= pair[0].rect.width,
                    "{context}: {samples:?}"
                );
                assert!(
                    pair[1].corners.top_left.x <= pair[0].corners.top_left.x,
                    "{context}: {samples:?}"
                );
                assert!(
                    pair[1].corners.bottom_left.x <= pair[0].corners.bottom_left.x,
                    "{context}: {samples:?}"
                );
            }
            assert!(
                MARGIN - at_100.rect.x > MARGIN * 0.5,
                "{context}: {at_100:?}"
            );
            assert!(
                pill_radius - at_100.corners.bottom_left.x > pill_radius * 0.5,
                "{context}: {at_100:?}"
            );
        }
        TaskbarDock::Floating => {
            for pair in samples.windows(2) {
                assert!(pair[1].rect.x >= pair[0].rect.x, "{context}: {samples:?}");
                assert!(pair[1].rect.y <= pair[0].rect.y, "{context}: {samples:?}");
                assert!(
                    pair[1].rect.width <= pair[0].rect.width,
                    "{context}: {samples:?}"
                );
                assert!(
                    pair[1].corners.top_left.x >= pair[0].corners.top_left.x,
                    "{context}: {samples:?}"
                );
                assert!(
                    pair[1].corners.bottom_left.x >= pair[0].corners.bottom_left.x,
                    "{context}: {samples:?}"
                );
            }
            assert!(at_100.rect.x > MARGIN * 0.5, "{context}: {at_100:?}");
            assert!(
                at_100.corners.bottom_left.x > pill_radius * 0.5,
                "{context}: {at_100:?}"
            );
        }
    }
}

#[test]
fn bottom_bar_docks_flush_with_smooth_transition_and_floats_back_up() -> TestResult {
    let floating_shape = floating_corners();
    let docked_shape = docked_corners();

    for side in [Side::Left, Side::Right] {
        for glass in [IslandGlass::Own, IslandGlass::Shared] {
            let context = format!("{side:?} {glass:?}");
            let mut bar = Anchored::new(
                (TaskbarEdge::Bottom, side),
                glass,
                taskbar(None, BackButton::Hidden)?,
                MotionPreference::Full,
            )?;

            let floating = bar.island()?;
            assert_eq!(floating.height, THICKNESS, "{context}");
            assert_eq!(floating.x, MARGIN, "{context}");
            assert_eq!(floating.width, VEHICLE.width - MARGIN * 2.0, "{context}");
            assert_eq!(
                floating.y + floating.height,
                VEHICLE.height - MARGIN,
                "{context}"
            );
            assert_corners_close(bar.island_outline()?.corners, floating_shape, &context);
            bar.assert_floating_border(floating, &context);

            let insets = PieceInsets::measure(&bar, floating, side)?;
            let dock_samples = sample_dock_transition(
                &mut bar,
                TaskbarDock::Docked,
                side,
                &insets,
                &format!("{context} dock"),
            )?;
            assert_monotonic_ease_out(&dock_samples, TaskbarDock::Docked, &context);

            let docked = bar.island()?;
            assert_eq!(docked.x, Dp::ZERO, "{context}");
            assert_eq!(docked.width, VEHICLE.width, "{context}");
            assert_eq!(docked.y, VEHICLE.height - THICKNESS, "{context}");
            assert_eq!(docked.height, THICKNESS, "{context}");
            assert_corners_close(bar.island_outline()?.corners, docked_shape, &context);
            bar.assert_docked_top_border(docked, &context)?;

            let float_samples = sample_dock_transition(
                &mut bar,
                TaskbarDock::Floating,
                side,
                &insets,
                &format!("{context} float"),
            )?;
            assert_monotonic_ease_out(&float_samples, TaskbarDock::Floating, &context);

            assert_eq!(bar.island()?, floating, "{context}");
            assert_corners_close(bar.island_outline()?.corners, floating_shape, &context);
            bar.assert_floating_border(floating, &context);
        }
    }
    Ok(())
}

#[test]
fn reduced_motion_docks_and_undocks_immediately() -> TestResult {
    let floating_shape = floating_corners();
    let docked_shape = docked_corners();
    for glass in [IslandGlass::Own, IslandGlass::Shared] {
        let context = format!("{glass:?}");
        let mut bar = Anchored::new(
            (TaskbarEdge::Bottom, Side::Left),
            glass,
            taskbar(None, BackButton::Hidden)?,
            MotionPreference::Reduced,
        )?;
        let floating = bar.island()?;

        bar.set_dock(TaskbarDock::Docked);
        bar.screen.frame()?;
        let docked = bar.island()?;
        assert_eq!(docked.x, Dp::ZERO, "{context}");
        assert_eq!(docked.width, VEHICLE.width, "{context}");
        assert_eq!(docked.y, VEHICLE.height - THICKNESS, "{context}");
        assert_eq!(docked.height, THICKNESS, "{context}");
        assert_corners_close(bar.island_outline()?.corners, docked_shape, &context);
        bar.assert_docked_top_border(docked, &context)?;

        bar.set_dock(TaskbarDock::Floating);
        bar.screen.frame()?;
        assert_eq!(bar.island()?, floating, "{context}");
        assert_corners_close(bar.island_outline()?.corners, floating_shape, &context);
        bar.assert_floating_border(floating, &context);
    }
    Ok(())
}

#[test]
fn side_rails_remain_floating_when_docked() -> TestResult {
    let pill_shape = floating_corners();
    for side in [Side::Left, Side::Right] {
        let mut bar = Anchored::new(
            (TaskbarEdge::Side, side),
            IslandGlass::Own,
            taskbar(None, BackButton::Hidden)?,
            MotionPreference::Full,
        )?;
        let floating = bar.island()?;
        assert_eq!(floating.width, THICKNESS, "{side:?}");
        assert_eq!(floating.y, MARGIN, "{side:?}");
        assert_eq!(floating.height, VEHICLE.height - MARGIN * 2.0, "{side:?}");
        assert_corners_close(
            bar.island_outline()?.corners,
            pill_shape,
            &format!("{side:?}"),
        );
        bar.assert_floating_border(floating, &format!("{side:?}"));

        bar.set_dock(TaskbarDock::Docked);
        bar.screen.advance(MOTION_SETTLES_WITHIN)?;

        assert_eq!(bar.island()?, floating, "{side:?}");
        assert_corners_close(
            bar.island_outline()?.corners,
            pill_shape,
            &format!("{side:?}"),
        );
        bar.assert_floating_border(floating, &format!("{side:?} docked"));
    }
    Ok(())
}

#[test]
fn covered_and_content_insets_reclaim_margin_only_when_bottom_bar_docks() {
    assert!(ScreenEdge::Bottom.docks(TaskbarDock::Docked));
    assert!(!ScreenEdge::Bottom.docks(TaskbarDock::Floating));
    assert!(!ScreenEdge::Left.docks(TaskbarDock::Docked));
    assert!(!ScreenEdge::Right.docks(TaskbarDock::Docked));

    assert_eq!(
        ScreenEdge::Bottom.covered(TaskbarDock::Floating),
        Insets {
            bottom: DEPTH,
            ..Insets::default()
        }
    );
    assert_eq!(
        ScreenEdge::Bottom.covered(TaskbarDock::Docked),
        Insets {
            bottom: THICKNESS,
            ..Insets::default()
        }
    );
    assert_eq!(
        ScreenEdge::Left.covered(TaskbarDock::Docked),
        Insets {
            left: DEPTH,
            ..Insets::default()
        }
    );
    assert_eq!(
        ScreenEdge::Right.covered(TaskbarDock::Docked),
        Insets {
            right: DEPTH,
            ..Insets::default()
        }
    );

    let (gap, margin) = (Dp::new(12.0), Dp::new(20.0));
    assert_eq!(
        ScreenEdge::Bottom.content_insets(TaskbarDock::Floating, gap, margin),
        Insets {
            bottom: THICKNESS + MARGIN + gap,
            ..Insets::all(margin)
        }
    );
    assert_eq!(
        ScreenEdge::Bottom.content_insets(TaskbarDock::Docked, gap, margin),
        Insets {
            bottom: THICKNESS + gap,
            ..Insets::all(margin)
        }
    );
    assert_eq!(
        ScreenEdge::Left.content_insets(TaskbarDock::Docked, gap, margin),
        ScreenEdge::Left.content_insets(TaskbarDock::Floating, gap, margin)
    );
    assert_eq!(
        ScreenEdge::Right.content_insets(TaskbarDock::Docked, gap, margin),
        ScreenEdge::Right.content_insets(TaskbarDock::Floating, gap, margin)
    );
}

fn top_border_alpha_at(bar: &Anchored, at: Point, border: Color) -> Option<f64> {
    let hairline_height = Dp::new(1.0);
    bar.screen
        .fills_at(at)
        .into_iter()
        .find(|fill| {
            fill.has_the_hue_of(border)
                && (fill.outline.rect.height - hairline_height).get().abs() <= 0.01
        })
        .map(|fill| fill.color.alpha())
}

fn assert_top_border_clipped_and_fading(
    bar: &Anchored,
    border: Color,
    context: &str,
) -> Result<f64, TestError> {
    let outline = bar.island_outline()?;
    assert!(
        outline.corners.top_left.x > Dp::new(2.0),
        "{context}: island corners should still be rounded: {outline:?}"
    );
    let y = outline.rect.y + Dp::new(0.5);
    let alpha = top_border_alpha_at(
        bar,
        Point::new(outline.rect.x + outline.rect.width * 0.5, y),
        border,
    );
    let Some(alpha) = alpha else {
        panic!("{context}: top border should be visible at center");
    };
    assert!(
        alpha > 0.0 && alpha < border.alpha(),
        "{context}: top border should fade mid-transition, got {alpha} (full {})",
        border.alpha()
    );
    assert_eq!(
        top_border_alpha_at(bar, Point::new(outline.rect.x + Dp::new(0.5), y), border),
        None,
        "{context}: top border must be clipped at rounded top-left corner"
    );
    assert_eq!(
        top_border_alpha_at(
            bar,
            Point::new(outline.rect.x + outline.rect.width - Dp::new(0.5), y),
            border,
        ),
        None,
        "{context}: top border must be clipped at rounded top-right corner"
    );
    Ok(alpha)
}

#[test]
fn docked_top_border_fades_and_clips_inside_island_corners_during_transition() -> TestResult {
    for glass in [IslandGlass::Own, IslandGlass::Shared] {
        let context = format!("{glass:?}");
        let mut bar = Anchored::new(
            (TaskbarEdge::Bottom, Side::Left),
            glass,
            taskbar(None, BackButton::Hidden)?,
            MotionPreference::Full,
        )?;
        let border = bar.theme.colors.glass_border;

        bar.set_dock(TaskbarDock::Docked);
        bar.screen.advance(Duration::from_millis(40))?;
        let dock_alpha_40 =
            assert_top_border_clipped_and_fading(&bar, border, &format!("{context} dock 40ms"))?;

        bar.screen.advance(Duration::from_millis(60))?;
        let dock_alpha_100 =
            assert_top_border_clipped_and_fading(&bar, border, &format!("{context} dock 100ms"))?;
        assert!(
            dock_alpha_100 > dock_alpha_40,
            "{context}: top border opacity should grow from {dock_alpha_40} to {dock_alpha_100}"
        );

        bar.screen.advance(MOTION_SETTLES_WITHIN)?;
        let docked = bar.island()?;
        bar.assert_docked_top_border(docked, &format!("{context} settled docked"))?;

        bar.set_dock(TaskbarDock::Floating);
        bar.screen.advance(Duration::from_millis(40))?;
        assert!(
            assert_top_border_clipped_and_fading(&bar, border, &format!("{context} float 40ms"))?
                > 0.0
        );

        bar.screen.advance(MOTION_SETTLES_WITHIN)?;
        let floating = bar.island()?;
        bar.assert_floating_border(floating, &format!("{context} settled floating"));
    }
    Ok(())
}
