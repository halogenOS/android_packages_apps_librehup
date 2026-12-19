// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::{
    Action, ActionStrip, Header, ItemList, Loadable, NavigationInfo, Pane, Place, Row,
    TemplateColor, TravelEstimate,
};

use super::{GridTemplate, ListTemplate, MessageTemplate, PaneTemplate, SectionedItemTemplate};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapControls {
    pub action_strip: Option<ActionStrip>,
    pub follows_pan_mode: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NavigationTemplate {
    pub info: Option<NavigationInfo>,
    pub destination_estimate: Option<TravelEstimate>,
    pub action_strip: Option<ActionStrip>,
    pub map: MapControls,
    pub background: Option<TemplateColor>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MapContent {
    List(ListTemplate),
    Grid(GridTemplate),
    Pane(PaneTemplate),
    Message(MessageTemplate),
    SectionedItem(SectionedItemTemplate),
}

#[derive(Clone, Debug, PartialEq)]
pub struct MapWithContentTemplate {
    pub content: Box<MapContent>,
    pub action_strip: Option<ActionStrip>,
    pub map: MapControls,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MapTemplateContent {
    Pane(Loadable<Pane>),
    Items(ItemList<Row>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct MapTemplate {
    pub header: Option<Header>,
    pub content: Option<MapTemplateContent>,
    pub action_strip: Option<ActionStrip>,
    pub map: MapControls,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlaceListNavigationTemplate {
    pub header: Header,
    pub items: Loadable<ItemList<Row>>,
    pub action_strip: Option<ActionStrip>,
    pub map: MapControls,
    pub refreshes_on_request: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RoutePreviewNavigationTemplate {
    pub header: Header,
    pub items: Loadable<ItemList<Row>>,
    pub navigate: Option<Action>,
    pub action_strip: Option<ActionStrip>,
    pub map: MapControls,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlaceListMapTemplate {
    pub header: Header,
    pub items: Loadable<ItemList<Row>>,
    pub action_strip: Option<ActionStrip>,
    pub anchor: Option<Place>,
    pub shows_current_location: bool,
    pub refreshes_on_request: bool,
}
