// SPDX-License-Identifier: GPL-3.0-only

use librehup_shell_model::{CardError, CardId, CardName, CardNames, ProviderId, Shell};

fn card(provider: &str) -> CardId {
    CardId::new(ProviderId::new(provider), CardName::new("card"))
}

fn names(names: &[&str]) -> Result<CardNames, CardError> {
    CardNames::new(names.iter().copied().map(CardName::new).collect())
}

fn listed(shell: &Shell) -> Vec<String> {
    let name = |card: &CardId| card.name().as_str().to_owned();
    shell.visible_cards().map(name).collect()
}

#[test]
fn a_provider_sets_its_cards_where_its_first_card_was() -> Result<(), CardError> {
    let [before, provider, after] =
        ["org.example.before", "org.example.app", "org.example.after"].map(ProviderId::new);
    let mut shell = Shell::new();
    shell.set_cards(&before, &names(&["b"])?);
    shell.set_cards(&provider, &names(&["one", "two"])?);
    shell.set_cards(&after, &names(&["a"])?);
    assert_eq!(listed(&shell), ["b", "one", "two", "a"]);

    shell.set_cards(&provider, &names(&["three", "one"])?);

    assert_eq!(listed(&shell), ["b", "three", "one", "a"]);
    Ok(())
}

#[test]
fn a_kept_name_keeps_its_card_and_a_dropped_name_is_forgotten() -> Result<(), CardError> {
    let provider = ProviderId::new("org.example.app");
    let [kept, dropped] =
        ["kept", "dropped"].map(|name| CardId::new(provider.clone(), CardName::new(name)));
    let mut shell = Shell::new();
    shell.set_cards(&provider, &names(&["kept", "dropped"])?);
    shell.set_card_content_present(&kept, false)?;
    shell.remove_card(&dropped)?;

    shell.set_cards(&provider, &names(&["kept"])?);

    assert_eq!(shell.visible_cards().count(), 0);
    assert_eq!(
        shell.restore_card(&dropped, 0),
        Err(CardError::UnknownCard(dropped))
    );
    shell.set_card_content_present(&kept, true)?;
    assert_eq!(shell.visible_cards().collect::<Vec<_>>(), [&kept]);
    Ok(())
}

#[test]
fn a_removed_card_that_is_still_listed_stays_removed() -> Result<(), CardError> {
    let provider = ProviderId::new("org.example.app");
    let removed = CardId::new(provider.clone(), CardName::new("removed"));
    let mut shell = Shell::new();
    shell.set_cards(&provider, &names(&["removed", "shown"])?);
    shell.remove_card(&removed)?;

    shell.set_cards(&provider, &names(&["shown", "removed", "new"])?);

    assert_eq!(listed(&shell), ["shown", "new"]);
    shell.restore_card(&removed, 0)?;
    assert_eq!(listed(&shell), ["removed", "shown", "new"]);
    Ok(())
}

#[test]
fn a_name_listed_twice_is_refused() {
    assert_eq!(
        names(&["one", "two", "one"]),
        Err(CardError::RepeatedName(CardName::new("one")))
    );
}

#[test]
fn arbitrary_providers_register_without_core_support() {
    let mut shell = Shell::new();
    let weather = card("org.example.weather.current");
    let traffic = card("net.example.traffic.incidents");

    assert!(shell.register_card(weather.clone(), 0, true).is_ok());
    assert!(shell.register_card(traffic.clone(), 1, true).is_ok());

    assert_eq!(
        shell.visible_cards().collect::<Vec<_>>(),
        [&weather, &traffic]
    );
}

#[test]
fn content_updates_preserve_placement_order() {
    let mut shell = Shell::new();
    let first = card("provider.one.primary");
    let second = card("provider.two.primary");
    let third = card("provider.three.primary");
    assert!(shell.register_card(first.clone(), 0, true).is_ok());
    assert!(shell.register_card(second.clone(), 1, false).is_ok());
    assert!(shell.register_card(third.clone(), 1, true).is_ok());
    assert_eq!(shell.visible_cards().collect::<Vec<_>>(), [&first, &third]);

    assert!(shell.set_card_content_present(&second, true).is_ok());
    assert!(shell.set_card_content_present(&first, false).is_ok());

    assert_eq!(shell.visible_cards().collect::<Vec<_>>(), [&third, &second]);
}

