// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::platform::LAYOUT_DIRECTION;
use lavashell_core::prelude::{Dp, Insets, LayoutDirection, Modifier, Ui};

use crate::controls::{Device, DialogCard, DialogKind};
use crate::metrics::TEXT_BUTTON_HORIZONTAL;
use crate::part::Part;

impl Device<'_> {
    pub(crate) fn compose_about_link(&self, ui: &mut Ui) {
        let label = self.words.what_is_librehup;
        let toward_start = match ui.local(&LAYOUT_DIRECTION) {
            LayoutDirection::LeftToRight => Dp::ZERO - TEXT_BUTTON_HORIZONTAL,
            LayoutDirection::RightToLeft => TEXT_BUTTON_HORIZONTAL,
        };
        let in_line = Modifier::new().offset(toward_start, Dp::ZERO);
        let open = self.about.action(|shown| *shown = true);
        self.compose_text_button(ui, label, &Part::AboutLink, in_line, open);
    }

    pub(crate) fn compose_about_dialog(&self, ui: &mut Ui, system_bars: Insets) {
        let card = DialogCard {
            kind: DialogKind::About,
            title: self.words.what_is_librehup,
            body: self.words.about_librehup,
            details: &[],
            dialog_part: Part::AboutDialog,
            close_part: Part::AboutClose,
        };
        self.compose_dialog_card(ui, &card, &self.about, system_bars, |_| {});
    }
}
