// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::HashMap;

use librehup_templated_apps::{
    Action, AlphabeticalIndexing, Caller, GridTemplate, Header, InCallTemplate, InputKind,
    ItemList, KeyboardKind, KeypadKey, ListContent, ListTemplate, Loadable, LongMessageTemplate,
    MapContent, MapControls, MapTemplate, MapTemplateContent, MapWithContentTemplate,
    MediaPlaybackTemplate, MessageBody, MessageTemplate, NavigationInfo, NavigationTemplate, Pane,
    PaneTemplate, Place, PlaceListMapTemplate, PlaceListNavigationTemplate,
    RoutePreviewNavigationTemplate, Row, SearchTemplate, Section, SectionedItemTemplate,
    SectionedRows, SignInInput, SignInMethod, SignInTemplate, Tab, TabContentId, TabTemplate,
    TelephoneKeypadTemplate, Template, TemplateColor, TravelEstimate,
};
use serde::Deserialize;

use crate::wire::items::{WireGrid, WirePane, WirePlace, WireRows, WireSection, WireSectionedRows};
use crate::wire::look::{
    WireAction, WireActionStrip, WireColor, WireHeader, WireIcon, actions, icon, strip,
};
use crate::wire::navigation::{WireNavigationInfo, WireTravelEstimate};

