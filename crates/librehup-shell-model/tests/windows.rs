// SPDX-License-Identifier: GPL-3.0-only

use librehup_shell_model::{
    BackAction, CardId, CardName, MAX_PAGES, PageName, PageNumber, ProviderId, ShellWindow,
    WindowError, WindowRequest, WindowState,
};

type App = &'static str;
type Windows = WindowState<App>;
type Result = std::result::Result<(), WindowError<App>>;

const PODCASTS: App = "podcasts";
const GALLERY: App = "gallery";

fn page(app: App, number: i64) -> ShellWindow<App> {
    ShellWindow::Page {
        app,
        page: PageNumber::new(number),
    }
}

fn card_of(app: App) -> CardId {
    CardId::new(ProviderId::new(app), CardName::new("now playing"))
}

fn open_app(windows: &mut Windows, app: App, number: i64) -> Result {
    windows.apply(WindowRequest::OpenApp {
        app,
        first_page: PageNumber::new(number),
    })
}

fn open_page(windows: &mut Windows, from: ShellWindow<App>, number: i64) -> Result {
    windows.apply(WindowRequest::OpenPage {
        from,
        name: PageName::new(format!("page {number}")),
        page: PageNumber::new(number),
    })
}

fn podcasts_on_gallery_home() -> Windows {
    let mut windows = Windows::new();
    windows.set_home(Some(GALLERY));
    windows.set_cards([(PODCASTS, card_of(PODCASTS))]);
    windows
}

#[test]
fn an_opened_app_covers_home_until_back_closes_it() -> Result {
    let mut windows = podcasts_on_gallery_home();
    assert!(windows.shows_home());
    assert_eq!(windows.back_action(), None);

    open_app(&mut windows, PODCASTS, 1)?;

    assert!(!windows.shows_home());
    assert_eq!(windows.focus(), Some(page(PODCASTS, 1)));
    assert_eq!(
        windows.go_back(),
        Some(BackAction::CloseApp(page(PODCASTS, 1)))
    );
    assert_eq!(windows.stacks_from_bottom(), []);
    assert!(windows.shows_home());
    Ok(())
}

#[test]
fn a_page_opens_over_the_page_of_its_app_and_back_shows_the_page_behind() -> Result {
    let mut windows = podcasts_on_gallery_home();
    open_app(&mut windows, PODCASTS, 1)?;

    open_page(&mut windows, page(PODCASTS, 1), 2)?;

    assert_eq!(windows.focus(), Some(page(PODCASTS, 2)));
    assert_eq!(
        windows.go_back(),
        Some(BackAction::ClosePage(page(PODCASTS, 2)))
    );
    assert_eq!(windows.focus(), Some(page(PODCASTS, 1)));
    Ok(())
}

#[test]
fn an_app_opens_at_most_max_pages_and_a_refused_page_changes_nothing() -> Result {
    let mut windows = podcasts_on_gallery_home();
    open_app(&mut windows, PODCASTS, 1)?;
    let mut last = 1;
    for number in (2..).take(MAX_PAGES - 1) {
        open_page(&mut windows, page(PODCASTS, last), number)?;
        last = number;
    }
    let full = windows.clone();

    let refused = open_page(&mut windows, page(PODCASTS, last), last + 1);

    assert_eq!(refused, Err(WindowError::TooManyPages(PODCASTS)));
    assert_eq!(windows, full);
    let pages = windows
        .shown_stack()
        .map(|stack| stack.pages_from_bottom().count());
    assert_eq!(pages, Some(MAX_PAGES));
    Ok(())
}

#[test]
fn a_page_number_already_open_in_the_app_is_refused() -> Result {
    let mut windows = podcasts_on_gallery_home();
    open_app(&mut windows, PODCASTS, 1)?;

    let refused = open_page(&mut windows, page(PODCASTS, 1), 1);

    assert_eq!(refused, Err(WindowError::PageOpen(page(PODCASTS, 1))));
    Ok(())
}

