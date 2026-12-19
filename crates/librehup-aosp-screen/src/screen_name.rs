// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScreenName(&'static str);

impl ScreenName {
    /// # Panics
    /// Panics when `name` is empty or contains a character other than a lowercase ASCII letter,
    /// a digit or a hyphen. Used in a constant, the panic stops the build.
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        assert!(!name.is_empty(), "a screen name is not empty");
        assert!(
            Self::is_valid(name),
            "a screen name contains only lowercase ASCII letters, digits and hyphens"
        );
        Self(name)
    }

    #[must_use]
    pub(crate) const fn is_valid(name: &str) -> bool {
        let bytes = name.as_bytes();
        if bytes.is_empty() {
            return false;
        }
        let mut index = 0;
        while index < bytes.len() {
            let byte = bytes[index];
            if !(byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-') {
                return false;
            }
            index += 1;
        }
        true
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use std::panic::catch_unwind;

    use super::ScreenName;

    #[test]
    fn a_name_of_lowercase_letters_digits_and_hyphens_is_accepted() {
        assert_eq!(
            ScreenName::new("vehicle-screen-2").as_str(),
            "vehicle-screen-2"
        );
    }

    #[test]
    fn a_name_that_could_leave_its_directory_is_refused() {
        for name in [
            "",
            "..",
            "vehicle/screen",
            "Vehicle-Screen",
            "vehicle screen",
        ] {
            assert!(catch_unwind(|| ScreenName::new(name)).is_err(), "{name:?}");
        }
    }
}
