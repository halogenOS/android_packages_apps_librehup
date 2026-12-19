// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::time::Duration;

use librehup_templated_apps::{
    ActionId, ActionKind, AlertId, IconImage, ImageKey, KeypadKey, ListContent, Loadable,
    ManeuverKind, MapTemplateContent, NavigationInfo, RowId, Side, SignInMethod, StandardIcon,
    TabContentId, Template, TemplateColor, TemplateKind, TemplatedAppId, TemplatedAppKind,
};
use serde_json::{Value, json};

use super::{read_alert, read_listing, read_screen, read_suggestions, read_trip};

fn action(id: u64) -> Value {
    json!({
        "id": id,
        "kind": "custom",
        "title": "Go",
        "icon": {"image": {"picture": 7}, "tint": "red"},
        "background": {"custom": {"light": 1, "dark": 2}},
        "enabled": true,
        "flags": {"primary": true, "persistent": false, "default": false}
    })
}

fn header() -> Value {
    json!({"title": "Places", "start": {
        "id": 1, "kind": "back", "title": null, "icon": null, "background": null,
        "enabled": true,
        "flags": {"primary": false, "persistent": false, "default": false}
    }, "end": [action(2)]})
}

fn row(id: u64) -> Value {
    json!({
        "id": id,
        "title": "Home",
        "texts": ["Main street 1"],
        "image": {"icon": {"image": {"standard": "app_icon"}, "tint": null}, "size": "small"},
        "end_image": null,
        "actions": [action(3)],
        "numeric_decoration": 4,
        "toggle": {"checked": true, "enabled": true},
        "tap": "browses",
        "enabled": true,
        "place": {"latitude": 48.1, "longitude": 11.5, "marker": {
            "label": "A", "color": "blue", "icon": null
        }}
    })
}

fn rows() -> Value {
    json!({"items": [row(10), row(11)], "selected": 1, "no_items_message": "Nothing here"})
}

fn strip() -> Value {
    json!({"actions": [action(4)]})
}

fn map() -> Value {
    json!({"action_strip": strip(), "follows_pan_mode": true})
}

fn estimate() -> Value {
    json!({
        "remaining_distance": {"value": 1.5, "unit": "kilometers_one_decimal"},
        "remaining_seconds": 600,
        "arrival": {"since_epoch_millis": 1_000, "zone_offset_seconds": 3_600},
        "remaining_time_color": "green",
        "remaining_distance_color": null,
        "trip_text": "via A9",
        "trip_icon": null
    })
}

fn step() -> Value {
    json!({
        "maneuver": {"kind": {"type": "turn", "bend": "sharp", "side": "left"}, "icon": null},
        "lanes": [{"directions": [{"shape": {"type": "straight"}, "recommended": true}]}],
        "lanes_image": null,
        "cue": "Turn left",
        "road": "Main street"
    })
}

fn screen(template: &Value) -> Template {
    let json = json!({"screen_id": "1", "stack_depth": 2, "template": template}).to_string();
    match read_screen(&json) {
        Ok(update) => {
            assert_eq!(update.stack_depth, 2);
            update.template
        }
        Err(error) => panic!("the screen does not read: {error}"),
    }
}

