// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::hash::Hash;

use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Align, Axis, Color, FinitePoint, Icon, ImageFit, Modifier, NodeRef, Size, Ui,
};
use librehup_screens_controls::motion::moving_piece;
use librehup_screens_controls::{
    AppFace, PressActions, PressFeedback, compose_centered, compose_disc_badge,
    compose_holdable_button, compose_icon, pill, state_layer, whole,
};
use librehup_screens_theme::VehicleColors;

use crate::copy;
use crate::discs::Outer;
use crate::fit::MiddleFit;
use crate::island::{Island, filling, sized};
use crate::metrics::{
    DISC_GLYPH, HOME_SLOT, HOME_SLOT_DISC, HOME_SLOT_RING, MOST_HOME_SLOTS, THICKNESS,
};
use crate::part::Part;
use crate::{HomeSlot, SlotPresence, TaskbarAction};

const HELD_SLOT_DISC: &str = "held slot disc";
const SLOT_DISC_REF: &str = "slot disc ref";

impl<A: Clone + Eq + Hash + 'static> Island<'_, A> {
    pub(crate) fn compose_home_slots(
        &self,
        ui: &mut Ui,
        (axis, outer): (Axis, Outer),
        slots: &[HomeSlot<A>],
        away: FinitePoint,
        fit: &MiddleFit,
    ) {
        let shown = slots_shown(slots, MOST_HOME_SLOTS);
        if shown.is_empty() {
            return;
        }
        let ranks = keep_ranks(&shown);
        let mut items: Vec<_> = shown
            .into_iter()
            .enumerate()
            .zip(ranks)
            .map(|((place, slot), rank)| (place, slot, rank))
            .collect();
        if outer == Outer::End {
            items.reverse();
        }
        let kept = fit.kept_slots();
        let row = Modifier::new()
            .tag(Part::HomeSlots.tag())
            .align_items(Align::Center);
        let motion = Modifier::new().transition(moving_piece(away));
        ui.layout(axis, row, |ui| {
            for (place, slot, rank) in items {
                let visible = kept.map(move |count| rank < count);
                ui.key(&slot.app, motion.clone().shown_when(visible), |ui| {
                    self.compose_home_slot(ui, axis, place, slot);
                });
            }
        });
    }

    fn compose_home_slot(&self, ui: &mut Ui, axis: Axis, place: usize, slot: &HomeSlot<A>) {
        let colors = self.theme.colors;
        let disc_ref = ui.state(SLOT_DISC_REF, NodeRef::new).peek();
        let button = sized(axis, HOME_SLOT, THICKNESS)
            .tag(Part::HomeSlot { place }.tag())
            .accessible_name(copy::home_slot_label(&slot.name, slot.badge))
            .selected(slot.presence == SlotPresence::Focused)
            .then(state_layer(colors.on_surface, pill(HOME_SLOT)));
        let ringed = HOME_SLOT_DISC + HOME_SLOT_RING * 2.0;
        let mut ring = whole().tag(Part::HomeSlotRing { place }.tag());
        if let Some(color) = ring_color(slot.presence, &colors) {
            ring = ring.border(color, HOME_SLOT_RING, pill(ringed));
        }
        let menu = self.menu.clone();
        let held_app = slot.app.clone();
        let held_disc = disc_ref.clone();
        let actions = PressActions {
            tap: self.taps.on(TaskbarAction::ShowHomeApp(slot.app.clone())),
            hold: move || menu.open_for(held_app.clone(), held_disc.clone()),
        };
        let badge = self
            .icons
            .slot_badge(slot.badge, Part::HomeSlotBadge { place });
        compose_holdable_button(ui, button, actions, |ui, feedback| {
            compose_centered(ui, filling(), |ui| {
                ui.stack(Modifier::new().size(ringed, ringed), |ui| {
                    ui.space(ring);
                    compose_centered(ui, whole(), |ui| {
                        compose_slot_disc(
                            ui,
                            slot.icon.as_ref(),
                            badge,
                            &colors,
                            &disc_ref,
                            feedback,
                        );
                    });
                });
            });
        });
    }
}

pub(crate) fn slots_shown<A>(slots: &[HomeSlot<A>], most: usize) -> Vec<&HomeSlot<A>> {
    let mut shown: Vec<&HomeSlot<A>> = slots.iter().take(most).collect();
    let held_beyond = (slots.iter().skip(most)).find(|slot| slot.presence != SlotPresence::Away);
    if let Some(held) = held_beyond
        && shown.pop().is_some()
    {
        shown.push(held);
    }
    shown
}

fn keep_ranks<A>(slots: &[&HomeSlot<A>]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..slots.len()).collect();
    order.sort_by_key(|&place| (slots[place].presence.keep_priority(), place));
    let mut ranks = vec![0; slots.len()];
    for (rank, place) in order.into_iter().enumerate() {
        ranks[place] = rank;
    }
    ranks
}

const fn ring_color(presence: SlotPresence, colors: &VehicleColors) -> Option<Color> {
    match presence {
        SlotPresence::Focused => Some(colors.primary),
        SlotPresence::Covered => Some(colors.on_surface_variant),
        SlotPresence::Away => None,
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ShownSlotBadge {
    pub icon: &'static Icon,
    pub part: Part,
}

fn compose_slot_disc(
    ui: &mut Ui,
    face: Option<&AppFace>,
    badge: Option<ShownSlotBadge>,
    colors: &VehicleColors,
    anchor: &NodeRef,
    feedback: PressFeedback,
) {
    let wrapper = Modifier::new()
        .size(HOME_SLOT_DISC, HOME_SLOT_DISC)
        .node_ref(anchor);
    let colors = *colors;
    let face = face.cloned();
    ui.scoped(HELD_SLOT_DISC, wrapper, move |ui| {
        ui.stack(feedback.scale(whole()), |ui| {
            compose_slot_disc_face(ui, face.as_ref(), &colors, whole());
            if let Some(badge) = badge {
                compose_disc_badge(ui, HOME_SLOT_DISC, badge.icon, &colors, badge.part.tag());
            }
        });
    });
}

pub(crate) fn compose_static_slot_disc(
    ui: &mut Ui,
    face: Option<&AppFace>,
    badge: Option<ShownSlotBadge>,
    colors: &VehicleColors,
) {
    ui.stack(Modifier::new().size(HOME_SLOT_DISC, HOME_SLOT_DISC), |ui| {
        compose_slot_disc_face(ui, face, colors, whole());
        if let Some(badge) = badge {
            compose_disc_badge(ui, HOME_SLOT_DISC, badge.icon, colors, badge.part.tag());
        }
    });
}

fn compose_slot_disc_face(
    ui: &mut Ui,
    face: Option<&AppFace>,
    colors: &VehicleColors,
    modifier: Modifier,
) {
    let disc = modifier
        .clip(pill(HOME_SLOT_DISC))
        .background(colors.app_disc);
    match face {
        Some(AppFace::Picture(picture)) => ui.image(
            picture.clone(),
            Size::new(HOME_SLOT_DISC, HOME_SLOT_DISC),
            ImageFit::cover(),
            disc,
        ),
        Some(AppFace::Glyph(glyph)) => compose_centered(ui, disc, |ui| {
            compose_icon(ui, glyph, DISC_GLYPH, colors.on_app_disc, Modifier::new());
        }),
        None => ui.space(disc),
    }
}
