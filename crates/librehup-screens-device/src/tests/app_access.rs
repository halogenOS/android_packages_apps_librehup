// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{Color, Dp, DrawCommand, InputEvent, Point, Rect, Size};
use librehup_language::Language;
use librehup_screens_test_support::encloses;
use librehup_settings_core::{AppAccess, AppAccessKey, AppAccessPolicy, ManagedApp};

use super::{DEVICE, SWIPE_FLING, Shown, ShownSettings, TestResult, connected, idle, sample_apps};
use crate::part::Part;
use crate::settings::SettingsPage;
use crate::{AppAccessStatus, ConnectionStart, DeviceAction, ManagedAppsState};

const NARROW_DEVICE: Size = Size::new(Dp::new(360.0), Dp::new(780.0));

#[test]
fn header_settings_gear_button_replaces_launcher_apps_dialog_disconnected_and_connected()
-> TestResult {
    let connections = [idle(), connected(ConnectionStart::Usb, None)?];
    for connection in connections {
        let mut shown = Shown::new(connection)?;
        assert!(shown.shows(&Part::SettingsOpen));
        assert!(shown.shows(&Part::DiagnosticsOpen));
        assert!(!shown.device_screen.has_open_dialog());

        shown.tap_part(&Part::SettingsOpen)?;
        assert_eq!(*shown.sent.borrow(), [DeviceAction::OpenSettings]);
        assert!(!shown.device_screen.has_open_dialog());
    }
    Ok(())
}

#[test]
fn app_access_subpage_shows_loading_then_empty_and_returns_to_root() -> TestResult {
    let mut shown = ShownSettings::new()?;
    assert_eq!(shown.settings_screen.page(), SettingsPage::Root);
    assert!(!shown.settings_screen.handles_back());

    shown.open_app_access()?;
    assert_eq!(shown.settings_screen.page(), SettingsPage::AppAccess);
    assert!(shown.settings_screen.handles_back());
    assert!(shown.shows_drawn_text("App access"));
    assert!(shown.shows_drawn_text("Loading…"));
    assert!(!shown.shows_drawn_text("No launchable apps found."));
    assert_eq!(*shown.sent.borrow(), [DeviceAction::RefreshManagedApps]);

    shown.state.update(|state| {
        state.managed_apps = ManagedAppsState::Loaded(Vec::new());
    });
    shown.screen.frame()?;
    assert!(shown.shows_drawn_text("No launchable apps found."));
    assert!(!shown.shows_drawn_text("Loading…"));

    shown.tap_part(&Part::SettingsBack)?;
    assert_eq!(shown.settings_screen.page(), SettingsPage::Root);
    assert!(!shown.settings_screen.handles_back());
    assert!(!shown.closed.get());
    assert!(shown.shows_drawn_text("Settings"));
    Ok(())
}

