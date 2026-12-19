// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::{
    Action, ActionStrip, Grid, Header, ItemList, Loadable, Row, Section, SectionedRows,
    TabContentId, TemplateIcon,
};

use super::Template;

#[derive(Clone, Debug, PartialEq)]
pub enum ListContent {
    Single(ItemList<Row>),
    Sections(Vec<SectionedRows>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ListTemplate {
    pub header: Header,
    pub content: Loadable<ListContent>,
    pub action_strip: Option<ActionStrip>,
    pub floating_actions: Vec<Action>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GridTemplate {
    pub header: Header,
    pub grid: Loadable<Grid>,
    pub action_strip: Option<ActionStrip>,
    pub floating_actions: Vec<Action>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub title: String,
    pub icon: Option<TemplateIcon>,
    pub content_id: TabContentId,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TabTemplate {
    pub header_action: Option<Action>,
    pub tabs: Vec<Tab>,
    pub active: Loadable<(TabContentId, Box<Template>)>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AlphabeticalIndexing {
    Disabled,
    TitleAsIs,
    IgnoringArticlesAndSymbols,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SectionedItemTemplate {
    pub header: Option<Header>,
    pub sections: Loadable<Vec<Section>>,
    pub actions: Vec<Action>,
    pub indexing: AlphabeticalIndexing,
}
