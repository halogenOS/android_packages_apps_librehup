// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_templated_apps::{
    Chip, ChipId, Grid, GridImage, GridImageSize, GridItem, GridItemId, GridItemSize, ImageShape,
    ItemList, Location, Pane, Place, PlaceMarker, Row, RowId, RowImage, RowImageSize, RowTap,
    RowToggle, Section, SectionItems, SectionedRows, TemplateColor,
};
use serde::Deserialize;

use crate::wire::look::{WireAction, WireColor, WireIcon, actions, icon};

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireRowImageSize {
    Icon,
    Small,
    Large,
    ExtraSmall,
    Medium,
}

impl From<WireRowImageSize> for RowImageSize {
    fn from(size: WireRowImageSize) -> Self {
        match size {
            WireRowImageSize::Icon => Self::Icon,
            WireRowImageSize::Small => Self::Small,
            WireRowImageSize::Large => Self::Large,
            WireRowImageSize::ExtraSmall => Self::ExtraSmall,
            WireRowImageSize::Medium => Self::Medium,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(super) struct WireRowImage {
    icon: WireIcon,
    size: WireRowImageSize,
}

impl From<WireRowImage> for RowImage {
    fn from(image: WireRowImage) -> Self {
        Self {
            icon: image.icon.into(),
            size: image.size.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireRowTap {
    None,
    Opens,
    Browses,
}

impl From<WireRowTap> for RowTap {
    fn from(tap: WireRowTap) -> Self {
        match tap {
            WireRowTap::None => Self::None,
            WireRowTap::Opens => Self::Opens,
            WireRowTap::Browses => Self::Browses,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(super) struct WireToggle {
    checked: bool,
    enabled: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireMarker {
    label: Option<String>,
    color: Option<WireColor>,
    icon: Option<WireIcon>,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WirePlace {
    latitude: f64,
    longitude: f64,
    marker: Option<WireMarker>,
}

impl From<WirePlace> for Place {
    fn from(place: WirePlace) -> Self {
        Self {
            location: Location {
                latitude: place.latitude,
                longitude: place.longitude,
            },
            marker: place.marker.map(|marker| PlaceMarker {
                label: marker.label,
                color: marker.color.map(TemplateColor::from),
                icon: icon(marker.icon),
            }),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireRow {
    id: u64,
    title: String,
    texts: Vec<String>,
    image: Option<WireRowImage>,
    end_image: Option<WireRowImage>,
    actions: Vec<WireAction>,
    numeric_decoration: Option<u32>,
    toggle: Option<WireToggle>,
    tap: WireRowTap,
    enabled: bool,
    place: Option<WirePlace>,
}

impl From<WireRow> for Row {
    fn from(row: WireRow) -> Self {
        Self {
            id: RowId::new(row.id),
            title: row.title,
            texts: row.texts,
            image: row.image.map(RowImage::from),
            end_image: row.end_image.map(RowImage::from),
            actions: actions(row.actions),
            numeric_decoration: row.numeric_decoration,
            toggle: row.toggle.map(|toggle| RowToggle {
                checked: toggle.checked,
                enabled: toggle.enabled,
            }),
            tap: row.tap.into(),
            enabled: row.enabled,
            place: row.place.map(Place::from),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireItemList<T> {
    items: Vec<T>,
    selected: Option<usize>,
    no_items_message: Option<String>,
}

impl<T> WireItemList<T> {
    pub(super) fn into_list<U: From<T>>(self) -> ItemList<U> {
        ItemList {
            items: self.items.into_iter().map(U::from).collect(),
            selected: self.selected,
            no_items_message: self.no_items_message,
        }
    }
}

pub(super) type WireRows = WireItemList<WireRow>;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireGridImageSize {
    Icon,
    Large,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub(super) struct WireGridImage {
    icon: WireIcon,
    size: WireGridImageSize,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireGridItem {
    id: u64,
    title: Option<String>,
    text: Option<String>,
    image: Option<WireGridImage>,
    loading: bool,
    tappable: bool,
}

impl From<WireGridItem> for GridItem {
    fn from(item: WireGridItem) -> Self {
        Self {
            id: GridItemId::new(item.id),
            title: item.title,
            text: item.text,
            image: item.image.map(|image| GridImage {
                icon: image.icon.into(),
                size: match image.size {
                    WireGridImageSize::Icon => GridImageSize::Icon,
                    WireGridImageSize::Large => GridImageSize::Large,
                },
            }),
            loading: item.loading,
            tappable: item.tappable,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireGridItemSize {
    Small,
    Medium,
    Large,
    ExtraLarge,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireImageShape {
    Unset,
    Circle,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireGrid {
    items: WireItemList<WireGridItem>,
    item_size: WireGridItemSize,
    image_shape: WireImageShape,
}

impl From<WireGrid> for Grid {
    fn from(grid: WireGrid) -> Self {
        Self {
            items: grid.items.into_list(),
            item_size: match grid.item_size {
                WireGridItemSize::Small => GridItemSize::Small,
                WireGridItemSize::Medium => GridItemSize::Medium,
                WireGridItemSize::Large => GridItemSize::Large,
                WireGridItemSize::ExtraLarge => GridItemSize::ExtraLarge,
            },
            image_shape: match grid.image_shape {
                WireImageShape::Unset => ImageShape::Unset,
                WireImageShape::Circle => ImageShape::Circle,
            },
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireChip {
    id: u64,
    title: String,
    start_icon: Option<WireIcon>,
    end_icon: Option<WireIcon>,
    selected: bool,
}

impl From<WireChip> for Chip {
    fn from(chip: WireChip) -> Self {
        Self {
            id: ChipId::new(chip.id),
            title: chip.title,
            start_icon: icon(chip.start_icon),
            end_icon: icon(chip.end_icon),
            selected: chip.selected,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireSectionItems {
    Rows(WireRows),
    Grid(WireGrid),
    Chips(Vec<WireChip>),
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireSection {
    title: Option<String>,
    no_items_message: Option<String>,
    items: WireSectionItems,
}

impl From<WireSection> for Section {
    fn from(section: WireSection) -> Self {
        Self {
            title: section.title,
            no_items_message: section.no_items_message,
            items: match section.items {
                WireSectionItems::Rows(rows) => SectionItems::Rows(rows.into_list()),
                WireSectionItems::Grid(grid) => SectionItems::Grid(grid.into()),
                WireSectionItems::Chips(chips) => {
                    SectionItems::Chips(chips.into_iter().map(Chip::from).collect())
                }
            },
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireSectionedRows {
    header: String,
    rows: WireRows,
}

impl From<WireSectionedRows> for SectionedRows {
    fn from(sectioned: WireSectionedRows) -> Self {
        Self {
            header: sectioned.header,
            rows: sectioned.rows.into_list(),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WirePane {
    rows: Vec<WireRow>,
    image: Option<WireIcon>,
    actions: Vec<WireAction>,
}

impl From<WirePane> for Pane {
    fn from(pane: WirePane) -> Self {
        Self {
            rows: pane.rows.into_iter().map(Row::from).collect(),
            image: icon(pane.image),
            actions: actions(pane.actions),
        }
    }
}