#[test]
fn cycling_access_button_steps_through_states_shows_and_moves_tooltip_and_clears_on_back()
-> TestResult {
    let mut shown = ShownSettings::new()?;
    let chat_key = AppAccessKey::package("org.example.chat");
    let maps_key = AppAccessKey::package("org.example.maps");
    shown.state.update(|state| {
        state.managed_apps = ManagedAppsState::Loaded(sample_apps());
        state.app_access = AppAccessPolicy::new().with(maps_key.clone(), AppAccess::Hidden);
    });
    shown.screen.frame()?;

    shown.open_app_access()?;
    shown.sent.borrow_mut().clear();

    assert!(shown.shows_drawn_text("Chat"));
    assert!(shown.shows_drawn_text("Maps"));
    assert!(!shown.shows(&Part::AppAccessTooltip(chat_key.clone())));
    assert!(!shown.shows(&Part::AppAccessTooltip(maps_key.clone())));

    shown.tap_part(&Part::AppAccessCycle(chat_key.clone()))?;
    shown.state.update(|state| {
        state.app_access = state.app_access.with(chat_key.clone(), AppAccess::Locked);
    });
    shown.screen.frame()?;
    assert!(shown.shows(&Part::AppAccessTooltip(chat_key.clone())));
    assert!(shown.shows_drawn_text("Locked (Previous, then Next)"));
    assert!(shown.shows_text("Chat: Locked, tap to hide"));

    shown.tap_part(&Part::AppAccessCycle(chat_key.clone()))?;
    shown.state.update(|state| {
        state.app_access = state.app_access.with(chat_key.clone(), AppAccess::Hidden);
    });
    shown.screen.frame()?;
    assert!(shown.shows_drawn_text("Hidden from launcher"));
    assert!(shown.shows_text("Chat: Hidden from launcher, tap to show"));

    shown.tap_part(&Part::AppAccessCycle(chat_key.clone()))?;
    shown.state.update(|state| {
        state.app_access = state.app_access.with(chat_key.clone(), AppAccess::Shown);
    });
    shown.screen.frame()?;
    assert!(shown.shows_drawn_text("Visible in launcher"));
    assert!(shown.shows_text("Chat: Visible in launcher, tap to lock"));

    shown.tap_part(&Part::AppAccessCycle(maps_key.clone()))?;
    shown.state.update(|state| {
        state.app_access = state.app_access.with(maps_key.clone(), AppAccess::Shown);
    });
    shown.screen.frame()?;
    assert!(!shown.shows(&Part::AppAccessTooltip(chat_key.clone())));
    assert!(shown.shows(&Part::AppAccessTooltip(maps_key.clone())));
    assert!(shown.shows_drawn_text("Visible in launcher"));

    assert_eq!(
        *shown.sent.borrow(),
        [
            DeviceAction::SetAppAccess {
                key: chat_key.clone(),
                access: AppAccess::Locked,
            },
            DeviceAction::SetAppAccess {
                key: chat_key.clone(),
                access: AppAccess::Hidden,
            },
            DeviceAction::SetAppAccess {
                key: chat_key,
                access: AppAccess::Shown,
            },
            DeviceAction::SetAppAccess {
                key: maps_key.clone(),
                access: AppAccess::Shown,
            },
        ]
    );

    shown.tap_part(&Part::SettingsBack)?;
    shown.open_app_access()?;
    assert!(!shown.shows(&Part::AppAccessTooltip(maps_key)));
    Ok(())
}

#[test]
fn search_bar_filters_with_fuzzy_matching_hides_tooltip_clears_and_shows_empty_state() -> TestResult
{
    let mut shown = ShownSettings::new()?;
    let chat_key = AppAccessKey::package("org.example.chat");
    shown.state.update(|state| {
        state.managed_apps = ManagedAppsState::Loaded(sample_apps());
    });
    shown.screen.frame()?;
    shown.open_app_access()?;

    assert!(shown.shows(&Part::LauncherAppsSearch));
    assert!(!shown.shows(&Part::LauncherAppsSearchClear));

    shown.tap_part(&Part::AppAccessCycle(chat_key.clone()))?;
    assert!(shown.shows(&Part::AppAccessTooltip(chat_key.clone())));

    shown.type_search("podcats")?;
    assert!(shown.shows(&Part::LauncherAppsSearchClear));
    assert!(!shown.shows(&Part::AppAccessTooltip(chat_key)));
    assert!(shown.shows_drawn_text("Podcasts"));
    assert!(!shown.shows_drawn_text("Chat"));
    assert!(!shown.shows_drawn_text("Maps"));

    shown.tap_part(&Part::LauncherAppsSearchClear)?;
    assert!(!shown.shows(&Part::LauncherAppsSearchClear));
    assert!(shown.shows_drawn_text("Chat"));
    assert!(shown.shows_drawn_text("Maps"));
    assert!(shown.shows_drawn_text("Podcasts"));

    shown.type_search("zzzzz")?;
    assert!(shown.shows_drawn_text("No matching apps."));
    assert!(!shown.shows_drawn_text("Podcasts"));

    assert!(shown.settings_screen.handle_back());
    shown.screen.frame()?;
    shown.open_app_access()?;
    assert!(!shown.shows(&Part::LauncherAppsSearchClear));
    assert!(shown.shows_drawn_text("Chat"));
    assert!(shown.shows_drawn_text("Podcasts"));
    Ok(())
}