#[test]
fn back_goes_to_the_app_while_it_handles_back_and_closes_the_page_once_declined() -> Result {
    let mut windows = podcasts_on_gallery_home();
    open_app(&mut windows, PODCASTS, 1)?;
    open_page(&mut windows, page(PODCASTS, 1), 2)?;
    windows.apply(WindowRequest::HandleBack {
        window: page(PODCASTS, 2),
        handles: true,
    })?;
    let before = windows.clone();

    assert_eq!(
        windows.go_back(),
        Some(BackAction::ToApp(page(PODCASTS, 2)))
    );
    assert_eq!(windows, before);

    windows.apply(WindowRequest::BackDeclined(page(PODCASTS, 2)))?;
    assert_eq!(windows.focus(), Some(page(PODCASTS, 1)));
    Ok(())
}

#[test]
fn back_on_home_goes_to_the_home_app_only_while_it_handles_back() -> Result {
    let mut windows = podcasts_on_gallery_home();
    assert_eq!(windows.focus(), Some(ShellWindow::Home(GALLERY)));
    assert_eq!(windows.back_action(), None);

    windows.apply(WindowRequest::HandleBack {
        window: ShellWindow::Home(GALLERY),
        handles: true,
    })?;

    assert_eq!(
        windows.back_action(),
        Some(BackAction::ToApp(ShellWindow::Home(GALLERY)))
    );
    windows.apply(WindowRequest::BackDeclined(ShellWindow::Home(GALLERY)))?;
    assert!(windows.home().is_some());
    Ok(())
}

#[test]
fn a_pressed_card_takes_focus_and_back_goes_to_its_app_while_it_handles_back() -> Result {
    let mut windows = podcasts_on_gallery_home();
    let card = ShellWindow::Card(card_of(PODCASTS));
    windows.apply(WindowRequest::HandleBack {
        window: card.clone(),
        handles: true,
    })?;
    assert_eq!(windows.back_action(), None);

    windows.apply(WindowRequest::Press(card.clone()))?;

    assert_eq!(windows.focus(), Some(card.clone()));
    assert_eq!(windows.back_action(), Some(BackAction::ToApp(card)));
    Ok(())
}

#[test]
fn a_window_under_an_app_takes_no_press() -> Result {
    let mut windows = podcasts_on_gallery_home();
    open_app(&mut windows, PODCASTS, 1)?;
    let card = ShellWindow::Card(card_of(PODCASTS));

    let refused = windows.apply(WindowRequest::Press(card.clone()));

    assert_eq!(refused, Err(WindowError::NotShown(card)));
    Ok(())
}

#[test]
fn a_passthrough_page_shows_home_and_the_cards_beneath_it() -> Result {
    let mut windows = podcasts_on_gallery_home();
    open_app(&mut windows, PODCASTS, 1)?;
    let card = ShellWindow::Card(card_of(PODCASTS));
    assert!(!windows.is_shown(&card));

    windows.apply(WindowRequest::Passthrough {
        window: page(PODCASTS, 1),
        passthrough: true,
    })?;

    assert!(windows.shows_home());
    assert!(windows.is_shown(&card));
    assert!(windows.is_shown(&ShellWindow::Home(GALLERY)));
    assert!(windows.cover().is_some_and(|cover| cover.passthrough));
    Ok(())
}

#[test]
fn only_a_page_lets_home_through() {
    let mut windows = podcasts_on_gallery_home();
    let home = ShellWindow::Home(GALLERY);

    let refused = windows.apply(WindowRequest::Passthrough {
        window: home.clone(),
        passthrough: true,
    });

    assert_eq!(refused, Err(WindowError::NotAPage(home)));
}

#[test]
fn a_card_opens_a_page_of_its_app_over_home() -> Result {
    let mut windows = podcasts_on_gallery_home();

    open_page(&mut windows, ShellWindow::Card(card_of(PODCASTS)), 7)?;

    assert_eq!(windows.focus(), Some(page(PODCASTS, 7)));
    let named = windows
        .shown_stack()
        .and_then(|stack| stack.top().name().map(|name| name.as_str().to_owned()));
    assert_eq!(named.as_deref(), Some("page 7"));
    Ok(())
}

