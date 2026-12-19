// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod anchor_menu;
mod app_badge;
mod app_face;
mod held_press;
pub mod motion;
mod search;
mod state_layer;

use std::rc::Rc;

use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Align, Color, Dp, FONT_ROLES, Icon, IconOptions, IconStyle, Modifier, Rect, Shape, Size,
    TEXT_SCALING, Ui,
};
use librehup_screens_theme::TypeStyle;

pub use anchor_menu::{
    AnchoredMenu, AnchoredPlate, MenuRun, MenuSide, MenuStyle, compose_anchored_menu,
    menu_backdrop, place_anchored_plate,
};
pub use app_badge::{
    AppBadge, BADGE_BORDER, BADGE_DISC, BADGE_GLYPH, accessible_app_name, compose_disc_badge,
};
pub use app_face::{AppFace, same_face};
pub use held_press::{HELD_PRESS_SCALE, PressActions, PressFeedback, compose_holdable_button};
pub use search::matching;
pub use state_layer::{STATE_CHANGE, state_layer};

pub struct Taps<A>(Rc<dyn Fn(A)>);

impl<A: Clone + 'static> Taps<A> {
    pub fn new(on_action: impl Fn(A) + 'static) -> Self {
        Self(Rc::new(on_action))
    }

    pub fn send(&self, action: A) {
        (self.0)(action);
    }

    pub fn on(&self, action: A) -> impl FnMut() + 'static {
        let send = Rc::clone(&self.0);
        move || send(action.clone())
    }

    #[must_use]
    pub fn wrapping<B: Clone + 'static>(&self, wrap: impl Fn(B) -> A + 'static) -> Taps<B> {
        let send = Rc::clone(&self.0);
        Taps(Rc::new(move |action| send(wrap(action))))
    }
}

#[must_use]
pub fn pill(height: Dp) -> Dp {
    height / 2.0
}

#[must_use]
pub fn icon_options(side: Dp, style: IconStyle) -> IconOptions {
    IconOptions {
        size: Some(side),
        style,
    }
}

pub fn compose_icon(ui: &mut Ui, icon: &'static Icon, side: Dp, color: Color, modifier: Modifier) {
    ui.icon(
        icon,
        icon_options(side, IconStyle::default()),
        modifier.color(color),
    );
}

pub fn compose_text(
    ui: &mut Ui,
    text: impl Into<String>,
    style: TypeStyle,
    color: Color,
    modifier: Modifier,
) {
    let fonts = ui.local(&FONT_ROLES);
    compose_styled(
        ui,
        text,
        style,
        Modifier::new().text_style(style.style(color, &fonts)),
        modifier,
    );
}

pub fn compose_tagged_text(
    ui: &mut Ui,
    text: impl Into<String>,
    style: TypeStyle,
    color: Color,
    tag: String,
    modifier: Modifier,
) {
    let fonts = ui.local(&FONT_ROLES);
    let text_style = Modifier::new()
        .tag(tag)
        .text_style(style.style(color, &fonts));
    compose_styled(ui, text, style, text_style, modifier);
}

pub fn compose_line(
    ui: &mut Ui,
    text: impl Into<String>,
    style: TypeStyle,
    color: Color,
    modifier: Modifier,
) {
    let fonts = ui.local(&FONT_ROLES);
    let text_style = Modifier::new()
        .text_style(style.style(color, &fonts))
        .max_lines(1);
    compose_styled(ui, text, style, text_style, modifier);
}

fn compose_styled(
    ui: &mut Ui,
    text: impl Into<String>,
    style: TypeStyle,
    text_style: Modifier,
    modifier: Modifier,
) {
    match style.line_height_under(&ui.local(&TEXT_SCALING)) {
        Some(line) => {
            let line_box = modifier.min_size(Dp::ZERO, line).align_items(Align::Center);
            ui.row(line_box, |ui| ui.text(text, text_style));
        }
        None => ui.text(text, modifier.then(text_style)),
    }
}

pub fn whole() -> Modifier {
    Modifier::new().fill_max_width().fill_max_height()
}

#[derive(Clone, Copy, Debug)]
pub struct StyledLine<'a> {
    pub text: &'a str,
    pub style: TypeStyle,
    pub color: Color,
}

pub fn compose_figure_and_unit(
    ui: &mut Ui,
    figure: StyledLine<'_>,
    unit: Option<StyledLine<'_>>,
    modifier: Modifier,
) {
    ui.row(modifier.align_items(Align::End), |ui| {
        for line in [Some(figure), unit].into_iter().flatten() {
            compose_line(ui, line.text, line.style, line.color, Modifier::new());
        }
    });
}

#[derive(Clone, Copy, Debug)]
pub struct LevelBar {
    pub share: f64,
    pub fill: Color,
    pub track: Color,
}

pub fn compose_level_bar(ui: &mut Ui, bar: LevelBar, size: Size, modifier: Modifier) {
    ui.canvas(size, modifier, move |drawing| {
        let track = Rect::from_size(drawing.size());
        let filled = Rect {
            width: track.width * bar.share,
            ..track
        };
        let corners = pill(track.height);
        drawing.fill(Shape::rounded(track, corners), bar.track);
        drawing.fill(Shape::rounded(filled, corners), bar.fill);
    });
}

pub fn compose_centered(ui: &mut Ui, modifier: Modifier, content: impl FnOnce(&mut Ui)) {
    ui.row(modifier.align_items(Align::Center), |ui| {
        ui.space(Modifier::new());
        ui.row(Modifier::new().align_items(Align::Center), content);
        ui.space(Modifier::new());
    });
}

#[cfg(test)]
mod tests;
