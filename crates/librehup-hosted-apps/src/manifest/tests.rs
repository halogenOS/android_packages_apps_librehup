// SPDX-License-Identifier: GPL-3.0-only
use super::{AppPart, DeclaredParts, StartTag, read_declared_parts};

#[derive(Debug, Eq, PartialEq)]
struct Unreadable;

fn tags(tags: &[(&str, i32)]) -> Vec<Result<StartTag, Unreadable>> {
    (tags.iter())
        .map(|(name, depth)| {
            Ok(StartTag {
                name: (*name).to_owned(),
                depth: *depth,
            })
        })
        .collect()
}

fn parts(parts: &[AppPart]) -> DeclaredParts {
    parts.iter().copied().collect()
}

#[test]
fn home_app_and_card_elements_directly_inside_the_root_element_declare_those_parts() {
    let manifest = tags(&[
        ("librehup-app", 1),
        ("audio", 2),
        ("card", 2),
        ("home", 2),
        ("app", 2),
        ("card", 2),
    ]);

    assert_eq!(
        read_declared_parts(manifest),
        Ok(parts(&[AppPart::Home, AppPart::App, AppPart::Card]))
    );
}

#[test]
fn each_part_is_declared_on_its_own() {
    for part in [AppPart::Home, AppPart::App, AppPart::Card] {
        let element = match part {
            AppPart::Home => "home",
            AppPart::App => "app",
            AppPart::Card => "card",
        };
        let manifest = tags(&[("librehup-app", 1), (element, 2)]);

        let declared = read_declared_parts(manifest);

        assert_eq!(declared, Ok(parts(&[part])), "{element}");
    }
}

#[test]
fn elements_deeper_inside_or_under_another_root_element_declare_nothing() {
    let nested = tags(&[("librehup-app", 1), ("group", 2), ("home", 3), ("card", 3)]);
    let other_root = tags(&[("other-app", 1), ("app", 2)]);

    assert_eq!(read_declared_parts(nested), Ok(DeclaredParts::default()));
    assert_eq!(
        read_declared_parts(other_root),
        Ok(DeclaredParts::default())
    );
    assert_eq!(read_declared_parts(tags(&[])), Ok(DeclaredParts::default()));
}

#[test]
fn a_tag_that_cannot_be_read_is_reported() {
    let mut manifest = tags(&[("librehup-app", 1), ("card", 2)]);
    manifest.push(Err(Unreadable));

    assert_eq!(read_declared_parts(manifest), Err(Unreadable));
}