#[test]
fn app_icons_render_cached_images_and_keep_identity_across_filtering() -> TestResult {
    let mut shown = ShownSettings::new()?;
    shown.state.update(|state| {
        state.managed_apps = ManagedAppsState::Loaded(sample_apps());
    });
    shown.screen.frame()?;
    shown.open_app_access()?;

    let initial_images = shown.screen.images();
    assert_eq!(
        initial_images.len(),
        2,
        "only Chat and Podcasts have PNG icon bytes; Maps uses the built-in app-window icon"
    );
    let podcasts_row = shown
        .screen
        .bounds(&Part::AppAccessRow(AppAccessKey::package("org.example.podcasts")).tag())?;
    let podcasts_before = initial_images
        .iter()
        .find(|(_, bounds)| encloses(podcasts_row, *bounds))
        .map(|(image, _)| image.id());
    assert!(podcasts_before.is_some());

    shown.type_search("podcats")?;
    let filtered_images = shown.screen.images();
    assert_eq!(filtered_images.len(), 1);
    assert_eq!(Some(filtered_images[0].0.id()), podcasts_before);

    shown.tap_part(&Part::LauncherAppsSearchClear)?;
    let restored_images = shown.screen.images();
    assert_eq!(restored_images.len(), 2);
    assert!(
        restored_images
            .iter()
            .any(|(image, _)| Some(image.id()) == podcasts_before)
    );
    Ok(())
}

#[test]
fn app_access_subpage_localizes_in_german_and_surfaces_save_and_load_failures() -> TestResult {
    let mut shown = ShownSettings::in_language(Language::De)?;
    shown.open_app_access()?;
    assert!(shown.shows_drawn_text("App-Zugriff"));
    assert!(shown.shows_drawn_text("Wird geladen…"));

    let chat_key = AppAccessKey::package("org.example.chat");
    shown.state.update(|state| {
        state.managed_apps = ManagedAppsState::Loaded(sample_apps());
        state.app_access_status = AppAccessStatus::SaveFailed;
    });
    shown.screen.frame()?;

    assert!(shown.shows_drawn_text("App-Zugriffsänderungen konnten nicht gespeichert werden."));

    shown.tap_part(&Part::AppAccessCycle(chat_key.clone()))?;
    shown.state.update(|state| {
        state.app_access = state.app_access.with(chat_key.clone(), AppAccess::Locked);
    });
    shown.screen.frame()?;
    assert!(shown.shows_drawn_text("Gesperrt (Zurück, dann Weiter)"));
    assert!(shown.shows_text("Chat: Gesperrt, zum Ausblenden tippen"));

    shown.type_search("zzzzz")?;
    assert!(shown.shows_drawn_text("Keine passenden Apps gefunden."));
    shown.tap_part(&Part::LauncherAppsSearchClear)?;

    shown.state.update(|state| {
        state.app_access_status = AppAccessStatus::Ready;
        state.managed_apps = ManagedAppsState::Loaded(Vec::new());
    });
    shown.screen.frame()?;
    assert!(shown.shows_drawn_text("Keine startbaren Apps gefunden."));

    shown.state.update(|state| {
        state.managed_apps = ManagedAppsState::Failed;
    });
    shown.screen.frame()?;
    assert!(shown.shows_drawn_text("Installierte Apps konnten nicht geladen werden."));
    assert!(!shown.shows_drawn_text("Keine startbaren Apps gefunden."));

    shown.state.update(|state| {
        state.managed_apps = ManagedAppsState::Loaded(sample_apps());
        state.app_access_status = AppAccessStatus::LoadFailed;
    });
    shown.screen.frame()?;
    assert!(shown.shows_drawn_text(
        "Gespeicherte App-Zugriffsregeln konnten nicht geladen werden. Änderungen sind deaktiviert, bis die Regeldatei wieder lesbar ist."
    ));
    assert!(!shown.shows_drawn_text("Chat"));
    assert!(!shown.shows(&Part::LauncherAppsSearch));
    Ok(())
}

