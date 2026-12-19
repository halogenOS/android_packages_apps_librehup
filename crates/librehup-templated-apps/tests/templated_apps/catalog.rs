// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only

use std::time::Duration;

use librehup_templated_apps::{
    ActionId, Alert, AlertId, CatalogError, QuotaError, ScreenId, ScreenUpdate, SessionState,
    Suggestion, SuggestionId, Template, TemplateKind, TemplatedApp, TemplatedAppCatalog,
    TemplatedAppKind, Trip,
};

use crate::fixtures::{hosted, id, list, message, navigation, pane};

fn update(screen: &str, template: Template) -> ScreenUpdate {
    ScreenUpdate {
        id: ScreenId::new(screen),
        stack_depth: 1,
        template,
    }
}

fn catalog_of(apps: Vec<TemplatedApp>) -> TemplatedAppCatalog {
    let mut catalog = TemplatedAppCatalog::new();
    for app in apps {
        catalog.add(app);
    }
    catalog
}

#[test]
fn only_apps_that_accepted_the_host_show_on_the_launcher() -> Result<(), CatalogError> {
    let mut catalog = catalog_of(vec![
        hosted(
            "org.example.nav",
            "Navigator",
            vec![TemplatedAppKind::Navigation],
        ),
        hosted(
            "org.parkfinder",
            "ParkFinder",
            vec![TemplatedAppKind::Parking],
        ),
        TemplatedApp::binding(
            id("org.waiting"),
            "Waiting",
            vec![TemplatedAppKind::Weather],
        ),
    ]);
    catalog.set_session(&id("org.parkfinder"), SessionState::Refused)?;

    let listed: Vec<&str> = catalog
        .launcher_apps()
        .map(|app| app.label.as_str())
        .collect();
    assert_eq!(listed, ["Navigator"]);
    let homes: Vec<&str> = catalog.home_apps().map(|app| app.label.as_str()).collect();
    assert_eq!(homes, ["Navigator"]);
    assert_eq!(
        catalog.show(&id("org.parkfinder"), update("a", list("Parking", &[]))),
        Err(CatalogError::NotHosted(id("org.parkfinder")))
    );
    Ok(())
}

#[test]
fn a_refused_app_drops_what_it_showed() -> Result<(), CatalogError> {
    let nav = id("org.example.nav");
    let mut catalog = catalog_of(vec![hosted(
        "org.example.nav",
        "Navigator",
        vec![TemplatedAppKind::Navigation],
    )]);
    assert_eq!(catalog.show(&nav, update("a", navigation()))?, 1);
    assert_eq!(catalog.start_navigation(&nav)?, None);

    catalog.set_session(&nav, SessionState::Refused)?;

    let app = catalog
        .app(&nav)
        .ok_or(CatalogError::UnknownApp(nav.clone()))?;
    assert_eq!((app.screen.as_ref(), app.trip.as_ref()), (None, None));
    assert!(catalog.navigating().is_none());
    Ok(())
}

#[test]
fn an_app_that_starts_navigating_stops_the_trip_of_the_app_that_guided() -> Result<(), CatalogError>
{
    let (first, second) = (id("org.first"), id("org.second"));
    let mut catalog = catalog_of(vec![
        hosted("org.first", "First", vec![TemplatedAppKind::Navigation]),
        hosted("org.second", "Second", vec![TemplatedAppKind::Navigation]),
    ]);

    assert_eq!(catalog.start_navigation(&first)?, None);
    catalog.update_trip(&first, Trip::default())?;
    assert_eq!(catalog.start_navigation(&second)?, Some(first.clone()));

    let guiding = catalog.navigating().map(|app| app.id.clone());
    assert_eq!(guiding, Some(second));
    assert_eq!(
        catalog.update_trip(&first, Trip::default()),
        Err(CatalogError::NotNavigating(first))
    );
    Ok(())
}

#[test]
fn a_new_trip_starts_loading_and_an_ended_trip_leaves_no_guide() -> Result<(), CatalogError> {
    let nav = id("org.example.nav");
    let mut catalog = catalog_of(vec![hosted(
        "org.example.nav",
        "Navigator",
        vec![TemplatedAppKind::Navigation],
    )]);
    assert_eq!(catalog.start_navigation(&nav)?, None);
    assert_eq!(
        catalog.navigating().and_then(|app| app.trip.clone()),
        Some(Trip::loading())
    );
    catalog.end_navigation(&nav)?;
    assert!(catalog.navigating().is_none());
    Ok(())
}

