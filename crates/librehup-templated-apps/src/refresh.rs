// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    GridTemplate, Header, ItemList, ListContent, ListTemplate, Loadable, MapContent,
    MapTemplateContent, MessageTemplate, PaneTemplate, Row, Section, SectionItems,
    SectionedItemTemplate, Template,
};

impl Template {
    #[must_use]
    pub fn is_refresh_of(&self, previous: &Self) -> bool {
        match (previous, self) {
            (Self::Navigation(_), Self::Navigation(_))
            | (Self::Search(_), Self::Search(_))
            | (Self::LongMessage(_), Self::LongMessage(_))
            | (Self::SignIn(_), Self::SignIn(_))
            | (Self::MediaPlayback(_), Self::MediaPlayback(_))
            | (Self::InCall(_), Self::InCall(_))
            | (Self::TelephoneKeypad(_), Self::TelephoneKeypad(_)) => true,
            (Self::List(before), Self::List(after)) => same_list(before, after),
            (Self::Grid(before), Self::Grid(after)) => same_grid(before, after),
            (Self::Pane(before), Self::Pane(after)) => same_pane(before, after),
            (Self::Message(before), Self::Message(after)) => same_message(before, after),
            (Self::PlaceListMap(before), Self::PlaceListMap(after)) => {
                same_item_list(&before.header, &before.items, (&after.header, &after.items))
            }
            (Self::PlaceListNavigation(before), Self::PlaceListNavigation(after)) => {
                same_item_list(&before.header, &before.items, (&after.header, &after.items))
            }
            (Self::RoutePreviewNavigation(before), Self::RoutePreviewNavigation(after)) => {
                same_item_list(&before.header, &before.items, (&after.header, &after.items))
            }
            (Self::Map(before), Self::Map(after)) => {
                let titles = before.header.as_ref().and_then(Header::title)
                    == after.header.as_ref().and_then(Header::title);
                titles && same_map_content(before.content.as_ref(), after.content.as_ref())
            }
            (Self::Tab(before), Self::Tab(after)) => loading_or(&before.active, |(tab, shown)| {
                let same_tabs = before.tabs.len() == after.tabs.len()
                    && (before.tabs.iter().zip(&after.tabs))
                        .all(|(old, new)| old.title == new.title && old.icon == new.icon);
                same_tabs
                    && after.active.loaded().is_some_and(|(now_tab, now_shown)| {
                        now_tab != tab || now_shown.is_refresh_of(shown)
                    })
            }),
            (Self::MapWithContent(before), Self::MapWithContent(after)) => {
                same_map_with_content(&before.content, &after.content)
            }
            (Self::SectionedItem(before), Self::SectionedItem(after)) => {
                same_sectioned(before, after)
            }
            _ => false,
        }
    }
}

fn loading_or<T>(before: &Loadable<T>, same: impl FnOnce(&T) -> bool) -> bool {
    match before {
        Loadable::Loading => true,
        Loadable::Loaded(content) => same(content),
    }
}

fn same_title(before: &Header, after: &Header) -> bool {
    before.title() == after.title()
}

fn same_rows(before: &[Row], after: &[Row]) -> bool {
    before.len() == after.len()
        && before.iter().zip(after).all(|(old, new)| {
            old.title == new.title
                || matches!(
                    (old.toggle, new.toggle),
                    (Some(old), Some(new)) if old.checked != new.checked
                )
        })
}

fn same_lists(before: &ListContent, after: &ListContent) -> bool {
    match (before, after) {
        (ListContent::Single(old), ListContent::Single(new)) => same_rows(&old.items, &new.items),
        (ListContent::Sections(old), ListContent::Sections(new)) => {
            old.len() == new.len()
                && old.iter().zip(new).all(|(old, new)| {
                    old.header == new.header && same_rows(&old.rows.items, &new.rows.items)
                })
        }
        (ListContent::Single(_), ListContent::Sections(_))
        | (ListContent::Sections(_), ListContent::Single(_)) => false,
    }
}

