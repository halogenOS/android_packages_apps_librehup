// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use lavashell_runtime::App;

#[must_use]
pub fn draw_every_frame(app: App, before_frame: impl FnMut(Duration) + 'static) -> App {
    app.on_tick(before_frame)
}

#[cfg(all(test, not(target_os = "android")))]
mod tests;
