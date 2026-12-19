// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_language::Language;

use crate::catalog::{Catalog, CatalogError};
use crate::name::upper_camel_case;
use crate::rust_names::{RustNameClash, RustNameSource, check_rust_names};
use crate::template::{Part, TemplateError, read_template};
use crate::yaml::{YamlError, YamlProblem, read_mapping};

fn values_of(text: &str) -> Result<Vec<(String, String)>, YamlError> {
    Ok(read_mapping(text)?
        .into_iter()
        .map(|entry| (entry.key, entry.value))
        .collect())
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

fn problem_of(text: &str) -> Option<YamlProblem> {
    read_mapping(text).err().map(|error| error.problem)
}

#[test]
fn plain_single_and_double_quoted_values_read_as_their_text() -> Result<(), YamlError> {
    let text = "# SPDX-License-Identifier: GPL-3.0-only\n\
                plain: Not connected\n\
                single: 'It''s off'\n\
                double: \"Tab\\tand \\\"quotes\\\" \\u00e4\" # trailing comment\n\
                \n\
                umlaut: Geräte in der Nähe\n";

    assert_eq!(
        values_of(text)?,
        pairs(&[
            ("plain", "Not connected"),
            ("single", "It's off"),
            ("double", "Tab\tand \"quotes\" ä"),
            ("umlaut", "Geräte in der Nähe"),
        ])
    );
    Ok(())
}

#[test]
fn values_folded_over_indented_lines_join_with_spaces() -> Result<(), YamlError> {
    let text = "plain: Plug in a USB cable\n  or connect wirelessly.\n\
                double: \"The system will ask\n  whether librehup may\\\n  access it.\"\n\
                single:\n  'On the next line'\n\
                paragraphs: \"First\n\n  second\"\n";

    assert_eq!(
        values_of(text)?,
        pairs(&[
            ("plain", "Plug in a USB cable or connect wirelessly."),
            (
                "double",
                "The system will ask whether librehup mayaccess it."
            ),
            ("single", "On the next line"),
            ("paragraphs", "First\nsecond"),
        ])
    );
    Ok(())
}

#[test]
fn indented_comments_around_a_value_stay_out_of_its_text() -> Result<(), YamlError> {
    let text = "plain: Plug in a USB cable\n  # A note for translators\n\
                before: # A note before the words\n  Connect wirelessly\n\
                quoted: \"Not connected\"\n  # A note after the quote\n";

    assert_eq!(
        values_of(text)?,
        pairs(&[
            ("plain", "Plug in a USB cable"),
            ("before", "Connect wirelessly"),
            ("quoted", "Not connected"),
        ])
    );
    Ok(())
}

#[test]
fn words_after_a_comment_that_ends_a_plain_value_fail() {
    for (text, line) in [
        ("plain: Plug in\n  # A note\n  a USB cable\n", "a USB cable"),
        ("plain: Plug in # A note\n  a USB cable\n", "a USB cable"),
    ] {
        assert_eq!(
            problem_of(text),
            Some(YamlProblem::AfterComment(line.to_owned())),
            "{text:?}"
        );
    }
}

#[test]
fn escaped_whitespace_at_the_end_of_a_folded_line_stays_in_the_text() -> Result<(), YamlError> {
    let text = "space: \"Speed\\ \n  in km/h\"\n\
                tab: \"Speed\\t\n  in km/h\"\n\
                plain_space: \"Speed   \n  in km/h\"\n";

    assert_eq!(
        values_of(text)?,
        pairs(&[
            ("space", "Speed  in km/h"),
            ("tab", "Speed\t in km/h"),
            ("plain_space", "Speed in km/h"),
        ])
    );
    Ok(())
}

#[test]
fn values_that_yaml_reads_as_other_than_text_need_quotes() -> Result<(), YamlError> {
    for value in [
        "Off",
        "on",
        "Yes",
        "null",
        "~",
        "12",
        "0.25",
        "{in_use} of {in_view}",
    ] {
        assert!(
            matches!(
                problem_of(&format!("key: {value}\n")),
                Some(YamlProblem::NeedsQuotes(_))
            ),
            "{value}"
        );
    }
    assert_eq!(values_of("on: \"On\"\n")?, pairs(&[("on", "On")]));
    Ok(())
}

#[test]
fn forms_outside_a_flat_mapping_of_text_fail_with_their_line() {
    assert_eq!(
        read_mapping("first: \"A\"\nlist:\n  - item\n")
            .err()
            .map(|error| error.line),
        Some(2)
    );
    for (text, problem) in [
        ("key: |\n  block\n", YamlProblem::BlockScalar('|')),
        ("key:\n", YamlProblem::EmptyValue),
        ("key: \"open\n", YamlProblem::UnclosedQuote),
        (
            "key: \"done\" extra\n",
            YamlProblem::AfterQuote("extra".to_owned()),
        ),
        ("  key: \"indented\"\n", YamlProblem::IndentedOutsideValue),
        ("key \"no colon\"\n", YamlProblem::NotKeyValue),
        ("Key: \"capital\"\n", YamlProblem::Key("Key".to_owned())),
        ("type: \"keyword\"\n", YamlProblem::Key("type".to_owned())),
        ("key: \"tab\"\r\n", YamlProblem::CarriageReturn),
        ("key: \"\\q\"\n", YamlProblem::Escape("q".to_owned())),
        ("plain: a: b\n", YamlProblem::NeedsQuotes("a: b".to_owned())),
    ] {
        assert_eq!(problem_of(text), Some(problem), "{text:?}");
    }
}

#[test]
fn a_template_splits_into_text_and_the_values_it_names() -> Result<(), TemplateError> {
    let template = read_template("{in_use} von {in_view} {{sic}}")?;

    assert_eq!(
        template.parts(),
        [
            Part::Value("in_use".to_owned()),
            Part::Text(" von ".to_owned()),
            Part::Value("in_view".to_owned()),
            Part::Text(" {sic}".to_owned()),
        ]
    );
    assert_eq!(template.values(), ["in_use", "in_view"]);
    assert_eq!(template.plain_text(), None);
    assert_eq!(
        read_template("Gang {number}, {number}")?.values(),
        ["number"]
    );
    assert_eq!(read_template("Off")?.plain_text(), Some("Off".to_owned()));
    Ok(())
}

#[test]
fn a_template_with_a_broken_brace_fails() {
    assert_eq!(
        read_template("{open").err(),
        Some(TemplateError::ValueName("open".to_owned()))
    );
    assert_eq!(
        read_template("{Count}").err(),
        Some(TemplateError::ValueName("Count".to_owned()))
    );
    assert_eq!(
        read_template("a } b").err(),
        Some(TemplateError::LoneClosingBrace)
    );
}

fn catalog(english: &str, german: &str) -> Result<Catalog, CatalogError> {
    Catalog::read([
        (Language::En, english.to_owned()),
        (Language::De, german.to_owned()),
    ])
}

#[test]
fn languages_with_the_same_keys_and_values_make_a_catalog() -> Result<(), CatalogError> {
    let words = catalog(
        "off: \"Off\"\nsatellites: \"{in_use} of {in_view}\"\n",
        "satellites: \"{in_view} sichtbar, {in_use} genutzt\"\noff: \"Aus\"\n",
    )?;

    let languages = words
        .languages()
        .map(|words| words.language)
        .collect::<Vec<_>>();
    assert_eq!(languages, [Language::En, Language::De]);
    let keys = (words.reference().words.iter())
        .map(|(key, _)| key.as_str())
        .collect::<Vec<_>>();
    assert_eq!(keys, ["off", "satellites"]);
    Ok(())
}

#[test]
fn a_key_missing_or_extra_in_a_language_fails() {
    let failure = catalog(
        "title: \"Title\"\nbody: \"Body\"\n",
        "title: \"Titel\"\nfooter: \"Fußzeile\"\n",
    );

    assert!(matches!(
        failure,
        Err(CatalogError::Keys { language: Language::De, ref missing, ref extra })
            if *missing == ["body"] && *extra == ["footer"]
    ));
}

#[test]
fn a_key_given_twice_in_a_language_fails_with_both_lines() {
    let failure = catalog("title: \"A\"\n\ntitle: \"B\"\n", "title: \"C\"\n");

    assert!(matches!(
        failure,
        Err(CatalogError::Duplicate { language: Language::En, ref key, lines: (1, 3) })
            if key == "title"
    ));
}

#[test]
fn words_naming_other_values_than_the_reference_fail() {
    let failure = catalog("gear: \"Gear {number}\"\n", "gear: \"Gang {nummer}\"\n");

    assert!(matches!(
        failure,
        Err(CatalogError::Values { language: Language::De, ref key, .. }) if key == "gear"
    ));
}

#[test]
fn a_catalog_without_the_fallback_language_fails() {
    let failure = Catalog::read([(Language::De, "title: \"Titel\"\n".to_owned())]);

    assert!(matches!(failure, Err(CatalogError::NoWords(Language::En))));
}

#[test]
fn snake_case_names_turn_into_upper_camel_case() {
    assert_eq!(
        upper_camel_case("satellites_in_use_view"),
        "SatellitesInUseView"
    );
    assert_eq!(upper_camel_case("on"), "On");
}

fn rust_name_clash(english: &str) -> Result<Option<RustNameClash>, CatalogError> {
    Ok(check_rust_names(catalog(english, english)?.reference()).err())
}

#[test]
fn values_named_like_the_locals_of_the_generated_code_become_rust_code() -> Result<(), CatalogError>
{
    assert_eq!(
        rust_name_clash("sentence: \"{words} {part} {text} {value} {values}\"\n")?,
        None
    );
    Ok(())
}

#[test]
fn keys_and_values_that_become_the_same_rust_name_fail() -> Result<(), CatalogError> {
    let key = |key: &str| RustNameSource::Key(key.to_owned());
    for (english, name, first, second) in [
        (
            "words: \"{count} words\"\n",
            "WordsPart",
            RustNameSource::Generated,
            key("words"),
        ),
        (
            "gear: \"{number}\"\ngear_part: \"{number}\"\n",
            "GearPart",
            key("gear"),
            key("gear_part"),
        ),
        (
            "size: \"{width} by {height}\"\nsize_values: \"{width}\"\n",
            "SizeValues",
            key("size"),
            key("size_values"),
        ),
        (
            "gear: \"{gear_1} or {gear1}\"\n",
            "Gear1",
            RustNameSource::Value {
                key: "gear".to_owned(),
                value: "gear_1".to_owned(),
            },
            RustNameSource::Value {
                key: "gear".to_owned(),
                value: "gear1".to_owned(),
            },
        ),
    ] {
        assert_eq!(
            rust_name_clash(english)?,
            Some(RustNameClash {
                name: name.to_owned(),
                first,
                second,
            }),
            "{english:?}"
        );
    }
    Ok(())
}
