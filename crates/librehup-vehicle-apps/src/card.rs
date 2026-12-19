// SPDX-License-Identifier: GPL-3.0-only
use std::rc::Rc;

use lavashell_core::prelude::{Dp, State, Ui};
use librehup_screens_theme::{PartLook, VehicleTheme};
use librehup_settings_core::CardsOnHome;
use librehup_shell_model::CardId;

use crate::{DriverSide, MeasurementSystem};

#[derive(Clone)]
pub struct AppCard {
    pub id: CardId,
    pub view: Rc<dyn CardView>,
}

pub trait CardView {
    fn compose(&self, ui: &mut Ui, theme: &VehicleTheme, settings: &CardSettings);

    fn look(&self) -> PartLook {
        PartLook::Vehicle
    }

    fn preferred_width(&self) -> Option<Dp> {
        None
    }

    fn follow_sources(&self) {}
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardSettings {
    pub driver_side: DriverSide,
    pub units: MeasurementSystem,
}

#[derive(Clone)]
pub struct CardsOnHomeChoice {
    chosen: State<CardsOnHome>,
    toggle: Rc<dyn Fn(&CardId)>,
}

impl CardsOnHomeChoice {
    pub fn new(chosen: State<CardsOnHome>, toggle: impl Fn(&CardId) + 'static) -> Self {
        Self {
            chosen,
            toggle: Rc::new(toggle),
        }
    }

    #[must_use]
    pub fn shows(&self, card: &CardId) -> bool {
        self.chosen.with(|chosen| chosen.shows(card))
    }

    pub fn set(&self, card: &CardId, on: bool) {
        if self.chosen.peek_with(|chosen| chosen.shows(card)) != on {
            (self.toggle)(card);
        }
    }

    #[must_use]
    pub fn switch(&self, card: CardId) -> CardSwitch {
        CardSwitch {
            card,
            choice: self.clone(),
        }
    }
}

#[derive(Clone)]
pub struct CardSwitch {
    card: CardId,
    choice: CardsOnHomeChoice,
}

impl CardSwitch {
    #[must_use]
    pub fn is_on_home(&self) -> bool {
        self.choice.shows(&self.card)
    }

    pub fn toggle(&self) {
        (self.choice.toggle)(&self.card);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use lavashell_core::prelude::State;
    use librehup_settings_core::CardsOnHome;
    use librehup_shell_model::{CardId, CardName, ProviderId};

    use super::CardsOnHomeChoice;

    fn card(name: &str) -> CardId {
        CardId::new(ProviderId::new("org.example.app"), CardName::new(name))
    }

    #[test]
    fn a_switch_requests_only_its_own_card_and_shows_what_the_choice_stores() {
        let chosen = State::new(CardsOnHome::default());
        let requested: Rc<RefCell<Vec<CardId>>> = Rc::default();
        let record = Rc::clone(&requested);
        let choice = CardsOnHomeChoice::new(chosen.clone(), move |card| {
            record.borrow_mut().push(card.clone());
        });
        let weather = choice.switch(card("weather"));

        weather.toggle();
        assert!(!weather.is_on_home());
        chosen.set(CardsOnHome::default().toggled(&card("weather")));

        assert!(weather.is_on_home());
        assert!(!choice.shows(&card("agenda")));
        assert_eq!(*requested.borrow(), [card("weather")]);
    }

    #[test]
    fn setting_a_card_asks_only_when_it_is_not_where_it_is_set_to_be() {
        let chosen = State::new(CardsOnHome::default());
        let requested: Rc<RefCell<Vec<CardId>>> = Rc::default();
        let record = Rc::clone(&requested);
        let choice = CardsOnHomeChoice::new(chosen.clone(), move |card| {
            record.borrow_mut().push(card.clone());
        });

        choice.set(&card("weather"), false);
        choice.set(&card("weather"), true);
        chosen.set(CardsOnHome::default().toggled(&card("weather")));
        choice.set(&card("weather"), true);

        assert_eq!(*requested.borrow(), [card("weather")]);
    }
}