#[test]
fn the_launcher_minimizes_the_open_app_which_comes_back_as_it_was_left() -> Result {
    let mut windows = podcasts_on_gallery_home();
    open_app(&mut windows, PODCASTS, 1)?;
    open_page(&mut windows, page(PODCASTS, 1), 2)?;

    windows.apply(WindowRequest::ShowLauncher)?;
    assert!(windows.launcher_shown());
    assert!(windows.shows_home());
    assert_eq!(windows.go_back(), Some(BackAction::HideLauncher));
    assert!(!windows.launcher_shown());
    assert!(windows.shows_home());

    open_app(&mut windows, PODCASTS, 9)?;
    assert_eq!(windows.focus(), Some(page(PODCASTS, 2)));
    Ok(())
}

#[test]
fn closing_a_page_closes_the_pages_above_it_and_home_and_cards_do_not_close() -> Result {
    let mut windows = podcasts_on_gallery_home();
    open_app(&mut windows, PODCASTS, 1)?;
    open_page(&mut windows, page(PODCASTS, 1), 2)?;
    open_page(&mut windows, page(PODCASTS, 2), 3)?;

    windows.apply(WindowRequest::Close(page(PODCASTS, 2)))?;

    assert_eq!(windows.focus(), Some(page(PODCASTS, 1)));
    let card = ShellWindow::Card(card_of(PODCASTS));
    assert_eq!(
        windows.apply(WindowRequest::Close(card.clone())),
        Err(WindowError::NotClosable(card))
    );
    let gone = page(PODCASTS, 3);
    assert_eq!(
        windows.apply(WindowRequest::Close(gone.clone())),
        Err(WindowError::NotOpen(gone))
    );
    Ok(())
}

#[test]
fn the_app_opened_last_lies_on_top_and_back_returns_to_home_keeping_the_other_open() -> Result {
    let mut windows = podcasts_on_gallery_home();
    open_app(&mut windows, PODCASTS, 1)?;
    open_app(&mut windows, GALLERY, 2)?;
    assert_eq!(windows.focus(), Some(page(GALLERY, 2)));

    assert_eq!(
        windows.go_back(),
        Some(BackAction::CloseApp(page(GALLERY, 2)))
    );

    assert!(windows.shows_home());
    assert_eq!(windows.shown_stack(), None);
    assert_eq!(windows.focus(), Some(ShellWindow::Home(GALLERY)));
    assert!(windows.open_apps_last_used_first().eq(&[PODCASTS]));
    Ok(())
}

#[test]
fn closing_ending_or_declining_back_on_the_shown_app_returns_to_home() -> Result {
    let mut windows = podcasts_on_gallery_home();
    open_app(&mut windows, PODCASTS, 1)?;

    open_app(&mut windows, GALLERY, 2)?;
    windows.close_app(&GALLERY);
    assert!(windows.shows_home());
    assert_eq!(windows.shown_stack(), None);
    assert!(windows.open_apps_last_used_first().eq(&[PODCASTS]));

    open_app(&mut windows, GALLERY, 2)?;
    windows.apply(WindowRequest::AppEnded(GALLERY))?;
    assert!(windows.shows_home());
    assert_eq!(windows.shown_stack(), None);
    assert!(windows.open_apps_last_used_first().eq(&[PODCASTS]));

    open_app(&mut windows, GALLERY, 2)?;
    windows.apply(WindowRequest::Close(page(GALLERY, 2)))?;
    assert!(windows.shows_home());
    assert_eq!(windows.shown_stack(), None);
    assert!(windows.open_apps_last_used_first().eq(&[PODCASTS]));

    open_app(&mut windows, GALLERY, 2)?;
    windows.apply(WindowRequest::HandleBack {
        window: page(GALLERY, 2),
        handles: true,
    })?;
    assert_eq!(windows.go_back(), Some(BackAction::ToApp(page(GALLERY, 2))));
    windows.apply(WindowRequest::BackDeclined(page(GALLERY, 2)))?;
    assert!(windows.shows_home());
    assert_eq!(windows.shown_stack(), None);
    assert!(windows.open_apps_last_used_first().eq(&[PODCASTS]));
    Ok(())
}

