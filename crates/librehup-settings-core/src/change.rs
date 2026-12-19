// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::display::DisplayChange;
use crate::keyboard::KeyboardChange;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SettingsChange {
    Display(DisplayChange),
    Keyboard(KeyboardChange),
}