fn loadable<W, T: From<W>>(content: Option<W>) -> Loadable<T> {
    content.map_or(Loadable::Loading, |content| {
        Loadable::Loaded(content.into())
    })
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireMapControls {
    action_strip: Option<WireActionStrip>,
    follows_pan_mode: bool,
}

impl From<WireMapControls> for MapControls {
    fn from(controls: WireMapControls) -> Self {
        Self {
            action_strip: strip(controls.action_strip),
            follows_pan_mode: controls.follows_pan_mode,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireNavigation {
    info: Option<WireNavigationInfo>,
    destination_estimate: Option<WireTravelEstimate>,
    action_strip: Option<WireActionStrip>,
    map: WireMapControls,
    background: Option<WireColor>,
}

impl From<WireNavigation> for NavigationTemplate {
    fn from(template: WireNavigation) -> Self {
        Self {
            info: template.info.map(NavigationInfo::from),
            destination_estimate: template.destination_estimate.map(TravelEstimate::from),
            action_strip: strip(template.action_strip),
            map: template.map.into(),
            background: template.background.map(TemplateColor::from),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum WireListContent {
    Single { rows: WireRows },
    Sections { sections: Vec<WireSectionedRows> },
}

impl From<WireListContent> for ListContent {
    fn from(content: WireListContent) -> Self {
        match content {
            WireListContent::Single { rows } => Self::Single(rows.into_list()),
            WireListContent::Sections { sections } => {
                Self::Sections(sections.into_iter().map(SectionedRows::from).collect())
            }
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireList {
    header: WireHeader,
    content: Option<WireListContent>,
    action_strip: Option<WireActionStrip>,
    floating_actions: Vec<WireAction>,
}

impl From<WireList> for ListTemplate {
    fn from(template: WireList) -> Self {
        Self {
            header: template.header.into(),
            content: loadable(template.content),
            action_strip: strip(template.action_strip),
            floating_actions: actions(template.floating_actions),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireGridTemplate {
    header: WireHeader,
    grid: Option<WireGrid>,
    action_strip: Option<WireActionStrip>,
    floating_actions: Vec<WireAction>,
}

impl From<WireGridTemplate> for GridTemplate {
    fn from(template: WireGridTemplate) -> Self {
        Self {
            header: template.header.into(),
            grid: loadable(template.grid),
            action_strip: strip(template.action_strip),
            floating_actions: actions(template.floating_actions),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WirePaneTemplate {
    header: WireHeader,
    pane: Option<WirePane>,
    action_strip: Option<WireActionStrip>,
}

impl From<WirePaneTemplate> for PaneTemplate {
    fn from(template: WirePaneTemplate) -> Self {
        Self {
            header: template.header.into(),
            pane: loadable(template.pane),
            action_strip: strip(template.action_strip),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireMessageBody {
    icon: Option<WireIcon>,
    message: String,
    debug_message: Option<String>,
}

impl From<WireMessageBody> for MessageBody {
    fn from(body: WireMessageBody) -> Self {
        Self {
            icon: icon(body.icon),
            message: body.message,
            debug_message: body.debug_message,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireMessage {
    header: WireHeader,
    body: Option<WireMessageBody>,
    actions: Vec<WireAction>,
    action_strip: Option<WireActionStrip>,
}

impl From<WireMessage> for MessageTemplate {
    fn from(template: WireMessage) -> Self {
        Self {
            header: template.header.into(),
            body: loadable(template.body),
            actions: actions(template.actions),
            action_strip: strip(template.action_strip),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireLongMessage {
    header: WireHeader,
    message: String,
    actions: Vec<WireAction>,
    action_strip: Option<WireActionStrip>,
}

impl From<WireLongMessage> for LongMessageTemplate {
    fn from(template: WireLongMessage) -> Self {
        Self {
            header: template.header.into(),
            message: template.message,
            actions: actions(template.actions),
            action_strip: strip(template.action_strip),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireIndexing {
    Disabled,
    TitleAsIs,
    IgnoringArticlesAndSymbols,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireSectionedItem {
    header: Option<WireHeader>,
    sections: Option<Vec<WireSection>>,
    actions: Vec<WireAction>,
    indexing: WireIndexing,
}

impl From<WireSectionedItem> for SectionedItemTemplate {
    fn from(template: WireSectionedItem) -> Self {
        Self {
            header: template.header.map(Header::from),
            sections: template.sections.map_or(Loadable::Loading, |sections| {
                Loadable::Loaded(sections.into_iter().map(Section::from).collect())
            }),
            actions: actions(template.actions),
            indexing: match template.indexing {
                WireIndexing::Disabled => AlphabeticalIndexing::Disabled,
                WireIndexing::TitleAsIs => AlphabeticalIndexing::TitleAsIs,
                WireIndexing::IgnoringArticlesAndSymbols => {
                    AlphabeticalIndexing::IgnoringArticlesAndSymbols
                }
            },
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum WireMapContent {
    List(WireList),
    Grid(WireGridTemplate),
    Pane(WirePaneTemplate),
    Message(WireMessage),
    SectionedItem(WireSectionedItem),
}

impl From<WireMapContent> for MapContent {
    fn from(content: WireMapContent) -> Self {
        match content {
            WireMapContent::List(template) => Self::List(template.into()),
            WireMapContent::Grid(template) => Self::Grid(template.into()),
            WireMapContent::Pane(template) => Self::Pane(template.into()),
            WireMapContent::Message(template) => Self::Message(template.into()),
            WireMapContent::SectionedItem(template) => Self::SectionedItem(template.into()),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireMapWithContent {
    content: WireMapContent,
    action_strip: Option<WireActionStrip>,
    map: WireMapControls,
}

impl From<WireMapWithContent> for MapWithContentTemplate {
    fn from(template: WireMapWithContent) -> Self {
        Self {
            content: Box::new(template.content.into()),
            action_strip: strip(template.action_strip),
            map: template.map.into(),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum WireMapTemplateContent {
    Pane { pane: Option<WirePane> },
    Items { rows: WireRows },
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireMap {
    header: Option<WireHeader>,
    content: Option<WireMapTemplateContent>,
    action_strip: Option<WireActionStrip>,
    map: WireMapControls,
}

impl From<WireMap> for MapTemplate {
    fn from(template: WireMap) -> Self {
        Self {
            header: template.header.map(Header::from),
            content: template.content.map(|content| match content {
                WireMapTemplateContent::Pane { pane } => {
                    MapTemplateContent::Pane(loadable::<WirePane, Pane>(pane))
                }
                WireMapTemplateContent::Items { rows } => {
                    MapTemplateContent::Items(rows.into_list())
                }
            }),
            action_strip: strip(template.action_strip),
            map: template.map.into(),
        }
    }
}

fn rows(rows: Option<WireRows>) -> Loadable<ItemList<Row>> {
    rows.map_or(Loadable::Loading, |rows| Loadable::Loaded(rows.into_list()))
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WirePlaceListNavigation {
    header: WireHeader,
    items: Option<WireRows>,
    action_strip: Option<WireActionStrip>,
    map: WireMapControls,
    refreshes_on_request: bool,
}

impl From<WirePlaceListNavigation> for PlaceListNavigationTemplate {
    fn from(template: WirePlaceListNavigation) -> Self {
        Self {
            header: template.header.into(),
            items: rows(template.items),
            action_strip: strip(template.action_strip),
            map: template.map.into(),
            refreshes_on_request: template.refreshes_on_request,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireRoutePreviewNavigation {
    header: WireHeader,
    items: Option<WireRows>,
    navigate: Option<WireAction>,
    action_strip: Option<WireActionStrip>,
    map: WireMapControls,
}

impl From<WireRoutePreviewNavigation> for RoutePreviewNavigationTemplate {
    fn from(template: WireRoutePreviewNavigation) -> Self {
        Self {
            header: template.header.into(),
            items: rows(template.items),
            navigate: template.navigate.map(Action::from),
            action_strip: strip(template.action_strip),
            map: template.map.into(),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WirePlaceListMap {
    header: WireHeader,
    items: Option<WireRows>,
    action_strip: Option<WireActionStrip>,
    anchor: Option<WirePlace>,
    shows_current_location: bool,
    refreshes_on_request: bool,
}

impl From<WirePlaceListMap> for PlaceListMapTemplate {
    fn from(template: WirePlaceListMap) -> Self {
        Self {
            header: template.header.into(),
            items: rows(template.items),
            action_strip: strip(template.action_strip),
            anchor: template.anchor.map(Place::from),
            shows_current_location: template.shows_current_location,
            refreshes_on_request: template.refreshes_on_request,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireSearch {
    header_action: Option<WireAction>,
    initial_text: String,
    hint: Option<String>,
    results: Option<WireRows>,
    action_strip: Option<WireActionStrip>,
    shows_keyboard_first: bool,
}

impl From<WireSearch> for SearchTemplate {
    fn from(template: WireSearch) -> Self {
        Self {
            header_action: template.header_action.map(Action::from),
            initial_text: template.initial_text,
            hint: template.hint,
            results: rows(template.results),
            action_strip: strip(template.action_strip),
            shows_keyboard_first: template.shows_keyboard_first,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireInputKind {
    Text,
    Password,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum WireKeyboardKind {
    Default,
    Email,
    Phone,
    Number,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireSignInInput {
    hint: Option<String>,
    default_value: Option<String>,
    error_message: Option<String>,
    kind: WireInputKind,
    keyboard: WireKeyboardKind,
    shows_keyboard_first: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum WireSignInMethod {
    Input(WireSignInInput),
    Pin { pin: String },
    QrCode { url: String },
    Provider { action: WireAction },
}

impl From<WireSignInMethod> for SignInMethod {
    fn from(method: WireSignInMethod) -> Self {
        match method {
            WireSignInMethod::Input(input) => Self::Input(SignInInput {
                hint: input.hint,
                default_value: input.default_value,
                error_message: input.error_message,
                kind: match input.kind {
                    WireInputKind::Text => InputKind::Text,
                    WireInputKind::Password => InputKind::Password,
                },
                keyboard: match input.keyboard {
                    WireKeyboardKind::Default => KeyboardKind::Default,
                    WireKeyboardKind::Email => KeyboardKind::Email,
                    WireKeyboardKind::Phone => KeyboardKind::Phone,
                    WireKeyboardKind::Number => KeyboardKind::Number,
                },
                shows_keyboard_first: input.shows_keyboard_first,
            }),
            WireSignInMethod::Pin { pin } => Self::Pin(pin),
            WireSignInMethod::QrCode { url } => Self::QrCode(url),
            WireSignInMethod::Provider { action } => Self::Provider(action.into()),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireSignIn {
    header: WireHeader,
    method: Option<WireSignInMethod>,
    instructions: Option<String>,
    additional_text: Option<String>,
    actions: Vec<WireAction>,
    action_strip: Option<WireActionStrip>,
}

impl From<WireSignIn> for SignInTemplate {
    fn from(template: WireSignIn) -> Self {
        Self {
            header: template.header.into(),
            method: loadable(template.method),
            instructions: template.instructions,
            additional_text: template.additional_text,
            actions: actions(template.actions),
            action_strip: strip(template.action_strip),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireTab {
    title: String,
    icon: Option<WireIcon>,
    content_id: String,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireActiveTab {
    content_id: String,
    template: Box<WireTemplate>,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireTabTemplate {
    header_action: Option<WireAction>,
    tabs: Vec<WireTab>,
    active: Option<WireActiveTab>,
}

impl From<WireTabTemplate> for TabTemplate {
    fn from(template: WireTabTemplate) -> Self {
        Self {
            header_action: template.header_action.map(Action::from),
            tabs: (template.tabs.into_iter())
                .map(|tab| Tab {
                    title: tab.title,
                    icon: icon(tab.icon),
                    content_id: TabContentId::new(tab.content_id),
                })
                .collect(),
            active: template.active.map_or(Loadable::Loading, |active| {
                Loadable::Loaded((
                    TabContentId::new(active.content_id),
                    Box::new((*active.template).into()),
                ))
            }),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireMediaPlayback {
    header: Option<WireHeader>,
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireCaller {
    icon: Option<WireIcon>,
    title: Option<String>,
    texts: Vec<String>,
}

impl From<WireCaller> for Caller {
    fn from(caller: WireCaller) -> Self {
        Self {
            icon: icon(caller.icon),
            title: caller.title,
            texts: caller.texts,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireInCall {
    header: Option<WireHeader>,
    caller: Option<WireCaller>,
    actions: Vec<WireAction>,
}

impl From<WireInCall> for InCallTemplate {
    fn from(template: WireInCall) -> Self {
        Self {
            header: template.header.map(Header::from),
            caller: loadable(template.caller),
            actions: actions(template.actions),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq)]
pub(super) enum WireKeypadKey {
    #[serde(rename = "1")]
    One,
    #[serde(rename = "2")]
    Two,
    #[serde(rename = "3")]
    Three,
    #[serde(rename = "4")]
    Four,
    #[serde(rename = "5")]
    Five,
    #[serde(rename = "6")]
    Six,
    #[serde(rename = "7")]
    Seven,
    #[serde(rename = "8")]
    Eight,
    #[serde(rename = "9")]
    Nine,
    #[serde(rename = "*")]
    Star,
    #[serde(rename = "0")]
    Zero,
    #[serde(rename = "#")]
    Pound,
}

impl From<WireKeypadKey> for KeypadKey {
    fn from(key: WireKeypadKey) -> Self {
        match key {
            WireKeypadKey::One => Self::One,
            WireKeypadKey::Two => Self::Two,
            WireKeypadKey::Three => Self::Three,
            WireKeypadKey::Four => Self::Four,
            WireKeypadKey::Five => Self::Five,
            WireKeypadKey::Six => Self::Six,
            WireKeypadKey::Seven => Self::Seven,
            WireKeypadKey::Eight => Self::Eight,
            WireKeypadKey::Nine => Self::Nine,
            WireKeypadKey::Star => Self::Star,
            WireKeypadKey::Zero => Self::Zero,
            WireKeypadKey::Pound => Self::Pound,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(super) struct WireTelephoneKeypad {
    header: Option<WireHeader>,
    phone_number: String,
    primary_action: Option<WireAction>,
    key_texts: HashMap<WireKeypadKey, String>,
}

impl From<WireTelephoneKeypad> for TelephoneKeypadTemplate {
    fn from(template: WireTelephoneKeypad) -> Self {
        Self {
            header: template.header.map(Header::from),
            phone_number: template.phone_number,
            primary_action: template.primary_action.map(Action::from),
            key_texts: (template.key_texts.into_iter())
                .map(|(key, text)| (key.into(), text))
                .collect(),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum WireTemplate {
    Navigation(WireNavigation),
    MapWithContent(WireMapWithContent),
    Map(WireMap),
    PlaceListNavigation(WirePlaceListNavigation),
    RoutePreviewNavigation(WireRoutePreviewNavigation),
    PlaceListMap(WirePlaceListMap),
    List(WireList),
    Grid(WireGridTemplate),
    Pane(WirePaneTemplate),
    Message(WireMessage),
    LongMessage(WireLongMessage),
    Search(WireSearch),
    SignIn(WireSignIn),
    Tab(WireTabTemplate),
    SectionedItem(WireSectionedItem),
    MediaPlayback(WireMediaPlayback),
    InCall(WireInCall),
    TelephoneKeypad(WireTelephoneKeypad),
}

impl From<WireTemplate> for Template {
    fn from(template: WireTemplate) -> Self {
        match template {
            WireTemplate::Navigation(template) => Self::Navigation(template.into()),
            WireTemplate::MapWithContent(template) => Self::MapWithContent(template.into()),
            WireTemplate::Map(template) => Self::Map(template.into()),
            WireTemplate::PlaceListNavigation(template) => {
                Self::PlaceListNavigation(template.into())
            }
            WireTemplate::RoutePreviewNavigation(template) => {
                Self::RoutePreviewNavigation(template.into())
            }
            WireTemplate::PlaceListMap(template) => Self::PlaceListMap(template.into()),
            WireTemplate::List(template) => Self::List(template.into()),
            WireTemplate::Grid(template) => Self::Grid(template.into()),
            WireTemplate::Pane(template) => Self::Pane(template.into()),
            WireTemplate::Message(template) => Self::Message(template.into()),
            WireTemplate::LongMessage(template) => Self::LongMessage(template.into()),
            WireTemplate::Search(template) => Self::Search(template.into()),
            WireTemplate::SignIn(template) => Self::SignIn(template.into()),
            WireTemplate::Tab(template) => Self::Tab(template.into()),
            WireTemplate::SectionedItem(template) => Self::SectionedItem(template.into()),
            WireTemplate::MediaPlayback(template) => Self::MediaPlayback(MediaPlaybackTemplate {
                header: template.header.map(Header::from),
            }),
            WireTemplate::InCall(template) => Self::InCall(template.into()),
            WireTemplate::TelephoneKeypad(template) => Self::TelephoneKeypad(template.into()),
        }
    }
}