fn same_grid(before: &GridTemplate, after: &GridTemplate) -> bool {
    loading_or(&before.grid, |grid| {
        same_title(&before.header, &after.header)
            && after.grid.loaded().is_some_and(|now| {
                grid.items.items.len() == now.items.items.len()
                    && (grid.items.items.iter().zip(&now.items.items))
                        .all(|(old, new)| old.title == new.title)
            })
    })
}

fn same_item_list(
    before_header: &Header,
    before: &Loadable<ItemList<Row>>,
    (after_header, after): (&Header, &Loadable<ItemList<Row>>),
) -> bool {
    loading_or(before, |items| {
        same_title(before_header, after_header)
            && after
                .loaded()
                .is_some_and(|now| same_rows(&items.items, &now.items))
    })
}

fn same_map_content(
    before: Option<&MapTemplateContent>,
    after: Option<&MapTemplateContent>,
) -> bool {
    match (before, after) {
        (None, None) => true,
        (Some(MapTemplateContent::Items(old)), Some(MapTemplateContent::Items(new))) => {
            same_rows(&old.items, &new.items)
        }
        (Some(MapTemplateContent::Pane(old)), Some(MapTemplateContent::Pane(new))) => {
            loading_or(old, |old| {
                new.loaded()
                    .is_some_and(|new| same_rows(&old.rows, &new.rows))
            })
        }
        _ => false,
    }
}

fn same_map_with_content(before: &MapContent, after: &MapContent) -> bool {
    match (before, after) {
        (MapContent::List(old), MapContent::List(new)) => same_list(old, new),
        (MapContent::Grid(old), MapContent::Grid(new)) => same_grid(old, new),
        (MapContent::Pane(old), MapContent::Pane(new)) => same_pane(old, new),
        (MapContent::Message(old), MapContent::Message(new)) => same_message(old, new),
        (MapContent::SectionedItem(old), MapContent::SectionedItem(new)) => {
            same_sectioned(old, new)
        }
        _ => false,
    }
}

fn same_list(before: &ListTemplate, after: &ListTemplate) -> bool {
    loading_or(&before.content, |content| {
        same_title(&before.header, &after.header)
            && (after.content.loaded()).is_some_and(|now| same_lists(content, now))
    })
}

fn same_pane(before: &PaneTemplate, after: &PaneTemplate) -> bool {
    loading_or(&before.pane, |pane| {
        same_title(&before.header, &after.header)
            && (after.pane.loaded()).is_some_and(|now| same_rows(&pane.rows, &now.rows))
    })
}

fn same_message(before: &MessageTemplate, after: &MessageTemplate) -> bool {
    loading_or(&before.body, |body| {
        same_title(&before.header, &after.header) && after.body.loaded() == Some(body)
    })
}

fn same_sectioned(before: &SectionedItemTemplate, after: &SectionedItemTemplate) -> bool {
    loading_or(&before.sections, |sections| {
        before.header.as_ref().and_then(Header::title)
            == after.header.as_ref().and_then(Header::title)
            && (after.sections.loaded()).is_some_and(|now| same_sections(sections, now))
    })
}

fn same_sections(before: &[Section], after: &[Section]) -> bool {
    before.len() == after.len()
        && before.iter().zip(after).all(|(old, new)| {
            old.title == new.title
                && match (&old.items, &new.items) {
                    (SectionItems::Rows(old), SectionItems::Rows(new)) => {
                        same_rows(&old.items, &new.items)
                    }
                    (SectionItems::Grid(old), SectionItems::Grid(new)) => {
                        old.items.items.len() == new.items.items.len()
                            && (old.items.items.iter().zip(&new.items.items))
                                .all(|(old, new)| old.title == new.title)
                    }
                    (SectionItems::Chips(old), SectionItems::Chips(new)) => {
                        old.len() == new.len()
                            && old.iter().zip(new).all(|(old, new)| old.title == new.title)
                    }
                    _ => false,
                }
        })
}
