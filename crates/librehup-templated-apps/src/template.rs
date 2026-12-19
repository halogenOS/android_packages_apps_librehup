// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
mod calls;
mod input;
mod lists;
mod map;
mod messages;

pub use calls::{
    Caller, InCallTemplate, KeypadKey, MediaPlaybackTemplate, TelephoneKeypadTemplate,
};
pub use input::{
    InputKind, KeyboardKind, SearchTemplate, SignInInput, SignInMethod, SignInTemplate,
};
pub use lists::{
    AlphabeticalIndexing, GridTemplate, ListContent, ListTemplate, SectionedItemTemplate, Tab,
    TabTemplate,
};
pub use map::{
    MapContent, MapControls, MapTemplate, MapTemplateContent, MapWithContentTemplate,
    NavigationTemplate, PlaceListMapTemplate, PlaceListNavigationTemplate,
    RoutePreviewNavigationTemplate,
};
pub use messages::{LongMessageTemplate, MessageBody, MessageTemplate, PaneTemplate};

#[derive(Clone, Debug, PartialEq)]
pub enum Loadable<T> {
    Loading,
    Loaded(T),
}

impl<T> Loadable<T> {
    #[must_use]
    pub const fn loaded(&self) -> Option<&T> {
        match self {
            Self::Loading => None,
            Self::Loaded(content) => Some(content),
        }
    }

    #[must_use]
    pub const fn is_loading(&self) -> bool {
        matches!(self, Self::Loading)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Template {
    Navigation(NavigationTemplate),
    MapWithContent(MapWithContentTemplate),
    Map(MapTemplate),
    PlaceListNavigation(PlaceListNavigationTemplate),
    RoutePreviewNavigation(RoutePreviewNavigationTemplate),
    PlaceListMap(PlaceListMapTemplate),
    List(ListTemplate),
    Grid(GridTemplate),
    Pane(PaneTemplate),
    Message(MessageTemplate),
    LongMessage(LongMessageTemplate),
    Search(SearchTemplate),
    SignIn(SignInTemplate),
    Tab(TabTemplate),
    SectionedItem(SectionedItemTemplate),
    MediaPlayback(MediaPlaybackTemplate),
    InCall(InCallTemplate),
    TelephoneKeypad(TelephoneKeypadTemplate),
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TemplateKind {
    Navigation,
    MapWithContent,
    Map,
    PlaceListNavigation,
    RoutePreviewNavigation,
    PlaceListMap,
    List,
    Grid,
    Pane,
    Message,
    LongMessage,
    Search,
    SignIn,
    Tab,
    SectionedItem,
    MediaPlayback,
    InCall,
    TelephoneKeypad,
}

impl TemplateKind {
    pub const ALL: [Self; 18] = [
        Self::Navigation,
        Self::MapWithContent,
        Self::Map,
        Self::PlaceListNavigation,
        Self::RoutePreviewNavigation,
        Self::PlaceListMap,
        Self::List,
        Self::Grid,
        Self::Pane,
        Self::Message,
        Self::LongMessage,
        Self::Search,
        Self::SignIn,
        Self::Tab,
        Self::SectionedItem,
        Self::MediaPlayback,
        Self::InCall,
        Self::TelephoneKeypad,
    ];

    #[must_use]
    pub const fn shows_map(self) -> bool {
        matches!(
            self,
            Self::Navigation
                | Self::MapWithContent
                | Self::Map
                | Self::PlaceListNavigation
                | Self::RoutePreviewNavigation
        )
    }

    #[must_use]
    pub const fn starts_task(self) -> bool {
        matches!(self, Self::Navigation)
    }

    #[must_use]
    pub const fn may_end_task(self) -> bool {
        matches!(self, Self::Navigation | Self::Pane | Self::Message)
    }

    #[must_use]
    pub const fn counts_against_quota(self) -> bool {
        !matches!(self, Self::LongMessage | Self::SignIn)
    }
}

impl Template {
    #[must_use]
    pub const fn kind(&self) -> TemplateKind {
        match self {
            Self::Navigation(_) => TemplateKind::Navigation,
            Self::MapWithContent(_) => TemplateKind::MapWithContent,
            Self::Map(_) => TemplateKind::Map,
            Self::PlaceListNavigation(_) => TemplateKind::PlaceListNavigation,
            Self::RoutePreviewNavigation(_) => TemplateKind::RoutePreviewNavigation,
            Self::PlaceListMap(_) => TemplateKind::PlaceListMap,
            Self::List(_) => TemplateKind::List,
            Self::Grid(_) => TemplateKind::Grid,
            Self::Pane(_) => TemplateKind::Pane,
            Self::Message(_) => TemplateKind::Message,
            Self::LongMessage(_) => TemplateKind::LongMessage,
            Self::Search(_) => TemplateKind::Search,
            Self::SignIn(_) => TemplateKind::SignIn,
            Self::Tab(_) => TemplateKind::Tab,
            Self::SectionedItem(_) => TemplateKind::SectionedItem,
            Self::MediaPlayback(_) => TemplateKind::MediaPlayback,
            Self::InCall(_) => TemplateKind::InCall,
            Self::TelephoneKeypad(_) => TemplateKind::TelephoneKeypad,
        }
    }
}
