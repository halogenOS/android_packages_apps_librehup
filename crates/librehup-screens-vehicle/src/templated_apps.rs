// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::rc::Rc;

use lavashell_core::prelude::{Derived, Dp, Insets, State, StreamImage, Ui};
use librehup_screens_controls::Taps;
use librehup_screens_launcher::{LaunchableTemplatedApp, LaunchableTemplatedApps};
use librehup_screens_templated_apps::{
    CARD_WIDTH, ShellCover, ShownTemplatedApp, TemplateImages, TemplatedAppCardTap,
    TemplatedAppScreens,
};
use librehup_screens_theme::VehicleTheme;
use librehup_screens_vehicle_home::{CardContent, CardContents, ShownContent};
use librehup_settings_core::HourCycle;
use librehup_shell_model::{CardError, CardId, CardName, CardNames, HostedApp, ProviderId, Shell};
use librehup_templated_apps::{
    Screen, TemplatedAppCatalog, TemplatedAppId, TemplatedAppInteraction, TemplatedAppKind,
};

use crate::ShellApp;
use crate::compose::Inputs;

pub(crate) type TemplatedAppInteractions = Rc<dyn Fn(TemplatedAppId, TemplatedAppInteraction)>;

#[derive(Clone)]
pub(crate) struct TemplatedAppInputs {
    pub catalog: State<TemplatedAppCatalog>,
    pub images: State<TemplateImages>,
    pub map_frames: State<BTreeMap<TemplatedAppId, StreamImage>>,
    pub homes: Derived<Vec<TemplatedAppId>>,
}

impl TemplatedAppInputs {
    pub(crate) fn new() -> Self {
        let catalog = State::new(TemplatedAppCatalog::new());
        let homes = {
            let catalog = catalog.clone();
            Derived::new(move || {
                catalog.with(|catalog| catalog.launcher_apps().map(|app| app.id.clone()).collect())
            })
        };
        Self {
            catalog,
            images: State::new(TemplateImages::default()),
            map_frames: State::new(BTreeMap::new()),
            homes,
        }
    }

    pub(crate) fn launchable(&self) -> Derived<LaunchableTemplatedApps> {
        let (catalog, images) = (self.catalog.clone(), self.images.clone());
        Derived::new(move || {
            images.with(|images| {
                catalog.with(|catalog| {
                    LaunchableTemplatedApps::new(
                        (catalog.launcher_apps())
                            .map(|app| LaunchableTemplatedApp {
                                id: app.id.clone(),
                                label: app.label.clone(),
                                icon: app.icon.and_then(|icon| images.get(icon)).cloned(),
                            })
                            .collect(),
                    )
                })
            })
        })
    }

    pub(crate) fn shows_map_on_home(&self, app: &TemplatedAppId) -> bool {
        self.catalog.with(|catalog| {
            catalog
                .app(app)
                .is_some_and(|app| app.is(TemplatedAppKind::Navigation))
        })
    }

    pub(crate) fn goes_back_within(&self, app: &TemplatedAppId) -> bool {
        self.catalog.with(|catalog| {
            (catalog.app(app))
                .and_then(|app| app.screen.as_ref())
                .is_some_and(Screen::goes_back_within_app)
        })
    }

    pub(crate) fn goes_back_on_home(&self, app: &TemplatedAppId) -> bool {
        !self.shows_map_on_home(app) && self.goes_back_within(app)
    }

    pub(crate) fn compose(
        &self,
        ui: &mut Ui,
        (screens, theme): (&TemplatedAppScreens, &VehicleTheme),
        app: &TemplatedAppId,
        (hour_cycle, taps): (HourCycle, &Taps<TemplatedAppInteraction>),
        cover: &ShellCover,
    ) {
        self.with_shown(app, (hour_cycle, taps), |shown| {
            screens.compose(ui, theme, shown, cover);
        });
    }

    pub(crate) fn compose_map(
        &self,
        ui: &mut Ui,
        (screens, theme): (&TemplatedAppScreens, &VehicleTheme),
        app: &TemplatedAppId,
        (hour_cycle, taps): (HourCycle, &Taps<TemplatedAppInteraction>),
        cover: Insets,
    ) {
        self.with_shown(app, (hour_cycle, taps), |shown| {
            screens.compose_map(ui, theme, shown, cover);
        });
    }

