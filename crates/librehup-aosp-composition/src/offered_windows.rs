// SPDX-License-Identifier: GPL-3.0-only
use std::collections::{BTreeMap, BTreeSet};

use lavashell_core::prelude::{Dp, Size};
use librehup_hosted_apps::{
    AppBinder, AppCards, BindingId, HostedApps, HostedWindow, RequestedSize, WindowId,
};
use librehup_media_core::{PackageName, SourceApp};
use librehup_shell_model::{CardId, CardNames, ProviderId, Shell, ShellWindow};

use crate::app_identities::AppIdentities;

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct OfferedWindows {
    pub(crate) shell: Shell,
    pub(crate) cards: BTreeMap<CardId, OfferedCard>,
    pub(crate) homes: Vec<OfferedHome>,
    pub(crate) attached: BTreeMap<ProviderId, BindingId>,
    pub(crate) identities: BTreeMap<ProviderId, SourceApp>,
    pub(crate) full_screen: BTreeSet<ProviderId>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OfferedHome {
    pub(crate) app: ProviderId,
    pub(crate) shown: Option<HostedWindow>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OfferedCard {
    pub(crate) window: HostedWindow,
    pub(crate) requested: Option<Size>,
}

impl OfferedWindows {
    pub(crate) fn follow<B: AppBinder>(
        &mut self,
        apps: &HostedApps<B>,
        identities: &AppIdentities,
    ) {
        let cards: Vec<(ProviderId, BindingId, &AppCards)> = (apps.cards())
            .map(|(service, binding, listed)| (ProviderId::from(service), binding, listed))
            .collect();
        self.order(
            cards
                .iter()
                .map(|(provider, _, listed)| (provider, listed.names())),
        );
        self.cards = (cards.iter())
            .flat_map(|(provider, binding, listed)| {
                listed.iter().map(move |(name, card)| {
                    let offered = OfferedCard {
                        window: HostedWindow {
                            binding: *binding,
                            window: card.window,
                        },
                        requested: card.size.map(to_size),
                    };
                    (CardId::new(provider.clone(), name.clone()), offered)
                })
            })
            .collect();
        self.homes = (apps.homes())
            .map(|home| OfferedHome {
                app: ProviderId::from(home.app),
                shown: home.shown,
            })
            .collect();
        self.attached = (apps.attached())
            .map(|(service, binding)| (ProviderId::from(service), binding))
            .collect();
        self.full_screen = (apps.full_screen_apps())
            .map(|(service, _)| ProviderId::from(service))
            .collect();
        self.identities = (apps.attached())
            .filter_map(|(service, _)| {
                let identity = identities.of(&PackageName::new(service.package()))?;
                Some((ProviderId::from(service), identity.clone()))
            })
            .collect();
    }

    pub(crate) fn window_of(&self, window: &ShellWindow<ProviderId>) -> Option<HostedWindow> {
        match window {
            ShellWindow::Home(app) => (self.homes.iter())
                .find(|home| home.app == *app)
                .and_then(|home| home.shown),
            ShellWindow::Card(card) => self.cards.get(card).map(|listed| listed.window),
            ShellWindow::Page { app, page } => Some(HostedWindow {
                binding: *self.attached.get(app)?,
                window: WindowId::of_page(*page).ok()?,
            }),
        }
    }

    pub(crate) fn home_windows(&self) -> impl Iterator<Item = ShellWindow<ProviderId>> {
        (self.homes.iter())
            .filter(|home| home.shown.is_some())
            .map(|home| ShellWindow::Home(home.app.clone()))
    }

    fn order<'a>(&mut self, listed: impl IntoIterator<Item = (&'a ProviderId, &'a CardNames)>) {
        let mut gone: BTreeSet<ProviderId> =
            (self.shell.providers().into_iter()).cloned().collect();
        for (provider, names) in listed {
            let _listed_now = gone.remove(provider);
            self.shell.set_cards(provider, names);
        }
        for provider in &gone {
            self.shell.set_cards(provider, &CardNames::default());
        }
    }
}

fn to_size(requested: RequestedSize) -> Size {
    Size::new(
        Dp::new(f64::from(requested.width())),
        Dp::new(f64::from(requested.height())),
    )
}
