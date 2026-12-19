// SPDX-License-Identifier: GPL-3.0-only

use std::error::Error;
use std::fmt::{Display, Formatter};

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct KeyboardLayout(String);

impl KeyboardLayout {
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KeyboardPosition {
    FullWidth,
    DriverSide,
}

impl KeyboardPosition {
    const ALL: [Self; 2] = [Self::DriverSide, Self::FullWidth];

    const fn rank(self) -> usize {
        match self {
            Self::DriverSide => 0,
            Self::FullWidth => 1,
        }
    }

    #[must_use]
    pub fn ranked() -> [Self; 2] {
        let mut positions = Self::ALL;
        positions.sort_by_key(|position| position.rank());
        positions
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum KeyboardChange {
    AutomaticCapitals(bool),
    KeyPreview(bool),
    Position(KeyboardPosition),
    AddLayout(KeyboardLayout),
    RemoveLayout(KeyboardLayout),
    PreferLayout(KeyboardLayout),
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RememberedKeyboard {
    pub automatic_capitals: Option<bool>,
    pub key_preview: Option<bool>,
    pub position: Option<KeyboardPosition>,
    pub added_layouts: Vec<KeyboardLayout>,
    pub preferred_layout: Option<KeyboardLayout>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RestoredKeyboard {
    pub settings: KeyboardSettings,
    pub unoffered_layouts: Vec<KeyboardLayout>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LayoutError {
    NoLayoutOffered,
    LayoutNotOffered(KeyboardLayout),
    LayoutAlreadyOffered(KeyboardLayout),
    LayoutAlreadyAdded(KeyboardLayout),
    LayoutNotAdded(KeyboardLayout),
    PreferredLayoutRemoval(KeyboardLayout),
}

impl Display for LayoutError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoLayoutOffered => formatter.write_str("no keyboard layout is offered"),
            Self::LayoutNotOffered(layout) => {
                write!(
                    formatter,
                    "keyboard layout '{}' is not offered",
                    layout.as_str()
                )
            }
            Self::LayoutAlreadyOffered(layout) => {
                write!(
                    formatter,
                    "keyboard layout '{}' is offered more than once",
                    layout.as_str()
                )
            }
            Self::LayoutAlreadyAdded(layout) => {
                write!(
                    formatter,
                    "keyboard layout '{}' is already added",
                    layout.as_str()
                )
            }
            Self::LayoutNotAdded(layout) => {
                write!(
                    formatter,
                    "keyboard layout '{}' is not added",
                    layout.as_str()
                )
            }
            Self::PreferredLayoutRemoval(layout) => write!(
                formatter,
                "preferred keyboard layout '{}' cannot be removed",
                layout.as_str()
            ),
        }
    }
}

impl Error for LayoutError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KeyboardSettings {
    automatic_capitals: bool,
    key_preview: bool,
    keyboard_position: KeyboardPosition,
    offered_layouts: Vec<KeyboardLayout>,
    added_layouts: Vec<KeyboardLayout>,
    preferred_layout: KeyboardLayout,
}

impl KeyboardSettings {
    /// # Errors
    /// Returns an error when layouts are duplicated, an added layout is not
    /// offered, or the preferred layout has not been added.
    pub fn new(
        offered_layouts: Vec<KeyboardLayout>,
        added_layouts: Vec<KeyboardLayout>,
        preferred_layout: KeyboardLayout,
    ) -> Result<Self, LayoutError> {
        let mut added_layouts = added_layouts;
        for (index, layout) in offered_layouts.iter().enumerate() {
            if offered_layouts[..index].contains(layout) {
                return Err(LayoutError::LayoutAlreadyOffered(layout.clone()));
            }
        }
        for (index, layout) in added_layouts.iter().enumerate() {
            if !offered_layouts.contains(layout) {
                return Err(LayoutError::LayoutNotOffered(layout.clone()));
            }
            if added_layouts[..index].contains(layout) {
                return Err(LayoutError::LayoutAlreadyAdded(layout.clone()));
            }
        }
        let Some(preferred_index) = added_layouts
            .iter()
            .position(|layout| layout == &preferred_layout)
        else {
            return Err(LayoutError::LayoutNotAdded(preferred_layout));
        };
        added_layouts[..=preferred_index].rotate_right(1);
        Ok(Self {
            automatic_capitals: true,
            key_preview: true,
            keyboard_position: KeyboardPosition::FullWidth,
            offered_layouts,
            added_layouts,
            preferred_layout,
        })
    }

    /// # Errors
    /// Returns an error when no layout is offered or a layout is offered twice.
    pub fn offering(offered_layouts: Vec<KeyboardLayout>) -> Result<Self, LayoutError> {
        let first = offered_layouts
            .first()
            .cloned()
            .ok_or(LayoutError::NoLayoutOffered)?;
        Self::new(offered_layouts, vec![first.clone()], first)
    }

    /// # Errors
    /// Returns an error when no layout is offered or a layout is offered twice.
    pub fn restored(
        offered_layouts: Vec<KeyboardLayout>,
        remembered: RememberedKeyboard,
    ) -> Result<RestoredKeyboard, LayoutError> {
        let default = Self::offering(offered_layouts)?;
        let (offered, unoffered_layouts): (Vec<KeyboardLayout>, Vec<KeyboardLayout>) =
            (remembered.added_layouts.into_iter())
                .partition(|layout| default.offered_layouts.contains(layout));
        let mut added: Vec<KeyboardLayout> = Vec::new();
        for layout in offered {
            if !added.contains(&layout) {
                added.push(layout);
            }
        }
        let preferred = (remembered.preferred_layout)
            .filter(|preferred| added.contains(preferred))
            .or_else(|| added.first().cloned());
        let mut restored = match preferred {
            Some(preferred) => Self::new(default.offered_layouts.clone(), added, preferred)?,
            None => default.clone(),
        };
        restored.automatic_capitals =
            (remembered.automatic_capitals).unwrap_or(default.automatic_capitals);
        restored.key_preview = remembered.key_preview.unwrap_or(default.key_preview);
        restored.keyboard_position = remembered.position.unwrap_or(default.keyboard_position);
        Ok(RestoredKeyboard {
            settings: restored,
            unoffered_layouts,
        })
    }

    /// # Errors
    /// Returns an error when a layout change is refused, as [`Self::add_layout`],
    /// [`Self::remove_layout`] and [`Self::prefer_layout`] refuse it.
    pub fn with(&self, change: KeyboardChange) -> Result<Self, LayoutError> {
        let mut changed = self.clone();
        match change {
            KeyboardChange::AutomaticCapitals(on) => changed.set_automatic_capitals(on),
            KeyboardChange::KeyPreview(on) => changed.set_key_preview(on),
            KeyboardChange::Position(position) => changed.set_keyboard_position(position),
            KeyboardChange::AddLayout(layout) => changed.add_layout(layout)?,
            KeyboardChange::RemoveLayout(layout) => changed.remove_layout(&layout)?,
            KeyboardChange::PreferLayout(layout) => changed.prefer_layout(layout)?,
        }
        Ok(changed)
    }

    #[must_use]
    pub fn automatic_capitals(&self) -> bool {
        self.automatic_capitals
    }

    pub fn set_automatic_capitals(&mut self, enabled: bool) {
        self.automatic_capitals = enabled;
    }

    #[must_use]
    pub fn key_preview(&self) -> bool {
        self.key_preview
    }

    pub fn set_key_preview(&mut self, enabled: bool) {
        self.key_preview = enabled;
    }

    #[must_use]
    pub fn keyboard_position(&self) -> KeyboardPosition {
        self.keyboard_position
    }

    pub fn set_keyboard_position(&mut self, position: KeyboardPosition) {
        self.keyboard_position = position;
    }

    #[must_use]
    pub fn offered_layouts(&self) -> &[KeyboardLayout] {
        &self.offered_layouts
    }

    #[must_use]
    pub fn added_layouts(&self) -> &[KeyboardLayout] {
        &self.added_layouts
    }

    #[must_use]
    pub fn preferred_layout(&self) -> &KeyboardLayout {
        &self.preferred_layout
    }

    /// # Errors
    /// Returns an error without changing state when the layout is not offered or is already added.
    pub fn add_layout(&mut self, layout: KeyboardLayout) -> Result<(), LayoutError> {
        if !self.offered_layouts.contains(&layout) {
            return Err(LayoutError::LayoutNotOffered(layout));
        }
        if self.added_layouts.contains(&layout) {
            return Err(LayoutError::LayoutAlreadyAdded(layout));
        }
        self.added_layouts.push(layout);
        Ok(())
    }

    /// # Errors
    /// Returns an error without changing state when the layout is preferred or is not added.
    pub fn remove_layout(&mut self, layout: &KeyboardLayout) -> Result<(), LayoutError> {
        if &self.preferred_layout == layout {
            return Err(LayoutError::PreferredLayoutRemoval(layout.clone()));
        }
        let Some(index) = self.added_layouts.iter().position(|added| added == layout) else {
            return Err(LayoutError::LayoutNotAdded(layout.clone()));
        };
        drop(self.added_layouts.remove(index));
        Ok(())
    }

    /// # Errors
    /// Returns an error without changing state when the layout has not been added.
    pub fn prefer_layout(&mut self, layout: KeyboardLayout) -> Result<(), LayoutError> {
        let Some(index) = self.added_layouts.iter().position(|added| added == &layout) else {
            return Err(LayoutError::LayoutNotAdded(layout));
        };
        self.added_layouts[..=index].rotate_right(1);
        self.preferred_layout = layout;
        Ok(())
    }
}
