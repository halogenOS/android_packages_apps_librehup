// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::sync::OnceLock;

#[cfg(test)]
mod tests;

pub struct Observer<T> {
    of: &'static str,
    observer: OnceLock<Box<dyn Fn(T) + Send + Sync>>,
}

impl<T> Observer<T> {
    #[must_use]
    pub const fn new(of: &'static str) -> Self {
        Self {
            of,
            observer: OnceLock::new(),
        }
    }

    /// # Errors
    /// Returns an error when an observer is already registered.
    pub fn register(
        &self,
        observer: impl Fn(T) + Send + Sync + 'static,
    ) -> Result<(), AlreadyRegistered> {
        self.observer
            .set(Box::new(observer))
            .map_err(|_| AlreadyRegistered { of: self.of })
    }

    /// # Errors
    /// Returns an error when no observer is registered.
    pub fn notify(&self, value: T) -> Result<(), NotRegistered> {
        let observer = self.observer.get().ok_or(NotRegistered { of: self.of })?;
        observer(value);
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AlreadyRegistered {
    pub of: &'static str,
}

impl Display for AlreadyRegistered {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "an observer of {} is already registered",
            self.of
        )
    }
}

impl StdError for AlreadyRegistered {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NotRegistered {
    pub of: &'static str,
}

impl Display for NotRegistered {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "no observer of {} is registered", self.of)
    }
}

impl StdError for NotRegistered {}
