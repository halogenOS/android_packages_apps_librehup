// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;

use rustls::crypto::GetRandomFailed;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct InstallationId(Uuid);

impl InstallationId {
    #[cfg(target_os = "android")]
    pub(crate) fn load(store: &mut impl InstallationStore) -> Result<Self, InstallationError> {
        Self::load_with(store, Self::random)
    }

    fn load_with(
        store: &mut impl InstallationStore,
        random: impl FnOnce() -> Result<Self, GetRandomFailed>,
    ) -> Result<Self, InstallationError> {
        if let Some(saved) = store.read().map_err(InstallationError::Read)? {
            return Uuid::try_parse(&saved)
                .map(Self)
                .map_err(InstallationError::Invalid);
        }
        let id = random().map_err(InstallationError::Random)?;
        store
            .create(&id.to_string())
            .map_err(InstallationError::Create)?;
        Ok(id)
    }

    #[cfg(target_os = "android")]
    fn random() -> Result<Self, GetRandomFailed> {
        let mut bytes = [0_u8; 16];
        rustls::crypto::ring::default_provider()
            .secure_random
            .fill(&mut bytes)?;
        Ok(Self(uuid::Builder::from_random_bytes(bytes).into_uuid()))
    }
}

impl Display for InstallationId {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        Display::fmt(&self.0.hyphenated(), formatter)
    }
}

pub(crate) trait InstallationStore {
    fn read(&mut self) -> io::Result<Option<String>>;
    fn create(&mut self, id: &str) -> io::Result<()>;
}

#[derive(Debug)]
pub enum InstallationError {
    Read(io::Error),
    Invalid(uuid::Error),
    Random(GetRandomFailed),
    Create(io::Error),
}

impl Display for InstallationError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read(_) => formatter.write_str("cannot read the installation identifier"),
            Self::Invalid(_) => {
                formatter.write_str("the saved installation identifier is not a UUID")
            }
            Self::Random(_) => formatter.write_str("cannot generate an installation identifier"),
            Self::Create(_) => formatter.write_str("cannot save the installation identifier"),
        }
    }
}

impl StdError for InstallationError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Read(error) | Self::Create(error) => Some(error),
            Self::Invalid(error) => Some(error),
            Self::Random(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

    use uuid::Uuid;

    use super::{InstallationId, InstallationStore};

    #[derive(Clone, Default)]
    struct FakeStore(Arc<Mutex<BTreeMap<String, String>>>);

    impl FakeStore {
        fn saved(&self) -> Option<String> {
            lock(&self.0).get("installation").cloned()
        }
    }

    impl InstallationStore for FakeStore {
        fn read(&mut self) -> std::io::Result<Option<String>> {
            Ok(self.saved())
        }

        fn create(&mut self, id: &str) -> std::io::Result<()> {
            drop(lock(&self.0).insert("installation".into(), id.into()));
            Ok(())
        }
    }

    fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
        value.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn id(byte: u8) -> InstallationId {
        InstallationId(uuid::Builder::from_random_bytes([byte; 16]).into_uuid())
    }

    #[test]
    fn the_same_store_returns_one_identifier_across_loads() {
        let mut first_store = FakeStore::default();
        let first = InstallationId::load_with(&mut first_store, || Ok(id(0xaa)))
            .unwrap_or_else(|error| panic!("{error}"));
        let mut second_store = first_store.clone();
        let second = InstallationId::load_with(&mut second_store, || Ok(id(0xbb)))
            .unwrap_or_else(|error| panic!("{error}"));

        assert_eq!(first, second);
        assert_eq!(first_store.saved(), Some(first.to_string()));
    }

    #[test]
    fn a_saved_identifier_is_written_as_a_hyphenated_uuid() {
        let mut store = FakeStore::default();
        let created = InstallationId::load_with(&mut store, || Ok(id(0xaa)))
            .unwrap_or_else(|error| panic!("{error}"));

        let saved = store.saved().unwrap_or_default();
        assert_eq!(Uuid::try_parse(&saved).ok(), Some(created.0));
        assert_eq!(saved.len(), uuid::fmt::Hyphenated::LENGTH);
    }

    #[test]
    fn malformed_saved_identifier_is_an_error_instead_of_a_replacement() {
        let mut store = FakeStore::default();
        store
            .create("broken")
            .unwrap_or_else(|error| panic!("{error}"));

        let loaded = InstallationId::load_with(&mut store, || Ok(id(0xaa)));

        assert!(loaded.is_err());
        assert_eq!(store.saved(), Some("broken".into()));
    }
}