#[test]
fn back_pops_pages_inside_the_shown_app_before_returning_to_home() -> Result {
    let mut windows = podcasts_on_gallery_home();
    open_app(&mut windows, PODCASTS, 1)?;
    open_app(&mut windows, GALLERY, 1)?;
    open_page(&mut windows, page(GALLERY, 1), 2)?;

    assert_eq!(
        windows.go_back(),
        Some(BackAction::ClosePage(page(GALLERY, 2)))
    );
    assert!(!windows.shows_home());
    assert_eq!(windows.focus(), Some(page(GALLERY, 1)));

    assert_eq!(
        windows.go_back(),
        Some(BackAction::CloseApp(page(GALLERY, 1)))
    );
    assert!(windows.shows_home());
    assert_eq!(windows.shown_stack(), None);
    assert_eq!(windows.focus(), Some(ShellWindow::Home(GALLERY)));
    assert!(windows.open_apps_last_used_first().eq(&[PODCASTS]));
    Ok(())
}

#[test]
fn closing_a_background_app_keeps_the_shown_app_in_front() -> Result {
    let mut windows = podcasts_on_gallery_home();
    open_app(&mut windows, PODCASTS, 1)?;
    open_app(&mut windows, GALLERY, 2)?;

    windows.close_app(&PODCASTS);
    assert!(!windows.shows_home());
    assert_eq!(windows.focus(), Some(page(GALLERY, 2)));
    assert!(windows.open_apps_last_used_first().eq(&[GALLERY]));

    open_app(&mut windows, PODCASTS, 1)?;
    windows.show_open_app(&GALLERY);
    windows.apply(WindowRequest::AppEnded(PODCASTS))?;
    assert!(!windows.shows_home());
    assert_eq!(windows.focus(), Some(page(GALLERY, 2)));
    assert!(windows.open_apps_last_used_first().eq(&[GALLERY]));

    open_app(&mut windows, PODCASTS, 1)?;
    windows.show_open_app(&GALLERY);
    windows.apply(WindowRequest::Close(page(PODCASTS, 1)))?;
    assert!(!windows.shows_home());
    assert_eq!(windows.focus(), Some(page(GALLERY, 2)));
    assert!(windows.open_apps_last_used_first().eq(&[GALLERY]));
    Ok(())
}

#[test]
fn closing_the_only_open_app_shows_home_and_reconciles_state() -> Result {
    let initial = podcasts_on_gallery_home();
    let mut windows = initial.clone();
    open_app(&mut windows, PODCASTS, 1)?;

    assert_eq!(
        windows.go_back(),
        Some(BackAction::CloseApp(page(PODCASTS, 1)))
    );
    assert!(windows.shows_home());
    assert_eq!(windows, initial);

    open_app(&mut windows, PODCASTS, 1)?;
    windows.show_home();
    windows.close_app(&PODCASTS);
    assert!(windows.shows_home());
    assert_eq!(windows, initial);
    Ok(())
}