#[test]
fn five_templates_fill_a_task_whose_last_template_ends_it() -> Result<(), CatalogError> {
    let app = id("org.parkfinder");
    let mut catalog = catalog_of(vec![hosted(
        "org.parkfinder",
        "ParkFinder",
        vec![TemplatedAppKind::Parking],
    )]);
    for (step, screen) in (1..=4).zip(["a", "b", "c", "d"]) {
        assert_eq!(
            catalog.show(&app, update(screen, list(screen, &["one"])))?,
            step
        );
    }
    assert_eq!(
        catalog.show(&app, update("e", list("e", &["one"]))),
        Err(CatalogError::Quota(
            app.clone(),
            QuotaError::LastStepOfWrongKind(TemplateKind::List)
        ))
    );
    assert_eq!(catalog.show(&app, update("e", message("Done", "Paid")))?, 5);
    assert_eq!(
        catalog.show(&app, update("f", pane("More"))),
        Err(CatalogError::Quota(
            app,
            QuotaError::Exhausted(TemplateKind::Pane)
        ))
    );
    Ok(())
}

#[test]
fn updates_going_back_and_templates_that_do_not_count_leave_the_quota() -> Result<(), CatalogError>
{
    let app = id("org.parkfinder");
    let mut catalog = catalog_of(vec![hosted(
        "org.parkfinder",
        "ParkFinder",
        vec![TemplatedAppKind::Parking],
    )]);
    assert_eq!(
        catalog.show(&app, update("a", list("Parking", &["Zentrum"])))?,
        1
    );
    assert_eq!(
        catalog.show(&app, update("a2", list("Parking", &["Zentrum"])))?,
        1
    );
    assert_eq!(
        catalog.show(&app, update("b", list("Details", &["Rates"])))?,
        2
    );
    assert_eq!(catalog.show(&app, update("c", list("Pay", &["Card"])))?, 3);

    assert_eq!(
        catalog.show(&app, update("a2", list("Parking", &["Rathaus"])))?,
        1
    );
    assert_eq!(
        catalog.show(&app, update("a2", message("Parking", "gone"))),
        Err(CatalogError::Quota(
            app.clone(),
            QuotaError::BackToOtherKind {
                expected: TemplateKind::List,
                sent: TemplateKind::Message,
            }
        ))
    );
    let long = librehup_templated_apps::Template::LongMessage(
        librehup_templated_apps::LongMessageTemplate {
            header: librehup_templated_apps::Header::titled("Terms"),
            message: "Read me".to_owned(),
            actions: Vec::new(),
            action_strip: None,
        },
    );
    assert_eq!(catalog.show(&app, update("terms", long))?, 1);
    Ok(())
}

#[test]
fn a_navigation_template_and_a_launch_start_a_new_task() -> Result<(), CatalogError> {
    let app = id("org.example.nav");
    let mut catalog = catalog_of(vec![hosted(
        "org.example.nav",
        "Navigator",
        vec![TemplatedAppKind::Navigation],
    )]);
    for (step, screen) in (1..).zip(["a", "b", "c"]) {
        assert_eq!(
            catalog.show(&app, update(screen, list(screen, &["one"])))?,
            step
        );
    }
    assert_eq!(catalog.show(&app, update("guide", navigation()))?, 1);
    assert_eq!(catalog.show(&app, update("guide-2", navigation()))?, 1);
    assert_eq!(
        catalog.show(&app, update("search", list("Search", &["Calle"])))?,
        2
    );
    catalog.restart_task(&app)?;
    assert_eq!(
        catalog.show(&app, update("home", list("Home", &["Work"])))?,
        1
    );
    Ok(())
}

#[test]
fn alerts_dismiss_by_their_id_and_suggestions_come_from_hosted_apps() -> Result<(), CatalogError> {
    let (nav, refused) = (id("org.example.nav"), id("org.refused"));
    let mut catalog = catalog_of(vec![
        hosted(
            "org.example.nav",
            "Navigator",
            vec![TemplatedAppKind::Navigation],
        ),
        hosted("org.refused", "Refused", vec![TemplatedAppKind::Poi]),
    ]);
    let alert = Alert {
        id: AlertId::new(7),
        title: "Speed camera in 400 m".to_owned(),
        subtitle: Some("Limit 50 km/h".to_owned()),
        icon: None,
        actions: Vec::new(),
        duration: Some(Duration::from_secs(10)),
    };
    catalog.show_alert(&nav, alert)?;
    assert!(!catalog.dismiss_alert(&nav, AlertId::new(8))?);
    assert!(catalog.dismiss_alert(&nav, AlertId::new(7))?);

    let suggestion = |name: &str| Suggestion {
        id: SuggestionId::new(name),
        title: name.to_owned(),
        subtitle: None,
        icon: None,
        action: ActionId::new(1),
    };
    catalog.set_suggestions(&nav, vec![suggestion("Home")])?;
    catalog.set_suggestions(&refused, vec![suggestion("Shop")])?;
    catalog.set_session(&refused, SessionState::Refused)?;
    let offered: Vec<&str> = (catalog.suggestions())
        .map(|(_, offered)| offered.title.as_str())
        .collect();
    assert_eq!(offered, ["Home"]);
    Ok(())
}
