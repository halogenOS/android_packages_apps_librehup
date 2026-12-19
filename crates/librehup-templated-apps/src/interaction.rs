// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::{
    ActionId, AlertId, ChipId, GridItemId, KeypadKey, MapGesture, RowId, TabContentId, VisibleArea,
};

#[derive(Clone, Debug, PartialEq)]
pub enum TemplatedAppInteraction {
    TapAction(ActionId),
    SelectRow(RowId),
    ToggleRow { id: RowId, checked: bool },
    SelectGridItem(GridItemId),
    TapChip(ChipId),
    SelectTab(TabContentId),
    SearchTextChanged(String),
    SearchSubmitted(String),
    SignInSubmitted(String),
    DialDigit(KeypadKey),
    PhoneNumberChanged(String),
    MapGesture(MapGesture),
    PanModeChanged(bool),
    DismissAlert(AlertId),
    RefreshContent,
    Back,
    VisibleAreaChanged(VisibleArea),
}

impl TemplatedAppInteraction {
    #[must_use]
    pub const fn comes_from_user(&self) -> bool {
        !matches!(self, Self::VisibleAreaChanged(_))
    }
}
