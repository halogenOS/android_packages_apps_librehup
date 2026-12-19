// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::rc::Rc;

use lavashell_core::prelude::{Dp, Ui};
use librehup_screens_launcher::{AppId, Apps};
use librehup_screens_theme::{PartLook, VehicleTheme};
use librehup_screens_vehicle_home::{CardContent, CardContents, ShownContent};
use librehup_shell_model::{CardError, CardId, CardName, CardNames, ProviderId, Shell};
use librehup_vehicle_apps::{CardSettings, CardSwitch, CardView, CardsOnHomeChoice, VehicleApp};

use crate::compose::Inputs;

pub(crate) struct IncludedAppCards {
    apps: BTreeMap<CardId, AppId>,
    names: BTreeMap<ProviderId, CardNames>,
    views: Vec<(CardId, Rc<dyn CardView>)>,
    contents: Vec<(CardId, ShownContent)>,
    choice: CardsOnHomeChoice,
}

impl IncludedAppCards {
    pub(crate) fn new(
        apps: &Apps,
        choice: CardsOnHomeChoice,
        inputs: &Inputs,
    ) -> Result<Self, CardError> {
        let offered: Vec<(AppId, CardId, Rc<dyn CardView>)> = (apps.iter())
            .filter_map(|(id, app)| Some((id, app.card.as_ref()?)))
            .map(|(id, card)| (id, card.id.clone(), Rc::clone(&card.view)))
            .collect();
        let apps = (offered.iter())
            .map(|(app, card, _)| (card.clone(), *app))
            .collect();
        let views: Vec<(CardId, Rc<dyn CardView>)> = (offered.into_iter())
            .map(|(_, card, view)| (card, view))
            .collect();
        let mut listed: BTreeMap<ProviderId, Vec<CardName>> = BTreeMap::new();
        for (id, _) in &views {
            listed
                .entry(id.provider().clone())
                .or_default()
                .push(id.name().clone());
        }
        let names = (listed.into_iter())
            .map(|(provider, names)| Ok((provider, CardNames::new(names)?)))
            .collect::<Result<_, CardError>>()?;
        let contents = (views.iter())
            .map(|(id, view)| {
                let content: Rc<dyn CardContent> = Rc::new(AppCardContent {
                    view: Rc::clone(view),
                    inputs: inputs.clone(),
                });
                (id.clone(), ShownContent::AsLargeAsContent(content))
            })
            .collect();
        Ok(Self {
            apps,
            names,
            views,
            contents,
            choice,
        })
    }

    pub(crate) fn shell_after(&self, hosted: &Shell) -> Shell {
        let mut shell = hosted.clone();
        for (provider, names) in &self.names {
            let on_home =
                |name: &CardName| (self.choice).shows(&CardId::new(provider.clone(), name.clone()));
            shell.set_cards(provider, &names.filtered(on_home));
        }
        shell
    }

    pub(crate) fn app_of(&self, card: &CardId) -> Option<AppId> {
        self.apps.get(card).copied()
    }

    pub(crate) fn contents_after(&self, hosted: CardContents) -> CardContents {
        let mut contents = hosted;
        contents.extend(self.contents.iter().cloned());
        contents
    }

    pub(crate) fn switch_of(&self, app: &VehicleApp) -> Option<CardSwitch> {
        (app.card.as_ref()).map(|card| self.choice.switch(card.id.clone()))
    }

    pub(crate) fn follow_sources(&self) {
        self.views
            .iter()
            .for_each(|(_, view)| view.follow_sources());
    }
}

struct AppCardContent {
    view: Rc<dyn CardView>,
    inputs: Inputs,
}

impl CardContent for AppCardContent {
    fn compose(&self, ui: &mut Ui, theme: &VehicleTheme) {
        let settings = CardSettings {
            driver_side: self.inputs.apps_driver_side(),
            units: self.inputs.units,
        };
        self.view.compose(ui, theme, &settings);
    }

    fn look(&self) -> PartLook {
        self.view.look()
    }

    fn preferred_width(&self) -> Option<Dp> {
        self.view.preferred_width()
    }
}
