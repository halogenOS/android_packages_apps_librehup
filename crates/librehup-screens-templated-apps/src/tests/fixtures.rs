// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::HashMap;
use std::time::Duration;

use librehup_templated_apps::{
    Action, ActionId, ActionKind, ActionStrip, AlphabeticalIndexing, Bend, Caller, Chip, ChipId,
    Grid, GridImageSize, GridItem, GridItemId, GridItemSize, GridTemplate, Header, ImageShape,
    InCallTemplate, InputKind, ItemList, KeyboardKind, Lane, LaneDirection, LaneShape, ListContent,
    ListTemplate, Loadable, LongMessageTemplate, Maneuver, ManeuverKind, MapContent, MapControls,
    MapTemplate, MapTemplateContent, MapWithContentTemplate, MediaPlaybackTemplate, MessageBody,
    MessageTemplate, NavigationInfo, NavigationTemplate, Pane, PaneTemplate, PlaceListMapTemplate,
    PlaceListNavigationTemplate, RoutePreviewNavigationTemplate, Routing, Row, RowId, RowTap,
    RowToggle, Screen, ScreenId, SearchTemplate, Section, SectionItems, SectionedItemTemplate,
    SessionState, ShownDistance, ShownDistanceUnit, Side, SignInInput, SignInMethod,
    SignInTemplate, StandardIcon, Step, Tab, TabContentId, TabTemplate, TelephoneKeypadTemplate,
    Template, TemplateIcon, TemplateKind, TemplatedApp, TemplatedAppApiLevel, TemplatedAppId,
    TemplatedAppKind, TravelEstimate, Trip, ZonedTime,
};

pub(super) fn nav_app() -> TemplatedAppId {
    TemplatedAppId::new("org.example.nav", "org.example.nav.NavCarAppService")
}

pub(super) fn hosted(
    id: TemplatedAppId,
    label: &str,
    kinds: Vec<TemplatedAppKind>,
) -> TemplatedApp {
    TemplatedApp {
        session: SessionState::Hosted {
            api_level: TemplatedAppApiLevel::new(7),
        },
        ..TemplatedApp::binding(id, label, kinds)
    }
}

pub(super) fn app_showing(template: Template) -> TemplatedApp {
    TemplatedApp {
        screen: Some(Screen {
            id: ScreenId::new("shown"),
            step: 1,
            stack_depth: 1,
            template,
        }),
        ..hosted(nav_app(), "Navigator", vec![TemplatedAppKind::Navigation])
    }
}

pub(super) const fn action_id(id: u64) -> ActionId {
    ActionId::new(id)
}

pub(super) fn action(id: u64, title: &str) -> Action {
    Action::titled(action_id(id), title)
}

pub(super) const fn strip(actions: Vec<Action>) -> ActionStrip {
    ActionStrip { actions }
}

pub(super) fn rows(count: u64) -> Vec<Row> {
    (0..count)
        .map(|id| Row::titled(RowId::new(id), format!("Parkhaus {id}")))
        .collect()
}

pub(super) fn list_of(rows: Vec<Row>) -> Template {
    Template::List(ListTemplate {
        header: Header {
            start: Some(Action::of_kind(action_id(90), ActionKind::Back)),
            ..Header::titled("Parking nearby")
        },
        content: Loadable::Loaded(ListContent::Single(ItemList::of(rows))),
        action_strip: Some(strip(vec![action(91, "Filter")])),
        floating_actions: Vec::new(),
    })
}

pub(super) fn settings_rows() -> Vec<Row> {
    vec![
        Row {
            toggle: Some(RowToggle {
                checked: false,
                enabled: true,
            }),
            ..Row::titled(RowId::new(1), "Avoid tolls")
        },
        Row {
            tap: RowTap::Browses,
            ..Row::titled(RowId::new(2), "Route preferences")
        },
        Row {
            texts: vec!["240 m · 37 free".to_owned()],
            numeric_decoration: Some(1),
            ..Row::titled(RowId::new(3), "Parkhaus Zentrum")
        },
    ]
}

fn icon() -> TemplateIcon {
    TemplateIcon::standard(StandardIcon::AppIcon)
}

pub(super) fn grid() -> Grid {
    Grid {
        items: ItemList::of(
            (0..3)
                .map(|id| GridItem {
                    id: GridItemId::new(id),
                    title: Some(format!("Station {id}")),
                    text: None,
                    image: Some(librehup_templated_apps::GridImage {
                        icon: icon(),
                        size: GridImageSize::Large,
                    }),
                    loading: false,
                    tappable: true,
                })
                .collect(),
        ),
        item_size: GridItemSize::Medium,
        image_shape: ImageShape::Circle,
    }
}

pub(super) fn message() -> MessageTemplate {
    MessageTemplate {
        header: Header::titled("Speed camera"),
        body: Loadable::Loaded(MessageBody {
            icon: Some(TemplateIcon::standard(StandardIcon::Alert)),
            message: "Speed camera in 400 m".to_owned(),
            debug_message: None,
        }),
        actions: vec![action(10, "Dismiss")],
        action_strip: None,
    }
}

