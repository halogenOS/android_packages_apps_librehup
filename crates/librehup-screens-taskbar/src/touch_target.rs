// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::UiExt;
use lavashell_core::prelude::{Modifier, Semantics, SemanticsMode, Ui};

use crate::TaskbarAction;
use crate::island::Island;

impl<A: Clone + 'static> Island<'_, A> {
    pub(crate) fn compose_touch_target(
        &self,
        ui: &mut Ui,
        area: Modifier,
        action: TaskbarAction<A>,
        enabled: bool,
    ) {
        let mut tap = self.taps.on(action);
        let target = area
            .on_activate(move |_| tap())
            .focusable(false)
            .enabled(enabled)
            .semantics(Semantics {
                mode: SemanticsMode::Hidden,
                ..Semantics::default()
            });
        ui.stack(target, |_| {});
    }
}
