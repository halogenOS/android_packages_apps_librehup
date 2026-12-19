// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::UiExt;
use lavashell_core::prelude::{Icon, Image, ImageFit, Modifier, NodeRef, Size, Ui};
use librehup_screens_controls::{
    AppBadge, PressFeedback, compose_centered, compose_disc_badge, compose_icon, pill, whole,
};
use librehup_screens_theme::VehicleColors;
use librehup_shell_model::HostedApp;

use crate::Part;
use crate::metrics::{DISC, GLYPH};
use crate::motion::AppMorph;
use crate::shell_app::ShellApp;

const HELD_DISC: &str = "held disc";

#[derive(Clone, Copy)]
pub(crate) struct ShownBadge {
    pub icon: &'static Icon,
    pub part: Part,
}

pub(crate) const fn badge_of(app: &ShellApp) -> Option<AppBadge> {
    match app {
        ShellApp::Hosted(HostedApp::TemplatedApp(_)) => Some(AppBadge::TemplatedApp),
        ShellApp::Included(_)
        | ShellApp::Hosted(HostedApp::Activity(_) | HostedApp::Projected(_)) => None,
    }
}

#[derive(Clone, Copy)]
pub(crate) enum AppFace<'a> {
    Glyph(&'static Icon),
    Picture(&'a Image),
    Blank,
}

pub(crate) struct AppDisc<'a> {
    pub face: AppFace<'a>,
    pub badge: Option<ShownBadge>,
    pub morph: Option<ShellApp>,
    pub anchor: Option<&'a NodeRef>,
}

pub(crate) fn compose_app_disc(
    ui: &mut Ui,
    disc: AppDisc<'_>,
    colors: &VehicleColors,
    feedback: PressFeedback,
) {
    let AppDisc {
        face,
        badge,
        morph,
        anchor,
    } = disc;
    let mut wrapper = Modifier::new().size(DISC, DISC);
    if let Some(anchor) = anchor {
        wrapper = wrapper.node_ref(anchor);
    }
    let colors = *colors;
    let face = OwnedFace::from(face);
    ui.scoped(HELD_DISC, wrapper, move |ui| {
        ui.stack(whole(), |ui| {
            let circle = feedback.scale(whole().clip(pill(DISC)).background(colors.app_disc));
            let content = |ui: &mut Ui| compose_disc_face(ui, face.as_face(), &colors);
            match &morph {
                Some(app) => ui.shared(
                    AppMorph(app),
                    circle.transition(AppMorph::transition().instant_at_rest()),
                    content,
                ),
                None => ui.stack(circle, content),
            }
            if let Some(badge) = badge {
                ui.stack(feedback.scale(whole()), |ui| {
                    compose_disc_badge(ui, DISC, badge.icon, &colors, badge.part.tag());
                });
            }
        });
    });
}

pub(crate) fn compose_static_disc(
    ui: &mut Ui,
    face: AppFace<'_>,
    badge: Option<ShownBadge>,
    colors: &VehicleColors,
) {
    ui.stack(Modifier::new().size(DISC, DISC), |ui| {
        let disc = whole().clip(pill(DISC)).background(colors.app_disc);
        ui.stack(disc, |ui| compose_disc_face(ui, face, colors));
        if let Some(badge) = badge {
            compose_disc_badge(ui, DISC, badge.icon, colors, badge.part.tag());
        }
    });
}

fn compose_disc_face(ui: &mut Ui, face: AppFace<'_>, colors: &VehicleColors) {
    match face {
        AppFace::Glyph(icon) => compose_centered(ui, whole(), |ui| {
            compose_icon(ui, icon, GLYPH, colors.on_app_disc, Modifier::new());
        }),
        AppFace::Picture(picture) => {
            ui.image(
                picture.clone(),
                Size::new(DISC, DISC),
                ImageFit::cover(),
                whole(),
            );
        }
        AppFace::Blank => {}
    }
}

enum OwnedFace {
    Glyph(&'static Icon),
    Picture(Image),
    Blank,
}

impl From<AppFace<'_>> for OwnedFace {
    fn from(face: AppFace<'_>) -> Self {
        match face {
            AppFace::Glyph(icon) => Self::Glyph(icon),
            AppFace::Picture(picture) => Self::Picture(picture.clone()),
            AppFace::Blank => Self::Blank,
        }
    }
}

impl OwnedFace {
    fn as_face(&self) -> AppFace<'_> {
        match self {
            Self::Glyph(icon) => AppFace::Glyph(icon),
            Self::Picture(picture) => AppFace::Picture(picture),
            Self::Blank => AppFace::Blank,
        }
    }
}
