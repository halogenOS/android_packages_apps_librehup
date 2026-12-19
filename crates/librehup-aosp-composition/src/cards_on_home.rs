// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;

use lavashell_core::prelude::State;
use librehup_settings_core::CardsOnHome;
use librehup_shell_model::{CardId, CardName, ProviderId};
use librehup_vehicle_apps::CardsOnHomeChoice;

use crate::file_keeper::{Kept, Saver};
use crate::private_file::PrivateFile;
#[cfg(target_os = "android")]
use crate::storage::StorageError;

pub(crate) struct CardsOnHomeFile(PrivateFile);

pub(crate) struct LoadedCardsOnHome {
    pub(crate) cards: CardsOnHome,
    pub(crate) failure: Option<CardsOnHomeFailure>,
    pub(crate) saver: CardsOnHomeSaver,
}

impl CardsOnHomeFile {
    #[cfg(target_os = "android")]
    pub(crate) fn locate() -> Result<Self, StorageError> {
        PrivateFile::named("cards-on-home").map(Self)
    }

    pub(crate) fn load(self) -> LoadedCardsOnHome {
        let read = (self.0.read().map_err(CardsOnHomeFailure::Read)).and_then(|stored| {
            stored
                .as_deref()
                .map_or_else(|| Ok(CardsOnHome::default()), from_stored)
        });
        let unread = read.is_err();
        let (cards, failure) = match read {
            Ok(cards) => (cards, None),
            Err(failure) => (CardsOnHome::default(), Some(failure)),
        };
        LoadedCardsOnHome {
            cards,
            failure,
            saver: CardsOnHomeSaver {
                file: self.0,
                unread,
            },
        }
    }
}

pub(crate) fn cards_on_home_choice<'a>(
    kept: Kept<CardsOnHome>,
    offered: impl IntoIterator<Item = &'a CardId>,
) -> CardsOnHomeChoice {
    let offered: BTreeSet<CardId> = offered.into_iter().cloned().collect();
    let still_offered = move |cards: &CardsOnHome| -> CardsOnHome {
        (cards.iter())
            .filter(|card| offered.contains(card))
            .cloned()
            .collect()
    };
    let chosen = State::new(still_offered(&kept.current()));
    let shown = chosen.clone();
    CardsOnHomeChoice::new(chosen, move |card| {
        let toggled = kept.current().toggled(card);
        kept.keep(&toggled);
        shown.set(still_offered(&toggled));
    })
}

pub(crate) struct CardsOnHomeSaver {
    file: PrivateFile,
    unread: bool,
}

impl Saver for CardsOnHomeSaver {
    type Value = CardsOnHome;
    type Failure = CardsOnHomeFailure;

    fn save(&mut self, cards: &CardsOnHome) -> Result<(), CardsOnHomeFailure> {
        if self.unread {
            return Err(CardsOnHomeFailure::SaveRefused);
        }
        (self.file.replace(&to_stored(cards))).map_err(CardsOnHomeFailure::Write)
    }

    fn stopped() -> CardsOnHomeFailure {
        CardsOnHomeFailure::SavingStopped
    }
}

fn to_stored(chosen: &CardsOnHome) -> String {
    let lines: Vec<&str> = (chosen.iter())
        .flat_map(|card| [card.provider().as_str(), card.name().as_str()])
        .collect();
    lines.join("\n")
}

fn from_stored(text: &str) -> Result<CardsOnHome, CardsOnHomeFailure> {
    let lines: Vec<&str> = text.lines().collect();
    let (pairs, []) = lines.as_chunks::<2>() else {
        return Err(CardsOnHomeFailure::Malformed);
    };
    Ok((pairs.iter())
        .map(|[provider, name]| CardId::new(ProviderId::new(*provider), CardName::new(*name)))
        .collect())
}

#[derive(Debug)]
pub enum CardsOnHomeFailure {
    Read(io::Error),
    Malformed,
    Write(io::Error),
    SaveRefused,
    SavingStopped,
}

impl Display for CardsOnHomeFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Read(_) => "cannot read the file containing the cards on home",
            Self::Malformed => "the file containing the cards on home ends in the middle of a card",
            Self::Write(_) => "saving the cards on home to the file failed",
            Self::SaveRefused => {
                "cannot save the cards on home without replacing the file containing them that \
                 could not be read"
            }
            Self::SavingStopped => "saving the cards on home stopped",
        })
    }
}

