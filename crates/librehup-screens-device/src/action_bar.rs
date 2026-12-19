// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::UiExt;
use lavashell_core::prelude::{Modifier, Ui};

use crate::controls::{Button, ButtonAction, ButtonSize, Device, DiscFace, Emphasis, IconButton};
use crate::metrics::{ACTIONS_GAP, SMALL_BUTTON};
use crate::part::Part;
use crate::presentation::{Actions, Offer};

impl Device<'_> {
    pub(crate) fn compose_action_bar(&self, ui: &mut Ui, actions: Actions) {
        let bar = Modifier::new()
            .tag(Part::ActionBar.tag())
            .fill_max_width()
            .gap(ACTIONS_GAP);
        ui.column(bar, |ui| match actions {
            Actions::MainAndSecond { main, second } => {
                self.compose_main_button(ui, main);
                if let Some(second) = second {
                    self.compose_second_button(ui, second);
                }
            }
            Actions::BackAndBluetoothSettings { settings } => {
                self.compose_back_beside(ui, Offer::OpenBluetoothSettings, settings);
            }
            Actions::BackAndMain {
                main,
                middle,
                beside_back,
            } => {
                self.compose_main_button(ui, main);
                if let Some(middle) = middle {
                    self.compose_second_button(ui, middle);
                }
                self.compose_back_beside(ui, beside_back, Emphasis::Tonal);
            }
            Actions::Stop => {
                let stop = Button {
                    action: ButtonAction::StopConnection,
                    emphasis: Emphasis::Tonal,
                    size: ButtonSize::Large,
                };
                self.compose_button(ui, stop, Modifier::new());
            }
        });
    }

    fn compose_main_button(&self, ui: &mut Ui, main: Offer) {
        let main = Button {
            action: ButtonAction::Offer(main),
            emphasis: Emphasis::Filled,
            size: ButtonSize::Large,
        };
        self.compose_button(ui, main, Modifier::new());
    }

    fn compose_second_button(&self, ui: &mut Ui, second: Offer) {
        let second = Button {
            action: ButtonAction::Offer(second),
            emphasis: Emphasis::Tonal,
            size: ButtonSize::Small,
        };
        self.compose_button(ui, second, Modifier::new());
    }

    fn compose_back_beside(&self, ui: &mut Ui, offer: Offer, emphasis: Emphasis) {
        let row = Modifier::new().fill_max_width().gap(ACTIONS_GAP);
        ui.row(row, |ui| {
            let colors = self.theme.colors;
            let back = IconButton {
                action: ButtonAction::Offer(Offer::GoBack),
                icon: self.theme.spacing.icon,
                disc: SMALL_BUTTON,
                face: DiscFace::Outlined(colors.outline),
                ink: colors.on_surface,
            };
            self.compose_icon_button(ui, back);
            let beside = Button {
                action: ButtonAction::Offer(offer),
                emphasis,
                size: ButtonSize::Small,
            };
            self.compose_button(ui, beside, Modifier::new().weight(1.0));
        });
    }
}