#[test]
fn failed_app_listing_and_corrupted_rules_file_render_explicit_errors_in_english() -> TestResult {
    let mut shown = ShownSettings::new()?;
    shown.open_app_access()?;

    shown.state.update(|state| {
        state.managed_apps = ManagedAppsState::Failed;
    });
    shown.screen.frame()?;
    assert!(shown.shows_drawn_text("Could not load installed apps."));
    assert!(!shown.shows_drawn_text("No launchable apps found."));

    shown.state.update(|state| {
        state.managed_apps = ManagedAppsState::Loaded(sample_apps());
        state.app_access_status = AppAccessStatus::LoadFailed;
    });
    shown.screen.frame()?;
    assert!(shown.shows_drawn_text(
        "Could not load saved app access rules. Changes are disabled until the rules file can be read again."
    ));
    assert!(!shown.shows_drawn_text("Chat"));
    assert!(!shown.shows(&Part::LauncherAppsSearch));
    Ok(())
}

#[test]
fn compact_rows_tooltip_and_search_bar_fit_without_overflow_on_360dp_and_412dp_in_en_and_de()
-> TestResult {
    let cases = [
        (Language::En, "Locked (Previous, then Next)"),
        (Language::De, "Gesperrt (Zurück, dann Weiter)"),
    ];
    let chat_key = AppAccessKey::package("org.example.chat");
    for size in [NARROW_DEVICE, DEVICE] {
        let viewport = Rect::from_size(size);
        for (language, expected_tooltip) in cases {
            let mut shown = ShownSettings::sized(language, size)?;
            let many_apps: Vec<ManagedApp> = sample_apps()
                .into_iter()
                .chain((0..40).map(|index| ManagedApp {
                    key: AppAccessKey::package(format!("org.example.extra{index:02}")),
                    label: format!("Extra Application Name Number {index:02}"),
                    icon: None,
                }))
                .collect();
            shown.state.update(|state| {
                state.managed_apps = ManagedAppsState::Loaded(many_apps);
            });
            shown.screen.frame()?;
            shown.open_app_access()?;

            let search = shown.screen.bounds(&Part::LauncherAppsSearch.tag())?;
            let row = shown
                .screen
                .bounds(&Part::AppAccessRow(chat_key.clone()).tag())?;
            let button = shown
                .screen
                .bounds(&Part::AppAccessCycle(chat_key.clone()).tag())?;

            assert!(encloses(viewport, search));
            assert!(encloses(viewport, row));
            assert!(encloses(row, button));
            assert!(
                button.width >= Dp::new(48.0) && button.height >= Dp::new(48.0),
                "cycling button {button:?} should meet the 48 dp touch target"
            );
            assert!(
                row.height <= Dp::new(60.0),
                "compact row height {row:?} should stay compact without tooltip"
            );

            shown.tap_part(&Part::AppAccessCycle(chat_key.clone()))?;
            shown.state.update(|state| {
                state.app_access = state.app_access.with(chat_key.clone(), AppAccess::Locked);
            });
            shown.screen.frame()?;
            let tooltip = shown
                .screen
                .bounds(&Part::AppAccessTooltip(chat_key.clone()).tag())?;
            let updated_row = shown
                .screen
                .bounds(&Part::AppAccessRow(chat_key.clone()).tag())?;
            assert!(encloses(viewport, tooltip));
            assert!(encloses(updated_row, tooltip));
            assert!(
                tooltip.y >= button.y + button.height,
                "tooltip {tooltip:?} should sit below cycling button {button:?}"
            );
            let Some(text_bounds) = shown.screen.text_bounds_inside(expected_tooltip, tooltip)
            else {
                panic!("tooltip text {expected_tooltip:?} was not drawn inside {tooltip:?}");
            };
            assert!(encloses(tooltip, text_bounds));

            shown.type_search("podc")?;
            let clear = shown.screen.bounds(&Part::LauncherAppsSearchClear.tag())?;
            assert!(encloses(viewport, clear));
            assert!(
                clear.width >= Dp::new(48.0) && clear.height >= Dp::new(48.0),
                "search clear button {clear:?} should meet the 48 dp touch target"
            );
        }
    }
    Ok(())
}

