// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::UiExt;
use lavashell_core::prelude::{Axis, Dp, Modifier, Role, ScrollState, Ui};
use librehup_screens_controls::pill;

use crate::metrics::{CARD_CORNERS, LIST_HORIZONTAL, SCROLL_THUMB};
use crate::part::Part;
use crate::tab::ShownPage;
use crate::{Page, role};

impl Page<'_> {
    pub(crate) fn compose_card(
        &self,
        ui: &mut Ui,
        shown: ShownPage,
        covered: Dp,
        rows: impl FnOnce(&mut Ui),
    ) {
        let scroll = (ui.state(("rows", shown), || ScrollState::new(Axis::Vertical))).peek();
        let card = Modifier::new()
            .fill_max_width()
            .weight(1.0)
            .clip(CARD_CORNERS)
            .background(self.theme.colors.raised);
        ui.stack(card, |ui| {
            let list = Modifier::new()
                .fill_max_width()
                .fill_max_height()
                .padding_xy(LIST_HORIZONTAL, Dp::ZERO)
                .tag(Part::Rows.tag())
                .semantics(role(Role::ScrollView));
            ui.scroll(scroll.clone(), list, |ui| {
                rows(ui);
                ui.spacer(Dp::ZERO, covered, Modifier::new());
            });
            if scroll.maximum() > Dp::ZERO {
                self.compose_scroll_thumb(ui, &scroll, covered);
            }
        });
    }

    fn compose_scroll_thumb(&self, ui: &mut Ui, scroll: &ScrollState, covered: Dp) {
        let track = (scroll.viewport().height - covered).max(Dp::ZERO);
        let color = self.theme.colors.on_surface_variant;
        ui.row(Modifier::new().fill_max_width(), |ui| {
            ui.space(Modifier::new());
            let bar = Modifier::new()
                .size(LIST_HORIZONTAL, track)
                .padding_xy((LIST_HORIZONTAL - SCROLL_THUMB) / 2.0, Dp::ZERO);
            ui.scrollbar(scroll.clone(), bar, |ui, scrollbar| {
                let thumb = scrollbar
                    .follow(track)
                    .clip(pill(SCROLL_THUMB))
                    .background(color)
                    .tag(Part::ScrollThumb.tag());
                ui.spacer(SCROLL_THUMB, scrollbar.thumb_length(track), thumb);
            });
        });
    }
}
