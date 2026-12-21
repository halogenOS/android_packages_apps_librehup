// SPDX-License-Identifier: GPL-3.0-only
use std::rc::Rc;

use lavashell_core::prelude::{State, Ui};
use librehup_language::Language;
use librehup_screens_controls::Taps;
use librehup_screens_theme::VehicleTheme;
use librehup_settings_core::{
    IntegrationsAction, IntegrationsStatus, KeyboardChange, LayoutError, Settings, SettingsChange,
    SettingsSource, SettingsWatch, ThemedIconsReport,
};
use librehup_shell_model::{HomeApps, HomeAppsChange, IncludedAppKey};
use librehup_vehicle_apps::{
    AppBuildError, AppPage, CardSwitch, HomeChoices, PageArea, VehicleApp,
};

use crate::action::SettingsAction;
use crate::tab::{SettingsTab, ShownPage};
use crate::words::Words;
use crate::{HomeState, SettingsScreen, SettingsScreenError, SettingsState, ShownCard};

const HOME_KEY: &str = "settings";

pub struct SettingsSources {
    pub settings: SettingsSource,
    pub on_refused: Box<dyn Fn(LayoutError)>,
    pub themed_icons: State<ThemedIconsReport>,
    pub home: HomeChoices,
    pub integrations: State<IntegrationsStatus>,
    pub on_integration: Box<dyn Fn(IntegrationsAction)>,
    pub language: Language,
}

struct SettingsPage {
    screen: SettingsScreen,
    settings: State<Settings>,
    themed_icons: State<ThemedIconsReport>,
    home: HomeChoices,
    integrations: State<IntegrationsStatus>,
    shown: State<ShownPage>,
    taps: Taps<SettingsAction>,
    _watch: SettingsWatch,
}

impl SettingsPage {
    fn home(&self) -> HomeState {
        let cards = (self.home.offered_cards.iter())
            .map(|card| ShownCard {
                card: card.clone(),
                on_home: self.home.cards.shows(&card.id),
            })
            .collect();
        HomeState {
            app_shown: !self.home.apps.with(HomeApps::is_hidden),
            cards,
        }
    }
}

impl AppPage for SettingsPage {
    fn compose(&self, ui: &mut Ui, theme: &VehicleTheme, area: &PageArea, _: Option<&CardSwitch>) {
        let state = SettingsState {
            settings: self.settings.get(),
            themed_icons: self.themed_icons.get(),
            home: self.home(),
            integrations: self.integrations.get(),
            shown: self.shown.get(),
            kept_free: area.covered,
        };
        self.screen.compose(ui, theme, &state, &self.taps);
    }

    fn can_go_back(&self) -> bool {
        self.shown.get().behind().is_some()
    }

    fn go_back(&self) -> bool {
        let behind = self.shown.peek().behind();
        if let Some(page) = behind {
            self.shown.set(page);
        }
        behind.is_some()
    }
}

/// # Errors
/// Returns an error when an icon of the app or of its page cannot be decoded.
pub fn settings_app(sources: SettingsSources) -> Result<VehicleApp, AppBuildError> {
    let SettingsSources {
        settings: source,
        on_refused,
        themed_icons,
        home,
        integrations,
        on_integration,
        language,
    } = sources;
    let screen = SettingsScreen::new(language)
        .map_err(|SettingsScreenError::Icon(error)| AppBuildError::DecodeIcon(error))?;
    let settings = State::new(source.current());
    let watched = settings.clone();
    let watch = source.watch(move |changed| watched.set_if_changed(changed.clone()));
    let shown = State::new(ShownPage::Tab(SettingsTab::Display));
    let handler = ActionHandler {
        source,
        on_refused,
        home: home.clone(),
        shown: shown.clone(),
        on_integration,
    };
    let handler = Rc::new(handler);
    let page = SettingsPage {
        screen,
        settings,
        themed_icons,
        home,
        integrations,
        shown,
        taps: Taps::new(move |action| handler.handle(action)),
        _watch: watch,
    };
    Ok(VehicleApp {
        name: Words::of(language).app_name,
        icon: (lavashell_lucide::SETTINGS.icon()).map_err(AppBuildError::DecodeIcon)?,
        page: Box::new(page),
        card: None,
        home: Some(IncludedAppKey::new(HOME_KEY)),
    })
}

struct ActionHandler {
    source: SettingsSource,
    on_refused: Box<dyn Fn(LayoutError)>,
    home: HomeChoices,
    shown: State<ShownPage>,
    on_integration: Box<dyn Fn(IntegrationsAction)>,
}

impl ActionHandler {
    fn handle(&self, action: SettingsAction) {
        match action {
            SettingsAction::Show(page) => self.shown.set_if_changed(page),
            SettingsAction::Change(change) => self.change(change),
            SettingsAction::AddLayout(layout) => {
                self.change(SettingsChange::Keyboard(KeyboardChange::AddLayout(layout)));
                self.shown
                    .set_if_changed(ShownPage::Tab(SettingsTab::Keyboard));
            }
            SettingsAction::SetHomeAppShown(shown) => self.home.apps.change(if shown {
                HomeAppsChange::Show
            } else {
                HomeAppsChange::Hide
            }),
            SettingsAction::SetCard { card, on } => self.home.cards.set(&card, on),
            SettingsAction::Integrations(action) => (self.on_integration)(action),
        }
    }

    fn change(&self, change: SettingsChange) {
        if let Err(refusal) = self.source.change(change) {
            (self.on_refused)(refusal);
        }
    }
}