#[test]
fn closing_the_most_recently_used_app_while_home_is_in_front_keeps_home_in_front() -> Result {
    let mut windows = podcasts_on_gallery_home();
    open_app(&mut windows, PODCASTS, 1)?;
    open_app(&mut windows, GALLERY, 2)?;
    windows.show_home();

    windows.close_app(&GALLERY);

    assert!(windows.shows_home());
    assert_eq!(windows.shown_stack(), None);
    assert_eq!(windows.focus(), Some(ShellWindow::Home(GALLERY)));
    assert!(windows.open_apps_last_used_first().eq(&[PODCASTS]));

    open_app(&mut windows, GALLERY, 2)?;
    windows.show_launcher();

    windows.close_app(&GALLERY);

    assert!(windows.launcher_shown());
    assert!(windows.shows_home());
    assert_eq!(windows.shown_stack(), None);
    assert_eq!(windows.focus(), Some(ShellWindow::Home(GALLERY)));
    assert!(windows.open_apps_last_used_first().eq(&[PODCASTS]));

    windows.hide_launcher();

    assert!(windows.shows_home());
    assert_eq!(windows.shown_stack(), None);
    assert_eq!(windows.focus(), Some(ShellWindow::Home(GALLERY)));
    assert!(windows.open_apps_last_used_first().eq(&[PODCASTS]));
    Ok(())
}

#[test]
fn an_ended_app_leaves_its_pages_and_its_press_behind() -> Result {
    let mut windows = podcasts_on_gallery_home();
    open_app(&mut windows, PODCASTS, 1)?;
    windows.apply(WindowRequest::Press(page(PODCASTS, 1)))?;

    windows.apply(WindowRequest::AppEnded(PODCASTS))?;

    assert_eq!(windows.stacks_from_bottom(), []);
    assert_eq!(windows.pressed(), None);
    assert_eq!(windows.focus(), Some(ShellWindow::Home(GALLERY)));
    Ok(())
}

#[test]
fn an_ended_home_app_and_card_app_stop_taking_back_but_stay_in_place() -> Result {
    let mut windows = podcasts_on_gallery_home();
    windows.set_cards([(GALLERY, card_of(GALLERY))]);
    let card = ShellWindow::Card(card_of(GALLERY));
    for window in [ShellWindow::Home(GALLERY), card.clone()] {
        windows.apply(WindowRequest::HandleBack {
            window,
            handles: true,
        })?;
    }
    windows.apply(WindowRequest::Press(card.clone()))?;

    windows.apply(WindowRequest::AppEnded(GALLERY))?;

    assert_eq!(windows.focus(), Some(card));
    assert_eq!(windows.back_action(), None);
    windows.set_cards([]);
    assert_eq!(windows.focus(), Some(ShellWindow::Home(GALLERY)));
    assert_eq!(windows.back_action(), None);
    Ok(())
}

#[test]
fn opening_an_app_with_pages_open_keeps_them_and_ignores_the_first_page_number() -> Result {
    let mut windows = podcasts_on_gallery_home();
    open_app(&mut windows, PODCASTS, 1)?;
    open_page(&mut windows, page(PODCASTS, 1), 2)?;
    open_app(&mut windows, GALLERY, 3)?;

    open_app(&mut windows, PODCASTS, 4)?;

    assert_eq!(windows.focus(), Some(page(PODCASTS, 2)));
    assert!(!windows.is_open(&page(PODCASTS, 4)));
    Ok(())
}

#[test]
fn a_card_keeps_its_back_handling_while_its_app_lists_it() -> Result {
    let mut windows = podcasts_on_gallery_home();
    let card = ShellWindow::Card(card_of(PODCASTS));
    windows.apply(WindowRequest::HandleBack {
        window: card.clone(),
        handles: true,
    })?;
    windows.apply(WindowRequest::Press(card.clone()))?;

    windows.set_cards([(PODCASTS, card_of(PODCASTS))]);
    assert_eq!(windows.back_action(), Some(BackAction::ToApp(card)));

    windows.set_cards([]);
    assert_eq!(windows.pressed(), None);
    assert_eq!(windows.back_action(), None);
    Ok(())
}

#[test]
fn a_request_for_the_apps_of_one_kind_names_the_same_windows_for_another() {
    let request = WindowRequest::OpenPage {
        from: page(PODCASTS, 1),
        name: PageName::new("episode"),
        page: PageNumber::new(2),
    };

    let mapped = request.map_app(str::len);

    assert_eq!(
        mapped,
        WindowRequest::OpenPage {
            from: ShellWindow::Page {
                app: PODCASTS.len(),
                page: PageNumber::new(1),
            },
            name: PageName::new("episode"),
            page: PageNumber::new(2),
        }
    );
    let card = ShellWindow::Card(card_of(PODCASTS));
    assert_eq!(card.clone().map_app(str::len), card.map_app(|_| 0));
}