#[test]
fn removed_cards_keep_content_and_restore_at_a_requested_placement() {
    let mut shell = Shell::new();
    let first = card("provider.first");
    let middle = card("provider.middle");
    let last = card("provider.last");
    assert!(shell.register_card(first.clone(), 0, true).is_ok());
    assert!(shell.register_card(middle.clone(), 1, true).is_ok());
    assert!(shell.register_card(last.clone(), 2, true).is_ok());

    assert!(shell.remove_card(&middle).is_ok());
    assert_eq!(shell.visible_cards().collect::<Vec<_>>(), [&first, &last]);
    assert!(shell.set_card_content_present(&middle, false).is_ok());
    assert!(shell.restore_card(&middle, 1).is_ok());
    assert_eq!(shell.visible_cards().collect::<Vec<_>>(), [&first, &last]);
    assert!(shell.set_card_content_present(&middle, true).is_ok());

    assert_eq!(
        shell.visible_cards().collect::<Vec<_>>(),
        [&first, &middle, &last]
    );
}

#[test]
fn duplicate_and_unknown_identities_are_rejected_without_changes() {
    let mut shell = Shell::new();
    let registered = card("provider.registered");
    let unknown = card("provider.unknown");
    assert!(shell.register_card(registered.clone(), 0, true).is_ok());
    let before = shell.clone();

    assert_eq!(
        shell.register_card(registered.clone(), 0, false),
        Err(CardError::DuplicateCard(registered.clone()))
    );
    assert_eq!(
        shell.set_card_content_present(&unknown, true),
        Err(CardError::UnknownCard(unknown.clone()))
    );
    assert_eq!(
        shell.remove_card(&unknown),
        Err(CardError::UnknownCard(unknown.clone()))
    );
    assert_eq!(
        shell.restore_card(&unknown, 0),
        Err(CardError::UnknownCard(unknown))
    );
    assert_eq!(shell, before);
}

#[test]
fn invalid_placements_are_rejected_without_changes() {
    let mut shell = Shell::new();
    let first = card("provider.first");
    let second = card("provider.second");
    assert!(shell.register_card(first.clone(), 0, true).is_ok());
    assert!(shell.register_card(second.clone(), 1, true).is_ok());
    assert!(shell.remove_card(&second).is_ok());
    let before = shell.clone();

    assert_eq!(
        shell.register_card(card("provider.invalid"), 2, true),
        Err(CardError::InvalidPlacement {
            placement: 2,
            placement_count: 1,
        })
    );
    assert_eq!(
        shell.restore_card(&second, 2),
        Err(CardError::InvalidPlacement {
            placement: 2,
            placement_count: 1,
        })
    );
    assert_eq!(shell, before);
}

#[test]
fn invalid_removal_transitions_are_typed_errors() {
    let mut shell = Shell::new();
    let id = card("provider.card");
    assert!(shell.register_card(id.clone(), 0, true).is_ok());

    assert_eq!(
        shell.restore_card(&id, 0),
        Err(CardError::CardNotRemoved(id.clone()))
    );
    assert!(shell.remove_card(&id).is_ok());
    assert_eq!(
        shell.remove_card(&id),
        Err(CardError::CardAlreadyRemoved(id.clone()))
    );
    assert_eq!(
        shell.register_card(id.clone(), 0, true),
        Err(CardError::DuplicateCard(id))
    );
}

#[test]
fn filtered_names_keep_their_order_and_leave_out_the_others() -> Result<(), CardError> {
    let all = names(&["player", "timer", "weather"])?;

    let kept = all.filtered(|name| name.as_str() != "timer");

    assert_eq!(kept, names(&["player", "weather"])?);
    Ok(())
}
