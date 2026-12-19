// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#[cfg(test)]
mod tests;

use std::num::TryFromIntError;

const INTEGER: u8 = 0x02;
const BIT_STRING: u8 = 0x03;
const OCTET_STRING: u8 = 0x04;
const OBJECT_IDENTIFIER: u8 = 0x06;
const UTF8_STRING: u8 = 0x0c;
const UTC_TIME: u8 = 0x17;
const GENERALIZED_TIME: u8 = 0x18;
const SEQUENCE: u8 = 0x30;
const SET: u8 = 0x31;
const CONTEXT_SPECIFIC_PRIMITIVE: u8 = 0x80;
const CONTEXT_SPECIFIC_CONSTRUCTED: u8 = 0xa0;
const LONG_FORM_LENGTH: u8 = 0x80;
const BASE128_CONTINUATION: u8 = 0x80;
const BASE128_GROUP: u32 = 0x7f;
const INTEGER_SIGN_BIT: u8 = 0x80;
const NO_UNUSED_BITS: u8 = 0;

pub(crate) struct ObjectIdentifier {
    arcs: &'static [u32],
}

impl ObjectIdentifier {
    pub(crate) const fn new(arcs: &'static [u32]) -> Self {
        assert!(
            arcs.len() >= 2,
            "an object identifier has at least two arcs"
        );
        assert!(
            (arcs[0] < 2 && arcs[1] < 40) || (arcs[0] == 2 && arcs[1] <= u32::MAX - 80),
            "the first two arcs do not form an X.690 subidentifier"
        );
        Self { arcs }
    }

    fn content(&self) -> Result<Vec<u8>, TryFromIntError> {
        let mut content = Vec::new();
        write_base128(40 * self.arcs[0] + self.arcs[1], &mut content)?;
        for arc in &self.arcs[2..] {
            write_base128(*arc, &mut content)?;
        }
        Ok(content)
    }
}

pub(crate) struct ContextTag {
    number: u8,
}

impl ContextTag {
    pub(crate) const fn new(number: u8) -> Self {
        assert!(
            number <= 30,
            "tag numbers above 30 need the high-tag-number form"
        );
        Self { number }
    }
}

pub(crate) struct Ia5String {
    text: &'static str,
}

impl Ia5String {
    pub(crate) const fn new(text: &'static str) -> Self {
        assert!(text.is_ascii(), "IA5String holds only ASCII characters");
        Self { text }
    }
}

pub(crate) struct CalendarDate {
    year: u16,
    month: u8,
    day: u8,
}

impl CalendarDate {
    pub(crate) const fn new(year: u16, month: u8, day: u8) -> Self {
        assert!(year <= 9999, "time strings hold four-digit years");
        assert!(month >= 1 && month <= 12, "a month is 1 to 12");
        assert!(day >= 1 && day <= 31, "a day is 1 to 31");
        Self { year, month, day }
    }

    pub(crate) const fn year(&self) -> u16 {
        self.year
    }

    fn utc_time(&self) -> String {
        format!(
            "{:02}{:02}{:02}000000Z",
            self.year % 100,
            self.month,
            self.day
        )
    }

    fn generalized_time(&self) -> String {
        format!("{:04}{:02}{:02}000000Z", self.year, self.month, self.day)
    }
}

pub(crate) enum Der<'a> {
    Sequence(Vec<Der<'a>>),
    SetOf(Vec<Der<'a>>),
    UnsignedInteger(&'a [u8]),
    ObjectIdentifier(&'a ObjectIdentifier),
    Utf8String(&'a str),
    BitString(&'a [u8]),
    OctetStringOf(Box<Der<'a>>),
    UtcTime(&'a CalendarDate),
    GeneralizedTime(&'a CalendarDate),
    Explicit(&'a ContextTag, Box<Der<'a>>),
    ImplicitIa5String(&'a ContextTag, &'a Ia5String),
    Encoded(&'a [u8]),
}

impl Der<'_> {
    pub(crate) fn encode(&self) -> Result<Vec<u8>, TryFromIntError> {
        let mut encoded = Vec::new();
        self.write(&mut encoded)?;
        Ok(encoded)
    }

    fn write(&self, output: &mut Vec<u8>) -> Result<(), TryFromIntError> {
        let (tag, content) = match self {
            Self::Encoded(encoded) => {
                output.extend_from_slice(encoded);
                return Ok(());
            }
            Self::Sequence(elements) => (SEQUENCE, concatenate(elements)?),
            Self::SetOf(elements) => (SET, concatenate_sorted(elements)?),
            Self::UnsignedInteger(magnitude) => (INTEGER, unsigned_integer_content(magnitude)),
            Self::ObjectIdentifier(identifier) => (OBJECT_IDENTIFIER, identifier.content()?),
            Self::Utf8String(text) => (UTF8_STRING, text.as_bytes().to_vec()),
            Self::BitString(bits) => (BIT_STRING, [&[NO_UNUSED_BITS], *bits].concat()),
            Self::OctetStringOf(inner) => (OCTET_STRING, inner.encode()?),
            Self::UtcTime(date) => (UTC_TIME, date.utc_time().into_bytes()),
            Self::GeneralizedTime(date) => (GENERALIZED_TIME, date.generalized_time().into_bytes()),
            Self::Explicit(tag, inner) => {
                (CONTEXT_SPECIFIC_CONSTRUCTED | tag.number, inner.encode()?)
            }
            Self::ImplicitIa5String(tag, text) => (
                CONTEXT_SPECIFIC_PRIMITIVE | tag.number,
                text.text.as_bytes().to_vec(),
            ),
        };
        output.push(tag);
        write_length(content.len(), output)?;
        output.extend_from_slice(&content);
        Ok(())
    }
}

fn concatenate(elements: &[Der<'_>]) -> Result<Vec<u8>, TryFromIntError> {
    let mut content = Vec::new();
    for element in elements {
        element.write(&mut content)?;
    }
    Ok(content)
}

fn concatenate_sorted(elements: &[Der<'_>]) -> Result<Vec<u8>, TryFromIntError> {
    let mut encoded = elements
        .iter()
        .map(Der::encode)
        .collect::<Result<Vec<_>, _>>()?;
    encoded.sort();
    Ok(encoded.concat())
}

fn unsigned_integer_content(magnitude: &[u8]) -> Vec<u8> {
    let significant = &magnitude[magnitude.iter().take_while(|octet| **octet == 0).count()..];
    match significant.first() {
        None => vec![0],
        Some(first) if first & INTEGER_SIGN_BIT != 0 => [&[0], significant].concat(),
        Some(_) => significant.to_vec(),
    }
}

fn write_length(length: usize, output: &mut Vec<u8>) -> Result<(), TryFromIntError> {
    if let Ok(short) = u8::try_from(length)
        && short < LONG_FORM_LENGTH
    {
        output.push(short);
        return Ok(());
    }
    let octets = length.to_be_bytes();
    let significant = &octets[octets.iter().take_while(|octet| **octet == 0).count()..];
    output.push(LONG_FORM_LENGTH | u8::try_from(significant.len())?);
    output.extend_from_slice(significant);
    Ok(())
}

fn write_base128(value: u32, output: &mut Vec<u8>) -> Result<(), TryFromIntError> {
    let mut leading = true;
    for shift in [28, 21, 14, 7] {
        let group = u8::try_from((value >> shift) & BASE128_GROUP)?;
        leading &= group == 0;
        if !leading {
            output.push(BASE128_CONTINUATION | group);
        }
    }
    output.push(u8::try_from(value & BASE128_GROUP)?);
    Ok(())
}