fn every_template() -> Vec<Value> {
    let list = json!({"header": header(), "content": {"type": "single", "rows": rows()},
        "action_strip": strip(), "floating_actions": [action(5)]});
    let grid = json!({"header": header(), "grid": {"items": {"items": [{
        "id": 20, "title": "Fuel", "text": null,
        "image": {"icon": {"image": {"picture": 8}, "tint": null}, "size": "large"},
        "loading": false, "tappable": true
    }], "selected": null, "no_items_message": null}, "item_size": "medium", "image_shape": "circle"},
        "action_strip": null, "floating_actions": []});
    let pane = json!({"header": header(), "pane": {"rows": [row(12)], "image": null,
        "actions": [action(6)]}, "action_strip": null});
    let message = json!({"header": header(), "body": {"icon": null, "message": "Done",
        "debug_message": null}, "actions": [], "action_strip": null});
    let sectioned = json!({"header": null, "sections": [{
        "title": "Recent", "no_items_message": null,
        "items": {"chips": [{"id": 30, "title": "Coffee", "start_icon": null, "end_icon": null,
            "selected": false}]}
    }], "actions": [], "indexing": "title_as_is"});
    let typed = |kind: &str, mut body: Value| {
        if let Value::Object(fields) = &mut body {
            fields.extend([("type".to_owned(), Value::String(kind.to_owned()))]);
        }
        body
    };
    vec![
        json!({"type": "navigation", "info": {"type": "routing", "routing": {
            "current_step": step(),
            "current_distance": {"value": 300.0, "unit": "meters"},
            "next_step": null,
            "junction_image": null
        }}, "destination_estimate": estimate(), "action_strip": strip(), "map": map(),
            "background": "primary"}),
        json!({"type": "map_with_content", "content": typed("list", list.clone()),
            "action_strip": null, "map": map()}),
        json!({"type": "map", "header": header(), "content": {"type": "items", "rows": rows()},
            "action_strip": null, "map": map()}),
        json!({"type": "place_list_navigation", "header": header(), "items": rows(),
            "action_strip": null, "map": map(), "refreshes_on_request": true}),
        json!({"type": "route_preview_navigation", "header": header(), "items": null,
            "navigate": action(9), "action_strip": null, "map": map()}),
        json!({"type": "place_list_map", "header": header(), "items": rows(),
            "action_strip": null, "anchor": null, "shows_current_location": true,
            "refreshes_on_request": false}),
        typed("list", list),
        typed("grid", grid),
        typed("pane", pane),
        typed("message", message),
        json!({"type": "long_message", "header": header(), "message": "Terms",
            "actions": [action(7)], "action_strip": null}),
        json!({"type": "search", "header_action": null, "initial_text": "cof",
            "hint": "Search", "results": rows(), "action_strip": null,
            "shows_keyboard_first": true}),
        json!({"type": "sign_in", "header": header(), "method": {"type": "input",
            "hint": "Password", "default_value": null, "error_message": null,
            "kind": "password", "keyboard": "default", "shows_keyboard_first": true},
            "instructions": null, "additional_text": null, "actions": [],
            "action_strip": null}),
        json!({"type": "tab", "header_action": null, "tabs": [{"title": "Home",
            "icon": {"image": {"standard": "app_icon"}, "tint": null}, "content_id": "home"},
            {"title": "Saved", "icon": null, "content_id": "saved"}],
            "active": {"content_id": "home", "template": typed("sectioned_item", sectioned.clone())}}),
        typed("sectioned_item", sectioned),
        json!({"type": "media_playback", "header": null}),
        json!({"type": "in_call", "header": null, "caller": {"icon": null, "title": "Ada",
            "texts": ["Mobile"]}, "actions": [action(8)]}),
        json!({"type": "telephone_keypad", "header": null, "phone_number": "0123",
            "primary_action": null, "key_texts": {"2": "ABC", "#": "pound"}}),
    ]
}

#[test]
fn reads_every_template_kind_once() {
    let kinds: Vec<TemplateKind> = every_template()
        .iter()
        .map(|template| screen(template).kind())
        .collect();
    assert_eq!(kinds, TemplateKind::ALL);
}

#[test]
fn reads_the_rows_of_a_list() {
    let Template::List(list) = screen(&every_template()[6]) else {
        panic!("a list template reads as another kind");
    };
    let Loadable::Loaded(ListContent::Single(rows)) = list.content else {
        panic!("the list has no rows");
    };
    assert_eq!(rows.selected, Some(1));
    assert_eq!(rows.items[0].id, RowId::new(10));
    assert_eq!(rows.items[0].numeric_decoration, Some(4));
    let action = &rows.items[0].actions[0];
    assert_eq!(action.id, ActionId::new(3));
    assert_eq!(action.kind, ActionKind::Custom);
    assert!(action.flags.primary);
    assert_eq!(
        action.background,
        Some(TemplateColor::Custom { light: 1, dark: 2 })
    );
    let icon = action.icon.as_ref().map(|icon| icon.image);
    assert_eq!(icon, Some(IconImage::Picture(ImageKey::new(7))));
}

#[test]
fn reads_absent_content_as_loading() {
    let Template::RoutePreviewNavigation(preview) = screen(&every_template()[4]) else {
        panic!("a route preview reads as another kind");
    };
    assert!(preview.items.is_loading());
    assert_eq!(
        preview.navigate.map(|navigate| navigate.id),
        Some(ActionId::new(9))
    );
}

#[test]
fn reads_nested_templates() {
    let Template::Tab(tabs) = screen(&every_template()[13]) else {
        panic!("a tab template reads as another kind");
    };
    let Loadable::Loaded((active, template)) = tabs.active else {
        panic!("the active tab has no template");
    };
    assert_eq!(active, TabContentId::new("home"));
    let icons: Vec<bool> = tabs.tabs.iter().map(|tab| tab.icon.is_some()).collect();
    assert_eq!(icons, [true, false]);
    assert_eq!(template.kind(), TemplateKind::SectionedItem);
    let Template::Map(map) = screen(&every_template()[2]) else {
        panic!("a map template reads as another kind");
    };
    assert!(matches!(map.content, Some(MapTemplateContent::Items(_))));
    assert!(map.map.follows_pan_mode);
}

