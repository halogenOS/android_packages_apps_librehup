// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_settings_core::{AppAccess, AppAccessKey, AppAccessPolicy};
use librehup_shell_model::{ActivityName, HostedApp, ProviderId};
use librehup_templated_apps::TemplatedAppId;
use librehup_vehicle_apps::DriverSide;

use crate::tests::{Listing, OpenAppByName, Shown, TestResult};
use crate::{
    LaunchTarget, LaunchableActivities, LaunchableActivity, LaunchableTemplatedApp,
    LaunchableTemplatedApps, LauncherAction, MenuEntry, Part, ProjectedApp, ProjectedApps,
    ShellApp,
};

#[test]
fn hidden_apps_of_every_hosted_kind_are_omitted_from_the_launcher_while_built_in_apps_stay()
-> TestResult {
    let hidden_activity = ActivityName::new("org.example.hidden", ".Main");
    let shown_activity = ActivityName::new("org.example.shown", ".Main");
    let hidden_projected = ProviderId::new("org.example.proj/.Hidden");
    let shown_projected = ProviderId::new("org.example.proj/.Shown");
    let hidden_templated = TemplatedAppId::new("org.example.aa.hidden", ".Car");
    let shown_templated = TemplatedAppId::new("org.example.aa.shown", ".Car");

    let activities = LaunchableActivities::new(vec![
        LaunchableActivity {
            name: hidden_activity,
            label: "Hidden Activity".to_owned(),
            icon: None,
        },
        LaunchableActivity {
            name: shown_activity,
            label: "Shown Activity".to_owned(),
            icon: None,
        },
    ]);
    let projected_apps = ProjectedApps::new(vec![
        ProjectedApp {
            provider: hidden_projected.clone(),
            label: "Hidden Projected".to_owned(),
            icon: None,
            opens_full_screen: true,
            offers_home: false,
        },
        ProjectedApp {
            provider: shown_projected,
            label: "Shown Projected".to_owned(),
            icon: None,
            opens_full_screen: true,
            offers_home: false,
        },
    ]);
    let templated_apps = LaunchableTemplatedApps::new(vec![
        LaunchableTemplatedApp {
            id: hidden_templated,
            label: "Hidden Auto".to_owned(),
            icon: None,
            can_be_home: false,
        },
        LaunchableTemplatedApp {
            id: shown_templated,
            label: "Shown Auto".to_owned(),
            icon: None,
            can_be_home: false,
        },
    ]);
    let app_access = AppAccessPolicy::from_rules([
        (
            AppAccessKey::package("org.example.hidden"),
            AppAccess::Hidden,
        ),
        (AppAccessKey::provider(hidden_projected), AppAccess::Hidden),
        (
            AppAccessKey::package("org.example.aa.hidden"),
            AppAccess::Hidden,
        ),
    ]);

    let activity_places: Vec<_> = activities.iter().map(|(place, _)| place).collect();
    let projected_places: Vec<_> = projected_apps.iter().map(|(place, _)| place).collect();
    let templated_places: Vec<_> = templated_apps.iter().map(|(place, _)| place).collect();

    let shown = Shown::showing(Listing {
        activities,
        projected_apps,
        templated_apps,
        app_access,
        ..Listing::new(DriverSide::Left)
    })?;

    assert!(!shown.composes(Part::Activity(activity_places[0])));
    assert!(shown.composes(Part::Activity(activity_places[1])));
    assert!(!shown.composes(Part::Projected(projected_places[0])));
    assert!(shown.composes(Part::Projected(projected_places[1])));
    assert!(!shown.composes(Part::TemplatedApp(templated_places[0])));
    assert!(shown.composes(Part::TemplatedApp(templated_places[1])));
    for &(id, _) in &shown.ids {
        assert!(shown.composes(Part::App(id)));
    }
    Ok(())
}

#[test]
fn hidden_apps_are_filtered_out_of_open_apps_while_visible_and_built_in_apps_remain() -> TestResult
{
    let hidden_activity = ActivityName::new("org.example.hidden", ".Main");
    let visible_activity = ActivityName::new("org.example.visible", ".Main");
    let activities = LaunchableActivities::new(vec![
        LaunchableActivity {
            name: hidden_activity.clone(),
            label: "Hidden App".to_owned(),
            icon: None,
        },
        LaunchableActivity {
            name: visible_activity.clone(),
            label: "Visible App".to_owned(),
            icon: None,
        },
    ]);
    let app_access = AppAccessPolicy::new().with(
        AppAccessKey::package("org.example.hidden"),
        AppAccess::Hidden,
    );

    let mut shown = Shown::showing(Listing {
        activities,
        app_access,
        open_apps: vec![
            OpenAppByName::Hosted(HostedApp::Activity(hidden_activity)),
            OpenAppByName::Hosted(HostedApp::Activity(visible_activity.clone())),
            OpenAppByName::Included("Alpha"),
        ],
        ..Listing::new(DriverSide::Left)
    })?;

    assert!(shown.composes(Part::OpenApp { last_used: 0 }));
    assert!(shown.composes(Part::OpenApp { last_used: 1 }));
    assert!(!shown.composes(Part::OpenApp { last_used: 2 }));

    shown.tap(Part::OpenApp { last_used: 0 })?;
    assert_eq!(
        shown.taken_actions(),
        [LauncherAction::ShowOpenApp(ShellApp::Hosted(
            HostedApp::Activity(visible_activity),
        ))]
    );
    Ok(())
}