#[test]
fn tooltip_tracks_live_access_state_when_save_fails() -> TestResult {
    let mut shown = ShownSettings::new()?;
    let chat_key = AppAccessKey::package("org.example.chat");
    shown.state.update(|state| {
        state.managed_apps = ManagedAppsState::Loaded(sample_apps());
    });
    shown.screen.frame()?;
    shown.open_app_access()?;

    shown.tap_part(&Part::AppAccessCycle(chat_key.clone()))?;
    shown.state.update(|state| {
        state.app_access = state.app_access.with(chat_key.clone(), AppAccess::Locked);
    });
    shown.screen.frame()?;
    assert!(shown.shows_drawn_text("Locked (Previous, then Next)"));

    shown.state.update(|state| {
        state.app_access = AppAccessPolicy::new();
        state.app_access_status = AppAccessStatus::SaveFailed;
    });
    shown.screen.frame()?;
    assert!(shown.shows(&Part::AppAccessTooltip(chat_key)));
    assert!(shown.shows_drawn_text("Visible in launcher"));
    assert!(!shown.shows_drawn_text("Locked (Previous, then Next)"));
    Ok(())
}

#[test]
fn app_access_list_scrolls_and_respects_ime_inset() -> TestResult {
    let mut shown = ShownSettings::new()?;
    let chat_key = AppAccessKey::package("org.example.chat");
    let maps_key = AppAccessKey::package("org.example.maps");
    let extra_keys: Vec<AppAccessKey> = (0..30)
        .map(|index| AppAccessKey::package(format!("org.example.extra{index:02}")))
        .collect();
    let many_apps: Vec<ManagedApp> = sample_apps()
        .into_iter()
        .chain(
            extra_keys
                .iter()
                .enumerate()
                .map(|(index, key)| ManagedApp {
                    key: key.clone(),
                    label: format!("Extra App {index:02}"),
                    icon: None,
                }),
        )
        .collect();
    shown.state.update(|state| {
        state.managed_apps = ManagedAppsState::Loaded(many_apps);
    });
    shown.screen.frame()?;
    shown.open_app_access()?;

    let chat_before = shown
        .screen
        .bounds(&Part::AppAccessRow(chat_key.clone()).tag())?;
    let maps_row = shown.screen.bounds(&Part::AppAccessRow(maps_key).tag())?;
    let drag_start = Point::new(maps_row.center().x, maps_row.center().y);
    let drag_end = Point::new(maps_row.center().x, maps_row.center().y - Dp::new(140.0));
    shown.screen.swipe(drag_start, drag_end)?;
    shown.screen.come_to_rest(SWIPE_FLING)?;
    let chat_after = shown
        .screen
        .view()
        .bounds_of(&Part::AppAccessRow(chat_key).tag());
    assert!(
        chat_after.is_none_or(|rect| rect.y < chat_before.y),
        "swiping the list should scroll rows upward"
    );

    shown.state.update(|state| {
        state.ime_bottom = Dp::new(300.0);
    });
    shown.screen.frame()?;
    let visible_bottom = extra_keys
        .iter()
        .filter_map(|key| {
            shown
                .screen
                .view()
                .bounds_of(&Part::AppAccessRow(key.clone()).tag())
        })
        .map(|rect| rect.y + rect.height)
        .fold(Dp::ZERO, Dp::max);
    assert!(
        visible_bottom <= DEVICE.height - Dp::new(300.0) + Dp::new(64.0),
        "scrolled list should respect the 300 dp IME inset"
    );
    Ok(())
}

fn has_fill_at(shown: &ShownSettings, at: Point, expected: Color) -> bool {
    shown
        .screen
        .fills_at(at)
        .into_iter()
        .any(|fill| fill.color == expected)
}

