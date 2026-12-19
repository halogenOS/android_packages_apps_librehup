// SPDX-License-Identifier: GPL-3.0-only
use librehup_settings_core::CardsOnHome;
use librehup_shell_model::{CardId, CardName, ProviderId};

fn card(name: &str) -> CardId {
    CardId::new(ProviderId::new("org.example.app"), CardName::new(name))
}

#[test]
fn toggling_a_card_puts_it_on_home_and_takes_it_off_again() {
    let weather = CardsOnHome::default().toggled(&card("weather"));
    let both = weather.toggled(&card("agenda"));

    assert!(weather.shows(&card("weather")) && !weather.shows(&card("agenda")));
    assert!(both.shows(&card("weather")) && both.shows(&card("agenda")));
    assert_eq!(both.toggled(&card("agenda")), weather);
    assert_eq!(weather.toggled(&card("weather")), CardsOnHome::default());
}
