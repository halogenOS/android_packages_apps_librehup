// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only

use librehup_templated_apps::{
    Header, ItemList, ListContent, ListTemplate, Loadable, RowToggle, SearchTemplate, Template,
    TemplateKind, VehicleHardwareData, ZonedTime,
};
use librehup_vehicle_data::{InvalidValue, Speed, VehicleData};

use crate::fixtures::{list, message, navigation, pane, rows};

fn toggled_list(title: &str, checked: bool) -> Template {
    let mut rows = rows(&[title]);
    for row in &mut rows {
        row.toggle = Some(RowToggle {
            checked,
            enabled: true,
        });
    }
    Template::List(ListTemplate {
        header: Header::titled("Settings"),
        content: Loadable::Loaded(ListContent::Single(ItemList::of(rows))),
        action_strip: None,
        floating_actions: Vec::new(),
    })
}

#[test]
fn a_list_with_the_same_titles_or_after_loading_is_an_update() {
    let shown = list("Parking", &["Zentrum", "Rathaus"]);
    assert!(list("Parking", &["Zentrum", "Rathaus"]).is_refresh_of(&shown));
    assert!(!list("Parking", &["Zentrum"]).is_refresh_of(&shown));
    assert!(!list("Charging", &["Zentrum", "Rathaus"]).is_refresh_of(&shown));
    assert!(!message("Parking", "x").is_refresh_of(&shown));

    let loading = Template::List(ListTemplate {
        header: Header::titled("Parking"),
        content: Loadable::Loading,
        action_strip: None,
        floating_actions: Vec::new(),
    });
    assert!(list("Anything", &["New"]).is_refresh_of(&loading));
}

#[test]
fn a_row_whose_toggle_flips_may_change_its_title() {
    let shown = toggled_list("Avoid tolls", false);
    assert!(toggled_list("Tolls avoided", true).is_refresh_of(&shown));
    assert!(!toggled_list("Tolls avoided", false).is_refresh_of(&shown));
}

#[test]
fn navigation_and_search_take_any_change_and_messages_only_the_same_text() {
    assert!(navigation().is_refresh_of(&navigation()));
    let search = |text: &str| {
        Template::Search(SearchTemplate {
            header_action: None,
            initial_text: text.to_owned(),
            hint: None,
            results: Loadable::Loading,
            action_strip: None,
            shows_keyboard_first: true,
        })
    };
    assert!(search("Calle San").is_refresh_of(&search("Calle")));
    assert!(message("Paid", "Thanks").is_refresh_of(&message("Paid", "Thanks")));
    assert!(!message("Paid", "Thanks!").is_refresh_of(&message("Paid", "Thanks")));
    assert!(pane("Info").is_refresh_of(&pane("Info")));
}

#[test]
fn each_template_kind_has_its_own_rules() {
    let map_kinds: Vec<TemplateKind> = (TemplateKind::ALL.into_iter())
        .filter(|kind| kind.shows_map())
        .collect();
    assert_eq!(
        map_kinds,
        [
            TemplateKind::Navigation,
            TemplateKind::MapWithContent,
            TemplateKind::Map,
            TemplateKind::PlaceListNavigation,
            TemplateKind::RoutePreviewNavigation,
        ]
    );
}

#[test]
fn the_vehicle_hands_its_speed_to_the_apps() -> Result<(), InvalidValue> {
    let data = VehicleData {
        speed: Some(Speed::new(36.0)?),
        ..VehicleData::default()
    };
    let hardware = VehicleHardwareData::of(&data);
    assert_eq!(hardware.meters_per_second(), Some(10.0));
    Ok(())
}

#[test]
fn an_arrival_reads_as_the_time_of_day_of_its_zone() {
    let arrival = ZonedTime {
        since_epoch_millis: 1_764_942_720_000,
        zone_offset_seconds: -3 * 3600,
    };
    assert_eq!(arrival.hour_and_minute(), Some((10, 52)));
    let before_epoch = ZonedTime {
        since_epoch_millis: -60_000,
        zone_offset_seconds: 0,
    };
    assert_eq!(before_epoch.hour_and_minute(), Some((23, 59)));
}
