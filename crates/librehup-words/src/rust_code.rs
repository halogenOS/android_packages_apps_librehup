// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::fmt::{self, Write};

use librehup_language::Language;

use crate::catalog::{Catalog, LanguageWords};
use crate::name::upper_camel_case;
use crate::template::{Part, Template};

const LANGUAGE: &str = "::librehup_language::Language";
const DISPLAY: &str = "::std::fmt::Display";
pub(crate) const WORDS: &str = "Words";
pub(crate) const PART: &str = "WordsPart";

pub(crate) fn generate(catalog: &Catalog) -> Result<String, fmt::Error> {
    let mut code = String::new();
    let reference = catalog.reference();
    writeln!(code, "#[derive(Debug)]")?;
    writeln!(code, "pub(crate) struct {WORDS} {{")?;
    for (key, template) in &reference.words {
        writeln!(code, "    pub(crate) {key}: {},", field_type(key, template))?;
    }
    writeln!(code, "}}")?;
    let templates = (reference.words.iter())
        .filter(|(_, template)| template.plain_text().is_none())
        .collect::<Vec<_>>();
    if !templates.is_empty() {
        writeln!(code, "#[derive(Clone, Copy, Debug)]")?;
        writeln!(code, "enum {PART}<V> {{")?;
        writeln!(code, "    Text(&'static str),")?;
        writeln!(code, "    Value(V),")?;
        writeln!(code, "}}")?;
    }
    for (key, template) in templates {
        write_template_type(&mut code, key, template)?;
    }
    for language in catalog.languages() {
        write_static(&mut code, language)?;
    }
    writeln!(code, "impl {WORDS} {{")?;
    writeln!(
        code,
        "    pub(crate) const fn of(language: {LANGUAGE}) -> &'static Self {{"
    )?;
    writeln!(code, "        match language {{")?;
    for language in catalog.languages() {
        writeln!(
            code,
            "            {LANGUAGE}::{} => &{},",
            language.language.variant_name(),
            static_name(language.language)
        )?;
    }
    writeln!(code, "        }}")?;
    writeln!(code, "    }}")?;
    writeln!(code, "}}")?;
    Ok(code)
}

fn field_type(key: &str, template: &Template) -> String {
    match template.plain_text() {
        Some(_) => "&'static str".to_owned(),
        None => upper_camel_case(key),
    }
}

pub(crate) fn template_type_names(key: &str, template: &Template) -> Vec<String> {
    let name = upper_camel_case(key);
    let mut names = vec![format!("{name}Part"), name.clone()];
    if template.values().len() > 1 {
        names.push(format!("{name}Values"));
    }
    names
}

fn static_name(language: Language) -> String {
    language.subtag().as_str().to_ascii_uppercase()
}

fn write_template_type(code: &mut String, key: &str, template: &Template) -> fmt::Result {
    let name = upper_camel_case(key);
    let values = template.values();
    writeln!(code, "#[derive(Clone, Copy, Debug)]")?;
    writeln!(
        code,
        "pub(crate) struct {name}(&'static [{PART}<{name}Part>]);"
    )?;
    writeln!(code, "#[derive(Clone, Copy, Debug)]")?;
    writeln!(code, "enum {name}Part {{")?;
    for value in &values {
        writeln!(code, "    {},", upper_camel_case(value))?;
    }
    writeln!(code, "}}")?;
    let single = values.len() == 1;
    let arguments = if single {
        format!("value: impl {DISPLAY}")
    } else {
        writeln!(code, "#[derive(Clone, Copy)]")?;
        writeln!(code, "pub(crate) struct {name}Values<'a> {{")?;
        for value in &values {
            writeln!(code, "    pub(crate) {value}: &'a dyn {DISPLAY},")?;
        }
        writeln!(code, "}}")?;
        format!("values: {name}Values<'_>")
    };
    writeln!(code, "impl {name} {{")?;
    writeln!(
        code,
        "    pub(crate) fn with(self, {arguments}) -> ::std::string::String {{"
    )?;
    writeln!(
        code,
        "        let mut words = ::std::string::String::new();"
    )?;
    writeln!(code, "        for part in self.0 {{")?;
    writeln!(code, "            match part {{")?;
    writeln!(
        code,
        "                {PART}::Text(text) => words.push_str(text),"
    )?;
    for value in &values {
        let given = if single {
            "value".to_owned()
        } else {
            format!("values.{value}")
        };
        writeln!(
            code,
            "                {PART}::Value({name}Part::{}) => words.push_str(&{given}.to_string()),",
            upper_camel_case(value)
        )?;
    }
    writeln!(code, "            }}")?;
    writeln!(code, "        }}")?;
    writeln!(code, "        words")?;
    writeln!(code, "    }}")?;
    writeln!(code, "}}")
}

fn write_static(code: &mut String, language: &LanguageWords) -> fmt::Result {
    writeln!(
        code,
        "static {}: Words = Words {{",
        static_name(language.language)
    )?;
    for (key, template) in &language.words {
        write!(code, "    {key}: ")?;
        if let Some(text) = template.plain_text() {
            writeln!(code, "{text:?},")?;
            continue;
        }
        let name = upper_camel_case(key);
        write!(code, "{name}(&[")?;
        for part in template.parts() {
            match part {
                Part::Text(text) => write!(code, "{PART}::Text({text:?}), ")?,
                Part::Value(value) => write!(
                    code,
                    "{PART}::Value({name}Part::{}), ",
                    upper_camel_case(value)
                )?,
            }
        }
        writeln!(code, "]),")?;
    }
    writeln!(code, "}};")
}