pub(super) fn search(shows_keyboard_first: bool) -> SearchTemplate {
    SearchTemplate {
        header_action: Some(Action::of_kind(action_id(90), ActionKind::Back)),
        initial_text: String::new(),
        hint: Some("Search places".to_owned()),
        results: Loadable::Loaded(ItemList::of(rows(2))),
        action_strip: None,
        shows_keyboard_first,
    }
}

pub(super) fn sign_in(kind: InputKind) -> SignInTemplate {
    SignInTemplate {
        header: Header::titled("Sign in"),
        method: Loadable::Loaded(SignInMethod::Input(SignInInput {
            hint: Some("Email".to_owned()),
            default_value: None,
            error_message: Some("Unknown account".to_owned()),
            kind,
            keyboard: KeyboardKind::Email,
            shows_keyboard_first: false,
        })),
        instructions: Some("Sign in to sync your places".to_owned()),
        additional_text: None,
        actions: Vec::new(),
        action_strip: None,
    }
}

pub(super) fn keypad(number: &str) -> TelephoneKeypadTemplate {
    TelephoneKeypadTemplate {
        header: Some(Header::titled("Dial")),
        phone_number: number.to_owned(),
        primary_action: Some(Action::of_kind(action_id(20), ActionKind::Custom)),
        key_texts: HashMap::from([(librehup_templated_apps::KeypadKey::Two, "ABC".to_owned())]),
    }
}

pub(super) fn tabs() -> TabTemplate {
    let tab = |id: &str, title: &str| Tab {
        title: title.to_owned(),
        icon: Some(icon()),
        content_id: TabContentId::new(id),
    };
    TabTemplate {
        header_action: Some(Action::of_kind(action_id(30), ActionKind::AppIcon)),
        tabs: vec![tab("recent", "Recent"), tab("saved", "Saved")],
        active: Loadable::Loaded((TabContentId::new("recent"), Box::new(list_of(rows(2))))),
    }
}

pub(super) fn sections() -> SectionedItemTemplate {
    SectionedItemTemplate {
        header: Some(Header::titled("Charging")),
        sections: Loadable::Loaded(vec![
            Section {
                title: Some("Connectors".to_owned()),
                no_items_message: None,
                items: SectionItems::Chips(vec![Chip {
                    id: ChipId::new(5),
                    title: "CCS".to_owned(),
                    start_icon: None,
                    end_icon: None,
                    selected: true,
                }]),
            },
            Section {
                title: Some("Stations".to_owned()),
                no_items_message: None,
                items: SectionItems::Grid(grid()),
            },
            Section {
                title: Some("Favourites".to_owned()),
                no_items_message: Some("No favourites yet".to_owned()),
                items: SectionItems::Rows(ItemList::of(Vec::new())),
            },
        ]),
        actions: Vec::new(),
        indexing: AlphabeticalIndexing::Disabled,
    }
}

pub(super) fn right_turn() -> Step {
    let lane = |shape, recommended| Lane {
        directions: vec![LaneDirection { shape, recommended }],
    };
    let right = LaneShape::Turn {
        bend: Bend::Normal,
        side: Side::Right,
    };
    Step {
        maneuver: Some(Maneuver {
            kind: ManeuverKind::Turn {
                bend: Bend::Normal,
                side: Side::Right,
            },
            icon: None,
        }),
        lanes: vec![lane(LaneShape::Straight, false), lane(right, true)],
        lanes_image: None,
        cue: None,
        road: Some("Calle San Martín".to_owned()),
    }
}

pub(super) fn left_turn() -> Step {
    Step {
        maneuver: Some(Maneuver {
            kind: ManeuverKind::Turn {
                bend: Bend::Normal,
                side: Side::Left,
            },
            icon: None,
        }),
        lanes: Vec::new(),
        lanes_image: None,
        cue: None,
        road: Some("Avenida del Libertador".to_owned()),
    }
}

pub(super) const fn meters(value: f64) -> ShownDistance {
    ShownDistance {
        value,
        unit: ShownDistanceUnit::Meters,
    }
}

pub(super) fn arrival() -> TravelEstimate {
    TravelEstimate {
        remaining_distance: Some(ShownDistance {
            value: 8.4,
            unit: ShownDistanceUnit::KilometersOneDecimal,
        }),
        remaining_time: Some(Duration::from_mins(12)),
        arrival: Some(ZonedTime {
            since_epoch_millis: 1_764_945_120_000,
            zone_offset_seconds: 0,
        }),
        ..TravelEstimate::new()
    }
}

pub(super) const ARRIVAL: &str = "14:32 · 12 min · 8.4 km";