#[test]
fn search_field_renders_themed_placeholder_caret_and_selection() -> TestResult {
    let mut shown = ShownSettings::new()?;
    shown.state.update(|state| {
        state.managed_apps = ManagedAppsState::Loaded(sample_apps());
    });
    shown.screen.frame()?;
    shown.open_app_access()?;

    let search = shown.screen.bounds(&Part::LauncherAppsSearch.tag())?;
    let placeholder_color = shown
        .screen
        .commands()
        .into_iter()
        .find_map(|command| match command {
            DrawCommand::Text { text, style, .. } if text == "Search apps" => Some(style.color),
            _ => None,
        });
    assert_eq!(
        placeholder_color,
        Some(shown.theme.colors.on_surface_variant)
    );

    let caret_probe = Point::new(search.x + Dp::new(0.5), search.center().y);
    shown.tap_part(&Part::LauncherAppsSearch)?;
    assert!(
        has_fill_at(&shown, caret_probe, shown.theme.colors.primary),
        "focusing the search field should paint a primary-colored caret"
    );

    shown.screen.input(InputEvent::Text("Podcasts".to_owned()));
    shown.screen.frame()?;
    let search = shown.screen.bounds(&Part::LauncherAppsSearch.tag())?;
    let drag_start = Point::new(search.x + Dp::new(2.0), search.center().y);
    let drag_end = Point::new(search.x + Dp::new(40.0), search.center().y);
    shown.screen.input(InputEvent::Press(drag_start));
    shown.screen.input(InputEvent::Move(drag_end));
    shown.screen.input(InputEvent::Release(drag_end));
    shown.screen.frame()?;
    let Some(selection_color) = shown.theme.interaction_style().selection else {
        panic!("device interaction style should provide a selection color");
    };
    let selection_probe = Point::new(search.x + Dp::new(16.0), search.center().y);
    assert!(
        has_fill_at(&shown, selection_probe, selection_color),
        "selecting search text should paint the themed selection highlight"
    );
    Ok(())
}

#[test]
fn lock_all_shows_banner_and_keeps_per_app_rows_showing_and_cycling_their_saved_rules() -> TestResult
{
    let mut shown = ShownSettings::new()?;
    let chat_key = AppAccessKey::package("org.example.chat");
    let maps_key = AppAccessKey::package("org.example.maps");
    shown.state.update(|state| {
        state.managed_apps = ManagedAppsState::Loaded(sample_apps());
        state.app_access =
            AppAccessPolicy::from_parts(true, [(maps_key.clone(), AppAccess::Hidden)]);
    });
    shown.screen.frame()?;

    shown.open_app_access()?;
    shown.sent.borrow_mut().clear();

    assert!(shown.shows(&Part::SettingsLockAllBanner));
    assert!(shown.shows_drawn_text(
        "All shown apps currently require unlock. Your per-app rules stay saved and can still be edited below."
    ));

    shown.tap_part(&Part::AppAccessCycle(chat_key.clone()))?;
    shown.state.update(|state| {
        state.app_access = state.app_access.with(chat_key.clone(), AppAccess::Locked);
    });
    shown.screen.frame()?;

    shown.tap_part(&Part::AppAccessCycle(chat_key.clone()))?;
    shown.state.update(|state| {
        state.app_access = state.app_access.with(chat_key.clone(), AppAccess::Hidden);
    });
    shown.screen.frame()?;

    shown.tap_part(&Part::AppAccessCycle(chat_key.clone()))?;
    shown.state.update(|state| {
        state.app_access = state.app_access.with(chat_key.clone(), AppAccess::Shown);
    });
    shown.screen.frame()?;

    shown.tap_part(&Part::AppAccessCycle(maps_key.clone()))?;
    assert_eq!(
        *shown.sent.borrow(),
        [
            DeviceAction::SetAppAccess {
                key: chat_key.clone(),
                access: AppAccess::Locked,
            },
            DeviceAction::SetAppAccess {
                key: chat_key.clone(),
                access: AppAccess::Hidden,
            },
            DeviceAction::SetAppAccess {
                key: chat_key,
                access: AppAccess::Shown,
            },
            DeviceAction::SetAppAccess {
                key: maps_key,
                access: AppAccess::Shown,
            },
        ]
    );
    Ok(())
}
