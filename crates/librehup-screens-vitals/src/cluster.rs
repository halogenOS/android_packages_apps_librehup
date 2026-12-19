// SPDX-License-Identifier: GPL-3.0-only
mod card;
mod compass;
mod dials;
mod gear;
mod layout;
mod legend;
mod motion;
mod paint;
mod palette;
mod pills;
mod scene;
mod vehicle;

use std::rc::Rc;

use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Dp, Drawing, FONT_ROLES, FontRole, FontRoles, FontWeight, Insets, Modifier, Point, Rect, Size,
    Ui,
};
use lavashell_core::view::CompositionError;
use librehup_screens_controls::{StyledLine, compose_figure_and_unit, whole};
use librehup_screens_theme::{TypeStyle, VehicleTheme};
use librehup_vehicle_apps::PageArea;
use librehup_vitals_app::{ShownVitals, SpeedUnit};

pub(crate) use self::card::VitalsCard;
use self::compass::{Compass, compass_paint_bounds};
use self::dials::{SpeedDial, dial_square, speed_paint_bounds};
use self::gear::{gear_paint_bounds, gear_square, paint_gear_disc};
use self::layout::{Backdrop, Layout};
pub(crate) use self::motion::Loops;
use self::motion::{CompassMotion, GearMotion, Motion, SceneAnimated, SceneMotion, SpeedMotion};
use self::palette::Palette;
use self::scene::{Camera, paint_scene};
use self::vehicle::{VehicleGeometry, VehicleTones};
use crate::copy::VitalsText;
use crate::icons::VitalsIcons;
use crate::part::Part;

const FIGURE: TypeStyle = TypeStyle::new(FontRole::Title, 22.0, FontWeight::SEMI_BOLD);
const VALUE_TO_UNIT: Dp = Dp::new(4.0);

pub(crate) struct Cluster<'a> {
    pub theme: &'a VehicleTheme,
    pub text: &'a VitalsText,
    pub icons: &'a VitalsIcons,
    pub loops: &'a Loops,
}

impl Cluster<'_> {
    pub(crate) fn compose(&self, ui: &mut Ui, shown: &ShownVitals, area: &PageArea) {
        ui.stack(whole(), |ui| {
            if let Err(error) = self.compose_parts(ui, shown, area) {
                ui.fail(error);
            }
        });
    }

    fn compose_parts(
        &self,
        ui: &mut Ui,
        shown: &ShownVitals,
        area: &PageArea,
    ) -> Result<(), CompositionError> {
        let covered = area.covered;
        let room = Rect::from_size(area.size).inset(Insets {
            bottom: covered.bottom + self.theme.spacing.page,
            ..covered
        });
        let layout = Layout::new(area.size, room, area.driver_side)?;
        let palette = Rc::new(Palette::of(&self.theme.colors));
        let overlay = Overlay {
            theme: self.theme,
            text: self.text,
            layout,
            palette: *palette,
        };
        let Motion {
            scene,
            speed,
            compass,
            gear,
        } = Motion::compose(ui, shown, self.loops)?;
        overlay.compose_names(ui, shown);
        compose_scene_canvas(ui, area.size, layout, &palette, scene);
        self.compose_dial_canvases(ui, shown, area, layout, &palette, (speed, compass, gear));
        if let Some(legend) = shown.legend() {
            overlay.compose_legend(ui, legend);
        }
        if let Some(pills) = shown.pills() {
            overlay.compose_pills(ui, pills, self.icons.fuel);
        }
        Ok(())
    }

    fn compose_dial_canvases(
        &self,
        ui: &mut Ui,
        shown: &ShownVitals,
        area: &PageArea,
        layout: Layout,
        palette: &Rc<Palette>,
        (speed_motion, compass_motion, gear_motion): (SpeedMotion, CompassMotion, GearMotion),
    ) {
        let fonts = Rc::new(ui.local(&FONT_ROLES));
        let text = Rc::new(self.text.clone());
        let label = self.theme.typography.body_large;

        if let Some(dial) = SpeedDial::of(shown, SpeedUnit::of(area.units)) {
            let center = layout.speed_center();
            let (palette, fonts, text) = (Rc::clone(palette), Rc::clone(&fonts), Rc::clone(&text));
            compose_bounded_canvas(
                ui,
                area.size,
                layout,
                speed_paint_bounds(center),
                move |drawing| {
                    let style = DialStyle {
                        palette: &palette,
                        fonts: &fonts,
                        label,
                        text: &text,
                    };
                    dial.paint(drawing, center, &style, &speed_motion.sample());
                },
            );
        }

        if let Some(compass) = Compass::of(shown) {
            let center = layout.compass_center();
            let (palette, fonts, text) = (Rc::clone(palette), Rc::clone(&fonts), Rc::clone(&text));
            compose_bounded_canvas(
                ui,
                area.size,
                layout,
                compass_paint_bounds(center),
                move |drawing| {
                    let style = DialStyle {
                        palette: &palette,
                        fonts: &fonts,
                        label,
                        text: &text,
                    };
                    compass.paint(drawing, center, &style, compass_motion.sample());
                },
            );
        }

        if let Some(indicator) = shown.indicator {
            let center = layout.gear_center();
            let (palette, brake_light) = (Rc::clone(palette), self.icons.parking_brake);
            compose_bounded_canvas(
                ui,
                area.size,
                layout,
                gear_paint_bounds(center),
                move |drawing| {
                    paint_gear_disc(
                        drawing,
                        &palette,
                        &fonts,
                        center,
                        gear_motion.sample(),
                        (indicator, &text),
                        brake_light,
                    );
                },
            );
        }
    }
}