impl StdError for CardsOnHomeFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Read(error) | Self::Write(error) => Some(error),
            Self::Malformed | Self::SaveRefused | Self::SavingStopped => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::sync::mpsc::Receiver;

    use librehup_shell_model::{CardId, CardName, ProviderId};
    use librehup_vehicle_apps::CardsOnHomeChoice;

    use super::{
        CardsOnHomeFailure, CardsOnHomeFile, CardsOnHomeSaver, LoadedCardsOnHome,
        cards_on_home_choice,
    };
    use crate::file_keeper::FileKeeper;
    use crate::file_keeper::tests::reported;
    use crate::private_file::PrivateFile;
    use crate::private_file::tests::scratch_directory;

    fn card(provider: &str, name: &str) -> CardId {
        CardId::new(ProviderId::new(provider), CardName::new(name))
    }

    struct Session {
        keeper: FileKeeper<CardsOnHomeSaver>,
        choice: CardsOnHomeChoice,
        load_failure: Option<CardsOnHomeFailure>,
        save_failures: Receiver<CardsOnHomeFailure>,
    }

    impl Session {
        fn ended(self) -> Vec<CardsOnHomeFailure> {
            drop(self.keeper);
            self.save_failures.iter().collect()
        }
    }

    fn session_in(path: &Path, offered: &[CardId]) -> Session {
        let LoadedCardsOnHome {
            cards,
            failure,
            saver,
        } = CardsOnHomeFile(PrivateFile::at(path.to_owned())).load();
        let (report, save_failures) = reported();
        let keeper = FileKeeper::start("cards-on-home", cards, saver, report)
            .unwrap_or_else(|error| panic!("{error}"));
        let choice = cards_on_home_choice(keeper.kept(), offered);
        Session {
            keeper,
            choice,
            load_failure: failure,
            save_failures,
        }
    }

    fn file_bytes(path: &Path) -> Vec<u8> {
        fs::read(path).unwrap_or_else(|error| panic!("{error}"))
    }

    #[test]
    fn a_switch_is_saved_and_loaded_by_the_next_choice() {
        let (weather, vitals) = (
            card("org.example.weather", "now"),
            card("app:vitals", "vitals"),
        );
        let offered = [weather.clone(), vitals.clone()];
        let path = scratch_directory("cards-on-home-saved").join("file");
        let first = session_in(&path, &offered);
        assert!(!first.choice.shows(&weather) && !first.choice.shows(&vitals));

        first.choice.switch(weather.clone()).toggle();
        first.choice.switch(vitals.clone()).toggle();
        first.choice.switch(vitals.clone()).toggle();
        let shown = first.choice.clone();
        assert!(first.ended().is_empty());

        let next = session_in(&path, &offered);
        for choice in [&shown, &next.choice] {
            assert!(choice.shows(&weather) && !choice.shows(&vitals));
        }
        assert!(next.load_failure.is_none());
    }

    #[test]
    fn a_card_no_longer_offered_is_left_out_and_kept_in_the_file_by_the_next_save() {
        let (gone, kept) = (
            card("org.example.gone", "old"),
            card("org.example.kept", "now"),
        );
        let path = scratch_directory("cards-on-home-unoffered").join("file");
        let stored = "org.example.gone\nold\norg.example.kept\nnow";
        PrivateFile::at(path.clone())
            .replace(stored)
            .unwrap_or_else(|error| panic!("{error}"));
        let first = session_in(&path, std::slice::from_ref(&kept));
        assert!(first.choice.shows(&kept) && !first.choice.shows(&gone));

        first.choice.switch(kept.clone()).toggle();
        first.choice.switch(kept.clone()).toggle();
        assert!(first.ended().is_empty());

        let next = session_in(&path, &[gone.clone(), kept.clone()]);
        assert!(next.choice.shows(&kept) && next.choice.shows(&gone));
    }

    #[test]
    fn an_unreadable_file_is_reported_and_never_replaced_by_a_switch() {
        let weather = card("org.example.weather", "now");
        let path = scratch_directory("cards-on-home-unreadable").join("file");
        let unreadable = [0xff, 0xfe, 0x00];
        fs::write(&path, unreadable).unwrap_or_else(|error| panic!("{error}"));
        let session = session_in(&path, std::slice::from_ref(&weather));
        assert!(matches!(
            session.load_failure,
            Some(CardsOnHomeFailure::Read(_))
        ));

        session.choice.switch(weather.clone()).toggle();
        assert!(session.choice.shows(&weather));

        let failures = session.ended();
        assert!(
            matches!(failures.as_slice(), [CardsOnHomeFailure::SaveRefused]),
            "{failures:?}"
        );
        assert_eq!(file_bytes(&path), unreadable);
    }

    #[test]
    fn a_file_that_ends_in_the_middle_of_a_card_is_reported_and_never_replaced_by_a_switch() {
        let weather = card("org.example.weather", "now");
        let path = scratch_directory("cards-on-home-malformed").join("file");
        let stored = "org.example.weather\nnow\norg.example.half";
        PrivateFile::at(path.clone())
            .replace(stored)
            .unwrap_or_else(|error| panic!("{error}"));
        let session = session_in(&path, std::slice::from_ref(&weather));
        assert!(matches!(
            session.load_failure,
            Some(CardsOnHomeFailure::Malformed)
        ));
        assert!(!session.choice.shows(&weather));

        session.choice.switch(weather.clone()).toggle();

        let failures = session.ended();
        assert!(
            matches!(failures.as_slice(), [CardsOnHomeFailure::SaveRefused]),
            "{failures:?}"
        );
        assert_eq!(file_bytes(&path), stored.as_bytes());
    }

    #[test]
    fn a_switch_that_cannot_be_saved_is_reported_and_still_holds_for_the_running_screen() {
        let weather = card("org.example.weather", "now");
        let path = (scratch_directory("cards-on-home-unwritable"))
            .join("missing")
            .join("file");
        let session = session_in(&path, std::slice::from_ref(&weather));

        session.choice.switch(weather.clone()).toggle();

        assert!(session.choice.shows(&weather));
        let failures = session.ended();
        assert!(
            matches!(failures.as_slice(), [CardsOnHomeFailure::Write(_)]),
            "{failures:?}"
        );
    }
}
