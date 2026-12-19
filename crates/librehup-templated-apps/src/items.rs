// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::{Action, ChipId, GridItemId, RowId, TemplateColor, TemplateIcon};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RowImageSize {
    Icon,
    Small,
    Large,
    ExtraSmall,
    Medium,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RowImage {
    pub icon: TemplateIcon,
    pub size: RowImageSize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RowTap {
    None,
    Opens,
    Browses,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RowToggle {
    pub checked: bool,
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlaceMarker {
    pub label: Option<String>,
    pub color: Option<TemplateColor>,
    pub icon: Option<TemplateIcon>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub location: Location,
    pub marker: Option<PlaceMarker>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: RowId,
    pub title: String,
    pub texts: Vec<String>,
    pub image: Option<RowImage>,
    pub end_image: Option<RowImage>,
    pub actions: Vec<Action>,
    pub numeric_decoration: Option<u32>,
    pub toggle: Option<RowToggle>,
    pub tap: RowTap,
    pub enabled: bool,
    pub place: Option<Place>,
}

impl Row {
    #[must_use]
    pub fn titled(id: RowId, title: impl Into<String>) -> Self {
        Self {
            id,
            title: title.into(),
            texts: Vec::new(),
            image: None,
            end_image: None,
            actions: Vec::new(),
            numeric_decoration: None,
            toggle: None,
            tap: RowTap::None,
            enabled: true,
            place: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ItemList<T> {
    pub items: Vec<T>,
    pub selected: Option<usize>,
    pub no_items_message: Option<String>,
}

impl<T> ItemList<T> {
    #[must_use]
    pub const fn of(items: Vec<T>) -> Self {
        Self {
            items,
            selected: None,
            no_items_message: None,
        }
    }

    #[must_use]
    pub const fn is_selectable(&self) -> bool {
        self.selected.is_some()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GridImageSize {
    Icon,
    Large,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GridItemSize {
    Small,
    Medium,
    Large,
    ExtraLarge,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImageShape {
    Unset,
    Circle,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GridImage {
    pub icon: TemplateIcon,
    pub size: GridImageSize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GridItem {
    pub id: GridItemId,
    pub title: Option<String>,
    pub text: Option<String>,
    pub image: Option<GridImage>,
    pub loading: bool,
    pub tappable: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub items: ItemList<GridItem>,
    pub item_size: GridItemSize,
    pub image_shape: ImageShape,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chip {
    pub id: ChipId,
    pub title: String,
    pub start_icon: Option<TemplateIcon>,
    pub end_icon: Option<TemplateIcon>,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SectionItems {
    Rows(ItemList<Row>),
    Grid(Grid),
    Chips(Vec<Chip>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub title: Option<String>,
    pub no_items_message: Option<String>,
    pub items: SectionItems,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SectionedRows {
    pub header: String,
    pub rows: ItemList<Row>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pane {
    pub rows: Vec<Row>,
    pub image: Option<TemplateIcon>,
    pub actions: Vec<Action>,
}
