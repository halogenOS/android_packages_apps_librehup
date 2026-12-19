// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::iter::successors;

#[derive(Clone, Copy, Debug)]
pub struct CauseChain<'a>(pub &'a dyn Error);

impl Display for CauseChain<'_> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(self.0, formatter)?;
        successors(self.0.source(), |&cause| cause.source())
            .try_for_each(|cause| write!(formatter, ": {cause}"))
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::fmt::{self, Display, Formatter};

    use super::CauseChain;

    #[derive(Debug)]
    struct Failure {
        text: &'static str,
        cause: Option<Box<Failure>>,
    }

    impl Failure {
        fn caused_by(text: &'static str, cause: Option<Self>) -> Self {
            Self {
                text,
                cause: cause.map(Box::new),
            }
        }
    }

    impl Display for Failure {
        fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
            formatter.write_str(self.text)
        }
    }

    impl Error for Failure {
        fn source(&self) -> Option<&(dyn Error + 'static)> {
            Some(self.cause.as_deref()?)
        }
    }

    #[test]
    fn an_error_without_a_cause_shows_only_its_own_text() {
        let failure = Failure::caused_by("root", None);
        assert_eq!(CauseChain(&failure).to_string(), failure.to_string());
    }

    #[test]
    fn each_cause_follows_the_error_it_caused_once() {
        let root = || Failure::caused_by("root", None);
        let middle = || Failure::caused_by("middle", Some(root()));
        let top = Failure::caused_by("top", Some(middle()));
        assert_eq!(
            CauseChain(&top).to_string(),
            format!("{top}: {}: {}", middle(), root())
        );
    }
}