pub(super) fn navigation() -> NavigationTemplate {
    NavigationTemplate {
        info: Some(NavigationInfo::Routing(Loadable::Loaded(Box::new(
            Routing {
                current_step: right_turn(),
                current_distance: meters(350.0),
                next_step: Some(left_turn()),
                junction_image: None,
            },
        )))),
        destination_estimate: Some(arrival()),
        action_strip: Some(strip(vec![action(40, "Search")])),
        map: MapControls {
            action_strip: Some(strip(vec![
                Action::of_kind(action_id(41), ActionKind::Pan),
                action(42, "Zoom in"),
            ])),
            follows_pan_mode: true,
        },
        background: None,
    }
}

pub(super) fn trip() -> Trip {
    Trip {
        destination: None,
        current_step: Some(right_turn()),
        next_step: Some(left_turn()),
        step_estimate: Some(TravelEstimate {
            remaining_distance: Some(meters(350.0)),
            ..TravelEstimate::new()
        }),
        destination_estimate: Some(arrival()),
        current_road: None,
        loading: false,
    }
}

fn map_controls() -> MapControls {
    MapControls {
        action_strip: Some(strip(vec![Action::of_kind(action_id(41), ActionKind::Pan)])),
        follows_pan_mode: true,
    }
}

fn places() -> Loadable<ItemList<Row>> {
    Loadable::Loaded(ItemList::of(rows(3)))
}

pub(super) fn place_list_navigation(refreshes_on_request: bool) -> PlaceListNavigationTemplate {
    PlaceListNavigationTemplate {
        header: Header::titled("Places"),
        items: places(),
        action_strip: None,
        map: map_controls(),
        refreshes_on_request,
    }
}

pub(super) fn place_list_map(refreshes_on_request: bool) -> PlaceListMapTemplate {
    PlaceListMapTemplate {
        header: Header::titled("Parking"),
        items: places(),
        action_strip: None,
        anchor: None,
        shows_current_location: true,
        refreshes_on_request,
    }
}

pub(super) fn template_of(kind: TemplateKind) -> Template {
    let map = map_controls;
    match kind {
        TemplateKind::Navigation => Template::Navigation(navigation()),
        TemplateKind::MapWithContent => Template::MapWithContent(MapWithContentTemplate {
            content: Box::new(MapContent::Message(message())),
            action_strip: None,
            map: map(),
        }),
        TemplateKind::Map => Template::Map(MapTemplate {
            header: Some(Header::titled("Nearby")),
            content: Some(MapTemplateContent::Pane(Loadable::Loaded(Pane {
                rows: rows(2),
                image: None,
                actions: vec![action(50, "Go")],
            }))),
            action_strip: None,
            map: map(),
        }),
        TemplateKind::PlaceListNavigation => {
            Template::PlaceListNavigation(place_list_navigation(false))
        }
        TemplateKind::RoutePreviewNavigation => {
            Template::RoutePreviewNavigation(RoutePreviewNavigationTemplate {
                header: Header::titled("Routes"),
                items: Loadable::Loaded(ItemList {
                    selected: Some(0),
                    ..ItemList::of(rows(2))
                }),
                navigate: Some(action(51, "Go")),
                action_strip: None,
                map: map(),
            })
        }
        TemplateKind::PlaceListMap => Template::PlaceListMap(place_list_map(false)),
        TemplateKind::List => list_of(settings_rows()),
        TemplateKind::Grid => Template::Grid(GridTemplate {
            header: Header::titled("Stations"),
            grid: Loadable::Loaded(grid()),
            action_strip: None,
            floating_actions: vec![action(52, "Map")],
        }),
        TemplateKind::Pane => Template::Pane(PaneTemplate {
            header: Header::titled("Parkhaus Zentrum"),
            pane: Loadable::Loaded(Pane {
                rows: rows(2),
                image: Some(icon()),
                actions: vec![action(53, "Navigate")],
            }),
            action_strip: None,
        }),
        TemplateKind::Message => Template::Message(message()),
        TemplateKind::LongMessage => Template::LongMessage(LongMessageTemplate {
            header: Header::titled("Terms"),
            message: "These terms apply to every trip.".to_owned(),
            actions: vec![action(54, "Accept")],
            action_strip: None,
        }),
        TemplateKind::Search => Template::Search(search(false)),
        TemplateKind::SignIn => Template::SignIn(sign_in(InputKind::Text)),
        TemplateKind::Tab => Template::Tab(tabs()),
        TemplateKind::SectionedItem => Template::SectionedItem(sections()),
        TemplateKind::MediaPlayback => Template::MediaPlayback(MediaPlaybackTemplate {
            header: Some(Header::titled("AntennaPod")),
        }),
        TemplateKind::InCall => Template::InCall(InCallTemplate {
            header: None,
            caller: Loadable::Loaded(Caller {
                icon: Some(icon()),
                title: Some("Ana".to_owned()),
                texts: vec!["0:42".to_owned()],
            }),
            actions: vec![action(55, "Hang up")],
        }),
        TemplateKind::TelephoneKeypad => Template::TelephoneKeypad(keypad("123")),
    }
}