    fn with_shown(
        &self,
        app: &TemplatedAppId,
        (hour_cycle, taps): (HourCycle, &Taps<TemplatedAppInteraction>),
        compose: impl FnOnce(&ShownTemplatedApp<'_>),
    ) {
        self.catalog.with(|catalog| {
            let Some(shown_app) = catalog.app(app) else {
                return;
            };
            self.images.with(|images| {
                self.map_frames.with(|frames| {
                    compose(&ShownTemplatedApp {
                        app: shown_app,
                        images,
                        map_frame: frames.get(app),
                        hour_cycle,
                        taps,
                    });
                });
            });
        });
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TemplatedAppCard {
    Turn,
    Suggestions,
}

enum SuggestionEligibility<'a> {
    Any,
    Only(&'a TemplatedAppId),
    Blocked,
}

impl<'a> SuggestionEligibility<'a> {
    const fn for_home(home: Option<&'a ShellApp>) -> Self {
        match home {
            None => Self::Any,
            Some(ShellApp::Hosted(HostedApp::TemplatedApp(app))) => Self::Only(app),
            Some(ShellApp::Included(_) | ShellApp::Hosted(_)) => Self::Blocked,
        }
    }

    fn includes(&self, app: &TemplatedAppId) -> bool {
        match self {
            Self::Any => true,
            Self::Only(allowed) => *allowed == app,
            Self::Blocked => false,
        }
    }
}

impl TemplatedAppCard {
    const ALL: [Self; 2] = [Self::Turn, Self::Suggestions];

    fn id(self) -> CardId {
        let name = match self {
            Self::Turn => "turn",
            Self::Suggestions => "suggestions",
        };
        CardId::new(provider(), CardName::new(name))
    }

    fn app(self, catalog: &TemplatedAppCatalog, home: Option<&ShellApp>) -> Option<TemplatedAppId> {
        match self {
            Self::Turn => (catalog.navigating())
                .filter(|app| app.trip.is_some())
                .map(|app| app.id.clone()),
            Self::Suggestions => {
                let eligibility = SuggestionEligibility::for_home(home);
                catalog
                    .suggestions()
                    .find(|(app, _)| eligibility.includes(&app.id))
                    .map(|(app, _)| app.id.clone())
            }
        }
    }
}

fn provider() -> ProviderId {
    ProviderId::new("templated-apps")
}

pub(crate) struct TemplatedAppCards {
    inputs: TemplatedAppInputs,
    names: CardNames,
    contents: Vec<(CardId, ShownContent)>,
}

impl TemplatedAppCards {
    pub(crate) fn new(
        screens: &TemplatedAppScreens,
        inputs: &Inputs,
        taps: &Taps<TemplatedAppCardTap>,
    ) -> Result<Self, CardError> {
        let names = (TemplatedAppCard::ALL.into_iter())
            .map(|card| card.id().name().clone())
            .collect();
        let contents = (TemplatedAppCard::ALL.into_iter())
            .map(|card| {
                let content: Rc<dyn CardContent> = Rc::new(TemplatedAppCardContent {
                    card,
                    screens: screens.clone(),
                    inputs: inputs.clone(),
                    taps: taps.wrapping(|tap| tap),
                });
                (card.id(), ShownContent::AsLargeAsContent(content))
            })
            .collect();
        Ok(Self {
            inputs: inputs.templated_apps.clone(),
            names: CardNames::new(names)?,
            contents,
        })
    }

    pub(crate) fn shell_after(&self, shell: &Shell, home: Option<&ShellApp>) -> Shell {
        let shown: Vec<CardId> = self.inputs.catalog.with(|catalog| {
            (TemplatedAppCard::ALL.into_iter())
                .filter(|card| card.app(catalog, home).is_some())
                .map(TemplatedAppCard::id)
                .collect()
        });
        let mut shell = shell.clone();
        let has_content = |name: &CardName| shown.iter().any(|card| card.name() == name);
        shell.set_cards(&provider(), &self.names.filtered(has_content));
        shell
    }

    pub(crate) fn app_of(&self, card: &CardId, home: Option<&ShellApp>) -> Option<TemplatedAppId> {
        let shown = TemplatedAppCard::ALL
            .into_iter()
            .find(|shown| shown.id() == *card)?;
        self.inputs.catalog.with(|catalog| shown.app(catalog, home))
    }

    pub(crate) fn contents_after(&self, hosted: CardContents) -> CardContents {
        let mut contents = hosted;
        contents.extend(self.contents.iter().cloned());
        contents
    }
}

struct TemplatedAppCardContent {
    card: TemplatedAppCard,
    screens: TemplatedAppScreens,
    inputs: Inputs,
    taps: Taps<TemplatedAppCardTap>,
}

impl CardContent for TemplatedAppCardContent {
    fn compose(&self, ui: &mut Ui, theme: &VehicleTheme) {
        let templated_apps = &self.inputs.templated_apps;
        let images = templated_apps.images.get();
        let taps = self.taps.wrapping(|tap| tap);
        templated_apps.catalog.with(|catalog| match self.card {
            TemplatedAppCard::Turn => {
                let hour_cycle = self.inputs.taskbar_settings().hour_cycle;
                if let Some(card) = self.screens.turn_card(catalog, images, hour_cycle, taps) {
                    card.compose(ui, theme);
                }
            }
            TemplatedAppCard::Suggestions => {
                let home = self.inputs.held_home();
                let eligibility = SuggestionEligibility::for_home(home.as_ref());
                if let Some(card) = self.screens.suggestions_card(
                    catalog,
                    |app| eligibility.includes(app),
                    images,
                    taps,
                ) {
                    card.compose(ui, theme);
                }
            }
        });
    }

    fn preferred_width(&self) -> Option<Dp> {
        Some(CARD_WIDTH)
    }
}
