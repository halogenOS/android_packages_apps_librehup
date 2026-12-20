// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::hash::Hash;

use lavashell_components::UiExt;
use lavashell_core::prelude::{Align, Color, Dp, Insets, Modifier, NodeRef, Ui};
use librehup_screens_controls::{
    AnchoredMenu, MenuRun, compose_anchored_menu, compose_icon, compose_line, pill, state_layer,
    whole,
};

use crate::copy::REMOVE_FROM_HOME;
use crate::metrics::{
    HOME_SLOT_DISC, MENU_ENTRY, MENU_ENTRY_INSET, MENU_GLYPH, MENU_GLYPH_TO_LABEL, MENU_STYLE,
    MOST_HOME_SLOTS,
};
use crate::part::Part;
use crate::slots::{compose_static_slot_disc, slots_shown};
use crate::{Taskbar, TaskbarAction, TaskbarMenuFrame};

impl Taskbar {
    pub fn compose_menu<A: Clone + Eq + Hash + 'static>(
        &self,
        ui: &mut Ui,
        frame: TaskbarMenuFrame<'_, A>,
        bounds: &NodeRef,
    ) {
        let TaskbarMenuFrame {
            theme,
            home_slots,
            menu,
            taps,
        } = frame;
        let Some(opened) = menu.opened_slot() else {
            return;
        };
        let shown = slots_shown(home_slots, MOST_HOME_SLOTS);
        let Some(slot) = shown.into_iter().find(|slot| slot.app == opened.app) else {
            menu.close();
            return;
        };
        let closing = menu.clone();
        let anchored = AnchoredMenu {
            theme,
            disc: &opened.disc,
            bounds,
            disc_diameter: HOME_SLOT_DISC,
            run: MenuRun::TowardMiddle,
            style: MENU_STYLE,
            clip_corners: Dp::ZERO,
            veil_tag: Part::HomeSlotMenuVeil.tag(),
            veil_color: Color::TRANSPARENT,
            plate_tag: Part::HomeSlotMenu.tag(),
        };
        let (colors, typography) = (theme.colors, theme.typography);
        let mut remove = taps.on(TaskbarAction::RemoveHomeApp(opened.app));
        let close_after = menu.clone();
        let picked = move || {
            close_after.close();
            remove();
        };
        let target = Modifier::new()
            .tag(Part::HomeSlotMenuRemove.tag())
            .height(MENU_ENTRY)
            .then(state_layer(colors.on_surface, pill(MENU_ENTRY)));
        let line = Modifier::new()
            .fill_max_height()
            .insets(Insets {
                left: MENU_ENTRY_INSET,
                right: MENU_ENTRY_INSET,
                ..Insets::default()
            })
            .align_items(Align::Center)
            .gap(MENU_GLYPH_TO_LABEL);
        let badge = self.icons.slot_badge(slot.badge, Part::HomeSlotMenuBadge);
        let anchor_visible = opened.disc.width().map(|width| width > Dp::ZERO);
        ui.stack(whole().shown_when(anchor_visible), |ui| {
            compose_anchored_menu(
                ui,
                anchored,
                move || closing.close(),
                |ui| compose_static_slot_disc(ui, slot.icon.as_ref(), badge, &colors),
                |ui| {
                    ui.button(target, picked, |ui| {
                        ui.row(line, |ui| {
                            compose_icon(
                                ui,
                                self.icons.remove_from_home,
                                MENU_GLYPH,
                                colors.primary,
                                Modifier::new(),
                            );
                            compose_line(
                                ui,
                                REMOVE_FROM_HOME,
                                typography.setting.selected(),
                                colors.on_surface,
                                Modifier::new(),
                            );
                        });
                    });
                },
            );
        });
    }
}