#[test]
fn reads_sign_in_and_keypad_details() {
    let Template::SignIn(sign_in) = screen(&every_template()[12]) else {
        panic!("a sign-in template reads as another kind");
    };
    assert!(matches!(
        sign_in.method,
        Loadable::Loaded(SignInMethod::Input(_))
    ));
    let Template::TelephoneKeypad(keypad) = screen(&every_template()[17]) else {
        panic!("a keypad template reads as another kind");
    };
    assert_eq!(
        keypad.key_texts.get(&KeypadKey::Two).map(String::as_str),
        Some("ABC")
    );
    assert_eq!(
        keypad.key_texts.get(&KeypadKey::Pound).map(String::as_str),
        Some("pound")
    );
}

#[test]
fn reads_the_turn_of_a_navigation_template() {
    let Template::Navigation(navigation) = screen(&every_template()[0]) else {
        panic!("a navigation template reads as another kind");
    };
    let Some(NavigationInfo::Routing(Loadable::Loaded(routing))) = navigation.info else {
        panic!("the navigation template has no routing");
    };
    let maneuver = routing.current_step.maneuver.map(|maneuver| maneuver.kind);
    assert!(matches!(
        maneuver,
        Some(ManeuverKind::Turn {
            side: Side::Left,
            ..
        })
    ));
    let estimate = navigation
        .destination_estimate
        .map(|estimate| estimate.remaining_time);
    assert_eq!(estimate, Some(Some(Duration::from_secs(600))));
}

#[test]
fn reads_trip_alert_suggestions_and_listing() {
    let trip = json!({"destination": {"name": "Home", "address": null},
        "current_step": step(), "next_step": null, "step_estimate": estimate(),
        "destination_estimate": null, "current_road": "A9", "loading": false});
    let trip = read_trip(&trip.to_string()).map(|trip| trip.current_road);
    assert_eq!(trip, Ok(Some("A9".to_owned())));
    let alert = json!({"id": 5, "title": "Traffic", "subtitle": null, "icon": null,
        "actions": [action(1)], "duration_millis": 10_000});
    let alert = read_alert(&alert.to_string()).map(|alert| (alert.id, alert.duration));
    assert_eq!(alert, Ok((AlertId::new(5), Some(Duration::from_secs(10)))));
    let suggestions = json!([{"id": "s1", "title": "Work", "subtitle": null,
        "icon": {"image": {"standard": "alert"}, "tint": null}, "action": 77}]);
    let suggestions = read_suggestions(&suggestions.to_string()).map(|suggestions| {
        suggestions
            .into_iter()
            .map(|suggestion| (suggestion.action, suggestion.icon.map(|icon| icon.image)))
            .collect::<Vec<_>>()
    });
    let alert_icon = IconImage::Standard(StandardIcon::Alert);
    assert_eq!(suggestions, Ok(vec![(ActionId::new(77), Some(alert_icon))]));
    let listing = json!([{"package": "org.example.maps", "service": "org.example.maps.Service",
        "label": "Maps", "icon": 3, "kinds": ["navigation", "poi"]}]);
    let listing = read_listing(&listing.to_string()).map(|apps| {
        apps.into_iter()
            .map(|app| (app.id, app.icon, app.kinds))
            .collect::<Vec<_>>()
    });
    let maps = TemplatedAppId::new("org.example.maps", "org.example.maps.Service");
    let kinds = vec![TemplatedAppKind::Navigation, TemplatedAppKind::Poi];
    assert_eq!(listing, Ok(vec![(maps, Some(ImageKey::new(3)), kinds)]));
}

#[test]
fn an_unreadable_message_keeps_no_text_of_it() {
    let typed = "hunter2-the-password";
    let search = json!({"type": "search", "header_action": null, "initial_text": typed,
        "hint": null, "results": 5, "action_strip": null, "shows_keyboard_first": true});
    let message = json!({"screen_id": "1", "stack_depth": 1, "template": search}).to_string();
    let Err(error) = read_screen(&message) else {
        panic!("a search with a number for its results reads");
    };
    assert!(!error.to_string().contains(typed));
    assert!(!format!("{error:?}").contains(typed));
}
