// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

mod action;
mod app;
mod catalog;
mod display;
mod hardware;
mod ids;
mod interaction;
mod items;
mod look;
mod map;
mod navigation;
mod notices;
mod quota;
mod refresh;
mod template;

pub use action::{Action, ActionFlags, ActionKind, ActionStrip, Header};
pub use app::{Screen, SessionState, TemplatedApp, TemplatedAppApiLevel, TemplatedAppKind};
pub use catalog::{CatalogError, ScreenUpdate, TemplatedAppCatalog};
pub use display::VehicleDisplay;
pub use hardware::VehicleHardwareData;
pub use ids::{
    ActionId, AlertId, ChipId, GridItemId, ImageKey, RowId, ScreenId, SuggestionId, TabContentId,
    TemplatedAppId,
};
pub use interaction::TemplatedAppInteraction;
pub use items::{
    Chip, Grid, GridImage, GridImageSize, GridItem, GridItemSize, ImageShape, ItemList, Location,
    Pane, Place, PlaceMarker, Row, RowImage, RowImageSize, RowTap, RowToggle, Section,
    SectionItems, SectionedRows,
};
pub use look::{IconImage, StandardIcon, TemplateColor, TemplateIcon};
pub use map::{MapGesture, MapViewport, VisibleArea};
pub use navigation::{
    Bend, Destination, DestinationSide, FerryKind, Lane, LaneDirection, LaneShape, Maneuver,
    ManeuverKind, NavigationInfo, NavigationMessage, OffRampBend, Rotation, Routing, ShownDistance,
    ShownDistanceUnit, Side, Step, TravelEstimate, Trip, ZonedTime,
};
pub use notices::{Alert, Suggestion, Toast, ToastLength};
pub use quota::{QuotaError, TEMPLATES_PER_TASK, TemplateTask};
pub use template::{
    AlphabeticalIndexing, Caller, GridTemplate, InCallTemplate, InputKind, KeyboardKind, KeypadKey,
    ListContent, ListTemplate, Loadable, LongMessageTemplate, MapContent, MapControls, MapTemplate,
    MapTemplateContent, MapWithContentTemplate, MediaPlaybackTemplate, MessageBody,
    MessageTemplate, NavigationTemplate, PaneTemplate, PlaceListMapTemplate,
    PlaceListNavigationTemplate, RoutePreviewNavigationTemplate, SearchTemplate,
    SectionedItemTemplate, SignInInput, SignInMethod, SignInTemplate, Tab, TabTemplate,
    TelephoneKeypadTemplate, Template, TemplateKind,
};