struct CachedVehicle {
    layout: Layout,
    tones: VehicleTones,
    geometry: Rc<VehicleGeometry>,
}

fn cached_vehicle_geometry(
    ui: &mut Ui,
    layout: Layout,
    tones: &VehicleTones,
) -> Rc<VehicleGeometry> {
    let cached = ui.state("vehicle-geometry", || None::<Rc<CachedVehicle>>);
    if let Some(entry) = cached.peek()
        && entry.layout == layout
        && entry.tones == *tones
    {
        return Rc::clone(&entry.geometry);
    }
    let geometry = Rc::new(VehicleGeometry::new(&Camera::straight_for(&layout), tones));
    cached.set(Some(Rc::new(CachedVehicle {
        layout,
        tones: *tones,
        geometry: Rc::clone(&geometry),
    })));
    geometry
}

fn compose_scene_canvas(
    ui: &mut Ui,
    page_size: Size,
    layout: Layout,
    palette: &Rc<Palette>,
    scene_motion: SceneMotion,
) {
    let vehicle = cached_vehicle_geometry(ui, layout, &palette.vehicle);
    let palette = Rc::clone(palette);
    let scene_canvas = Modifier::new().tag(Part::Cluster.tag());
    ui.canvas(page_size, scene_canvas, move |drawing| {
        let animated = scene_motion.sample();
        let frame = SceneFrame {
            layout: &layout,
            backdrop: layout.backdrop(),
            palette: &palette,
            animated: &animated,
            vehicle: &vehicle,
        };
        drawing.transformed(layout.drawing(), |drawing| {
            drawing.clip(frame.backdrop.rect(), Dp::ZERO);
            paint_scene(drawing, &frame);
        });
    });
}

fn compose_bounded_canvas(
    ui: &mut Ui,
    page_size: Size,
    layout: Layout,
    drawn_bounds: Rect,
    paint: impl Fn(&mut Drawing<'_>) + 'static,
) {
    let Some(page_bounds) = layout
        .in_page(drawn_bounds)
        .intersection(Rect::from_size(page_size))
    else {
        return;
    };
    let transform = layout
        .drawing()
        .translated(Point::new(-page_bounds.x, -page_bounds.y));
    let backdrop = layout.backdrop().rect();
    let placement = Modifier::new()
        .out_of_flow()
        .offset(page_bounds.x, page_bounds.y);
    ui.canvas(page_bounds.size(), placement, move |drawing| {
        drawing.transformed(transform, |drawing| {
            drawing.clip(backdrop, Dp::ZERO);
            paint(drawing);
        });
    });
}

struct SceneFrame<'a> {
    layout: &'a Layout,
    backdrop: Backdrop,
    palette: &'a Palette,
    animated: &'a SceneAnimated,
    vehicle: &'a VehicleGeometry,
}

struct DialStyle<'a> {
    palette: &'a Palette,
    fonts: &'a FontRoles,
    label: TypeStyle,
    text: &'a VitalsText,
}

struct Overlay<'a> {
    theme: &'a VehicleTheme,
    text: &'a VitalsText,
    layout: Layout,
    palette: Palette,
}

impl Overlay<'_> {
    fn compose_names(&self, ui: &mut Ui, shown: &ShownVitals) {
        let layout = &self.layout;
        let mut compose_name = |part: Part, drawn: Rect, name: String| {
            let rect = layout.in_page(drawn);
            let node = (Modifier::new().out_of_flow())
                .offset(rect.x, rect.y)
                .tag(part.tag())
                .accessible_name(name);
            ui.spacer(rect.width, rect.height, node);
        };
        if let Some(speed) = shown.speed {
            let name = self.text.speed_name(speed.figure);
            compose_name(Part::SpeedDial, dial_square(layout.speed_center()), name);
        }
        if let Some(heading) = shown.heading {
            let name = self.text.heading_name(heading);
            compose_name(Part::Compass, dial_square(layout.compass_center()), name);
        }
        if let Some(indicator) = shown.indicator {
            let disc = gear_square(layout.gear_center());
            compose_name(Part::GearDisc, disc, self.text.indicator_name(indicator));
        }
    }

    fn placed_scaled(&self, drawn: Rect) -> Modifier {
        let rect = self.layout.scaled_in_page(drawn);
        (Modifier::new().out_of_flow())
            .offset(rect.x, rect.y)
            .size(rect.width, rect.height)
            .visual_scale(self.layout.scale())
    }
}

fn compose_value(
    ui: &mut Ui,
    figure: StyledLine<'_>,
    unit: Option<StyledLine<'_>>,
    modifier: Modifier,
) {
    compose_figure_and_unit(ui, figure, unit, modifier.gap(VALUE_TO_UNIT));
}