#[test]
fn back_reaches_an_app_opened_handling_back_and_its_end_closes_its_page() -> Result {
    let mut windows = podcasts_on_gallery_home();

    windows.open_app_handling_back(PODCASTS, PageNumber::new(0));

    assert_eq!(windows.focus(), Some(page(PODCASTS, 0)));
    assert_eq!(
        windows.go_back(),
        Some(BackAction::ToApp(page(PODCASTS, 0)))
    );
    assert!(windows.is_open(&page(PODCASTS, 0)));
    windows.apply(WindowRequest::AppEnded(PODCASTS))?;
    assert_eq!(windows.stacks_from_bottom(), []);
    assert!(windows.shows_home());
    Ok(())
}

#[test]
fn an_ended_home_stays_closed_until_it_restarts_or_home_changes_to_another_app() {
    let mut windows = podcasts_on_gallery_home();
    windows.set_home_handling_back(GALLERY);
    assert_eq!(
        windows.back_action(),
        None,
        "the home window that was open keeps how it takes back"
    );

    windows.end_home();
    windows.set_home(Some(GALLERY));

    assert_eq!(windows.home(), None);
    assert_eq!(windows.ended_home(), Some(&GALLERY));
    assert_eq!(windows.focus(), None);

    windows.restart_home();
    assert_eq!(windows.focus(), Some(ShellWindow::Home(GALLERY)));
    windows.end_home();
    windows.set_home(Some(PODCASTS));
    assert_eq!(windows.ended_home(), None);
    windows.set_home(Some(GALLERY));
    assert_eq!(windows.focus(), Some(ShellWindow::Home(GALLERY)));
    windows.end_home();
    windows.set_home(None);
    assert_eq!(windows.ended_home(), None);
    windows.set_home(Some(GALLERY));
    windows.set_home(None);
    assert_eq!(windows.home(), None);
}

#[test]
fn a_home_window_that_takes_back_gets_the_back_of_home() {
    let mut windows = Windows::new();

    windows.set_home_handling_back(GALLERY);

    assert_eq!(
        windows.back_action(),
        Some(BackAction::ToApp(ShellWindow::Home(GALLERY)))
    );
}

#[test]
fn closing_an_app_closes_its_pages_and_shows_home_again() -> Result {
    let mut windows = podcasts_on_gallery_home();
    open_app(&mut windows, PODCASTS, 1)?;
    open_page(&mut windows, page(PODCASTS, 1), 2)?;

    windows.close_app(&PODCASTS);

    assert_eq!(windows.stacks_from_bottom(), []);
    assert!(windows.shows_home());
    Ok(())
}

#[test]
fn the_open_apps_are_listed_last_used_first_and_showing_one_raises_it_over_the_launcher() -> Result
{
    let mut windows = podcasts_on_gallery_home();
    open_app(&mut windows, PODCASTS, 1)?;
    open_app(&mut windows, GALLERY, 2)?;
    windows.show_launcher();
    assert!(windows.open_apps_last_used_first().eq(&[GALLERY, PODCASTS]));

    windows.show_open_app(&PODCASTS);

    assert!(!windows.launcher_shown());
    assert_eq!(windows.focus(), Some(page(PODCASTS, 1)));
    assert!(windows.open_apps_last_used_first().eq(&[PODCASTS, GALLERY]));
    Ok(())
}

#[test]
fn showing_an_app_without_open_pages_leaves_the_windows_as_they_are() -> Result {
    let mut windows = podcasts_on_gallery_home();
    open_app(&mut windows, GALLERY, 1)?;
    windows.show_launcher();
    let before = windows.clone();

    windows.show_open_app(&PODCASTS);

    assert_eq!(windows, before);
    Ok(())
}