#[test]
fn locked_apps_stay_listed_with_a_lock_indicator_and_still_emit_launch_on_tap() -> TestResult {
    let locked_activity = ActivityName::new("org.example.chat", ".Main");
    let unlocked_activity = ActivityName::new("org.example.music", ".Main");
    let locked_projected = ProviderId::new("org.example.nav/.Service");
    let locked_templated = TemplatedAppId::new("org.example.chat", ".CarService");

    let activities = LaunchableActivities::new(vec![
        LaunchableActivity {
            name: locked_activity.clone(),
            label: "Chat".to_owned(),
            icon: None,
        },
        LaunchableActivity {
            name: unlocked_activity,
            label: "Music".to_owned(),
            icon: None,
        },
    ]);
    let projected_apps = ProjectedApps::new(vec![ProjectedApp {
        provider: locked_projected.clone(),
        label: "Nav".to_owned(),
        icon: None,
        opens_full_screen: true,
        offers_home: false,
    }]);
    let templated_apps = LaunchableTemplatedApps::new(vec![LaunchableTemplatedApp {
        id: locked_templated,
        label: "Chat Auto".to_owned(),
        icon: None,
        can_be_home: false,
    }]);
    let app_access = AppAccessPolicy::from_rules([
        (AppAccessKey::package("org.example.chat"), AppAccess::Locked),
        (AppAccessKey::provider(locked_projected), AppAccess::Locked),
    ]);

    let activity_places: Vec<_> = activities.iter().map(|(place, _)| place).collect();
    let projected_places: Vec<_> = projected_apps.iter().map(|(place, _)| place).collect();
    let templated_places: Vec<_> = templated_apps.iter().map(|(place, _)| place).collect();

    let mut shown = Shown::showing(Listing {
        activities,
        projected_apps,
        templated_apps,
        app_access,
        ..Listing::new(DriverSide::Left)
    })?;

    assert!(shown.composes(Part::Activity(activity_places[0])));
    assert!(shown.composes(Part::LockedActivity(activity_places[0])));
    assert!(shown.composes(Part::Activity(activity_places[1])));
    assert!(!shown.composes(Part::LockedActivity(activity_places[1])));
    assert!(shown.composes(Part::LockedProjected(projected_places[0])));
    assert!(shown.composes(Part::LockedTemplatedApp(templated_places[0])));

    shown.tap(Part::Activity(activity_places[0]))?;
    assert_eq!(
        shown.taken_actions(),
        [LauncherAction::Launch(LaunchTarget::Activity(
            locked_activity
        ))]
    );
    Ok(())
}

#[test]
fn locked_app_long_press_menu_omits_add_to_home_while_unlocked_app_offers_it() -> TestResult {
    let locked_activity = ActivityName::new("org.example.chat", ".Main");
    let unlocked_activity = ActivityName::new("org.example.music", ".Main");
    let activities = LaunchableActivities::new(vec![
        LaunchableActivity {
            name: locked_activity,
            label: "Chat".to_owned(),
            icon: None,
        },
        LaunchableActivity {
            name: unlocked_activity,
            label: "Music".to_owned(),
            icon: None,
        },
    ]);
    let app_access =
        AppAccessPolicy::new().with(AppAccessKey::package("org.example.chat"), AppAccess::Locked);
    let places: Vec<_> = activities.iter().map(|(place, _)| place).collect();

    let mut shown = Shown::showing(Listing {
        activities,
        app_access,
        ..Listing::new(DriverSide::Left)
    })?;

    shown.long_press(Part::Activity(places[0]))?;
    assert!(!shown.composes(Part::Menu));
    assert!(!shown.composes(Part::MenuEntry(MenuEntry::AddToHome)));

    shown.long_press(Part::Activity(places[1]))?;
    assert!(shown.composes(Part::Menu));
    assert!(shown.composes(Part::MenuEntry(MenuEntry::AddToHome)));
    Ok(())
}
