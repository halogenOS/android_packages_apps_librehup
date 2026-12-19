// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;

#[cfg(test)]
mod tests;

const ROOT_ELEMENT: &str = "librehup-app";
const IN_ROOT: i32 = 2;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum AppPart {
    Home,
    App,
    Card,
}

impl AppPart {
    const ALL: [Self; 3] = [Self::Home, Self::App, Self::Card];

    const fn element(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::App => "app",
            Self::Card => "card",
        }
    }

    pub(crate) const fn window_kind(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::App => "full-screen",
            Self::Card => "card",
        }
    }

    fn declared_by(element: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|part| part.element() == element)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DeclaredParts(BTreeSet<AppPart>);

impl DeclaredParts {
    #[must_use]
    pub fn declares(&self, part: AppPart) -> bool {
        self.0.contains(&part)
    }
}

impl FromIterator<AppPart> for DeclaredParts {
    fn from_iter<I: IntoIterator<Item = AppPart>>(parts: I) -> Self {
        Self(parts.into_iter().collect())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StartTag {
    pub name: String,
    pub depth: i32,
}

/// # Errors
/// Returns the first error in `tags`.
pub fn read_declared_parts<E>(
    tags: impl IntoIterator<Item = Result<StartTag, E>>,
) -> Result<DeclaredParts, E> {
    let mut tags = tags.into_iter();
    match tags.next().transpose()? {
        Some(root) if root.name == ROOT_ELEMENT => {}
        _ => return Ok(DeclaredParts::default()),
    }
    let mut declared = BTreeSet::new();
    for tag in tags {
        let tag = tag?;
        if tag.depth == IN_ROOT
            && let Some(part) = AppPart::declared_by(&tag.name)
        {
            let _declared_twice_counts_once = declared.insert(part);
        }
    }
    Ok(DeclaredParts(declared))
}
