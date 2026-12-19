// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{self, Display, Formatter};

use crate::byte_reader::{ByteReader, EndOfData};

const MAGIC: [u8; 4] = [0xCA, 0xFE, 0xBA, 0xBE];
const CONSTANT_VALUE_ATTRIBUTE: &[u8] = b"ConstantValue";
const ACC_PUBLIC: u16 = 0x0001;
const ACC_STATIC: u16 = 0x0008;
const ACC_FINAL: u16 = 0x0010;
const PUBLIC_STATIC_FINAL: u16 = ACC_PUBLIC | ACC_STATIC | ACC_FINAL;

mod tag {
    pub(super) const UTF8: u8 = 1;
    pub(super) const INTEGER: u8 = 3;
    pub(super) const FLOAT: u8 = 4;
    pub(super) const LONG: u8 = 5;
    pub(super) const DOUBLE: u8 = 6;
    pub(super) const CLASS: u8 = 7;
    pub(super) const STRING: u8 = 8;
    pub(super) const FIELD_REFERENCE: u8 = 9;
    pub(super) const METHOD_REFERENCE: u8 = 10;
    pub(super) const INTERFACE_METHOD_REFERENCE: u8 = 11;
    pub(super) const NAME_AND_TYPE: u8 = 12;
    pub(super) const METHOD_HANDLE: u8 = 15;
    pub(super) const METHOD_TYPE: u8 = 16;
    pub(super) const DYNAMIC: u8 = 17;
    pub(super) const INVOKE_DYNAMIC: u8 = 18;
    pub(super) const MODULE: u8 = 19;
    pub(super) const PACKAGE: u8 = 20;
}

#[derive(Clone, Copy, Debug)]
pub enum JavaType {
    Byte,
    Int,
    Long,
    String,
}

impl JavaType {
    const fn descriptor(self) -> &'static [u8] {
        match self {
            Self::Byte => b"B",
            Self::Int => b"I",
            Self::Long => b"J",
            Self::String => b"Ljava/lang/String;",
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum JavaValue<'a> {
    Integer(i32),
    Long(i64),
    String(&'a [u8]),
}

#[derive(Clone, Copy)]
enum PoolEntry<'a> {
    Utf8(&'a [u8]),
    Integer(i32),
    Long(i64),
    String(u16),
    Unread,
}

struct Field<'a> {
    access: u16,
    name: &'a [u8],
    descriptor: &'a [u8],
    constant_value: Option<u16>,
}

pub(crate) struct ClassFile<'a> {
    pool: Vec<PoolEntry<'a>>,
    fields: Vec<Field<'a>>,
}

impl<'a> ClassFile<'a> {
    pub(crate) fn parse(bytes: &'a [u8]) -> Result<Self, ClassFileError> {
        let mut reader = ByteReader::new(bytes);
        if reader.array()? != MAGIC {
            return Err(ClassFileError::Magic);
        }
        let _minor_and_major_version = reader.u32_be()?;
        let pool = read_pool(&mut reader)?;
        let _access_flags = reader.u16_be()?;
        let _this_class = reader.u16_be()?;
        let _super_class = reader.u16_be()?;
        let interface_count = reader.u16_be()?;
        for _ in 0..interface_count {
            let _interface = reader.u16_be()?;
        }
        let field_count = reader.u16_be()?;
        let fields = (0..field_count)
            .map(|_| read_field(&mut reader, &pool))
            .collect::<Result<_, _>>()?;
        Ok(Self { pool, fields })
    }

    pub(crate) fn constant(
        &self,
        name: &str,
        java_type: JavaType,
    ) -> Result<JavaValue<'a>, FieldError> {
        let mut named = self
            .fields
            .iter()
            .filter(|field| field.name == name.as_bytes());
        let field = match (named.next(), named.next()) {
            (Some(field), None) => field,
            (None, _) => return Err(FieldError::Missing),
            (Some(_), Some(_)) => return Err(FieldError::Ambiguous),
        };
        if field.access & PUBLIC_STATIC_FINAL != PUBLIC_STATIC_FINAL {
            return Err(FieldError::NotPublicStaticFinal);
        }
        if field.descriptor != java_type.descriptor() {
            return Err(FieldError::Descriptor {
                found: String::from_utf8_lossy(field.descriptor).into_owned(),
                expected: java_type,
            });
        }
        let index = field.constant_value.ok_or(FieldError::NoConstantValue)?;
        match (java_type, self.entry(index)) {
            (JavaType::Byte | JavaType::Int, Some(PoolEntry::Integer(value))) => {
                Ok(JavaValue::Integer(value))
            }
            (JavaType::Long, Some(PoolEntry::Long(value))) => Ok(JavaValue::Long(value)),
            (JavaType::String, Some(PoolEntry::String(text))) => match self.entry(text) {
                Some(PoolEntry::Utf8(text)) => Ok(JavaValue::String(text)),
                _ => Err(FieldError::ConstantKind),
            },
            _ => Err(FieldError::ConstantKind),
        }
    }

    fn entry(&self, index: u16) -> Option<PoolEntry<'a>> {
        self.pool.get(usize::from(index)).copied()
    }
}

fn read_pool<'a>(reader: &mut ByteReader<'a>) -> Result<Vec<PoolEntry<'a>>, ClassFileError> {
    let count = usize::from(reader.u16_be()?);
    let mut pool = vec![PoolEntry::Unread];
    while pool.len() < count {
        let tag = reader.u8()?;
        let entry = match tag {
            tag::UTF8 => {
                let length = reader.u16_be()?;
                PoolEntry::Utf8(reader.take(length.into())?)
            }
            tag::INTEGER => PoolEntry::Integer(i32::from_be_bytes(reader.array()?)),
            tag::LONG => PoolEntry::Long(i64::from_be_bytes(reader.array()?)),
            tag::STRING => PoolEntry::String(reader.u16_be()?),
            tag::DOUBLE => reader.skip(8).map(|()| PoolEntry::Unread)?,
            tag::FLOAT
            | tag::FIELD_REFERENCE
            | tag::METHOD_REFERENCE
            | tag::INTERFACE_METHOD_REFERENCE
            | tag::NAME_AND_TYPE
            | tag::DYNAMIC
            | tag::INVOKE_DYNAMIC => reader.skip(4).map(|()| PoolEntry::Unread)?,
            tag::METHOD_HANDLE => reader.skip(3).map(|()| PoolEntry::Unread)?,
            tag::CLASS | tag::METHOD_TYPE | tag::MODULE | tag::PACKAGE => {
                reader.skip(2).map(|()| PoolEntry::Unread)?
            }
            unknown => return Err(ClassFileError::ConstantTag(unknown)),
        };
        pool.push(entry);
        if matches!(tag, tag::LONG | tag::DOUBLE) {
            pool.push(PoolEntry::Unread);
        }
    }
    Ok(pool)
}

fn read_field<'a>(
    reader: &mut ByteReader<'a>,
    pool: &[PoolEntry<'a>],
) -> Result<Field<'a>, ClassFileError> {
    let access = reader.u16_be()?;
    let name = utf8(pool, reader.u16_be()?)?;
    let descriptor = utf8(pool, reader.u16_be()?)?;
    let attribute_count = reader.u16_be()?;
    let mut constant_value = None;
    for _ in 0..attribute_count {
        let attribute = utf8(pool, reader.u16_be()?)?;
        let length = usize::try_from(reader.u32_be()?).map_err(|_| ClassFileError::Truncated)?;
        let mut contents = ByteReader::new(reader.take(length)?);
        if attribute == CONSTANT_VALUE_ATTRIBUTE {
            constant_value = Some(contents.u16_be()?);
        }
    }
    Ok(Field {
        access,
        name,
        descriptor,
        constant_value,
    })
}

fn utf8<'a>(pool: &[PoolEntry<'a>], index: u16) -> Result<&'a [u8], ClassFileError> {
    match pool.get(usize::from(index)) {
        Some(PoolEntry::Utf8(text)) => Ok(text),
        _ => Err(ClassFileError::ConstantIndex(index)),
    }
}

#[derive(Debug)]
pub enum ClassFileError {
    Truncated,
    Magic,
    ConstantTag(u8),
    ConstantIndex(u16),
}

impl From<EndOfData> for ClassFileError {
    fn from(EndOfData: EndOfData) -> Self {
        Self::Truncated
    }
}

impl Display for ClassFileError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => formatter.write_str("the class file ends early"),
            Self::Magic => formatter.write_str("the entry is not a class file"),
            Self::ConstantTag(tag) => {
                write!(formatter, "the constant pool holds the unknown tag {tag}")
            }
            Self::ConstantIndex(index) => write!(
                formatter,
                "the class refers to constant pool entry {index} for the name or descriptor of a \
                 field or the name of an attribute, and that entry is not text; rebuild the jar"
            ),
        }
    }
}

impl StdError for ClassFileError {}

#[derive(Debug)]
pub enum FieldError {
    Missing,
    Ambiguous,
    NotPublicStaticFinal,
    Descriptor { found: String, expected: JavaType },
    NoConstantValue,
    ConstantKind,
}

impl Display for FieldError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => formatter.write_str(
                "the class has no field of this name; correct the field in the definition",
            ),
            Self::Ambiguous => formatter.write_str(
                "the class has more than one field of this name, which javac never writes; \
                 rebuild the jar with javac",
            ),
            Self::NotPublicStaticFinal => formatter.write_str(
                "the field is not public static final; name a public static final field with a \
                 constant initializer, or remove the line",
            ),
            Self::Descriptor { found, expected } => write!(
                formatter,
                "the field has the type descriptor {found}, and the Rust type in the definition takes the type descriptor {}; \
                 correct the type in the definition",
                String::from_utf8_lossy(expected.descriptor())
            ),
            Self::NoConstantValue => formatter.write_str(
                "the field has no constant value; name a public static final field with a \
                 constant initializer, or remove the line",
            ),
            Self::ConstantKind => formatter.write_str(
                "the constant value of the field does not hold a value of its type, so the class \
                 file is malformed; rebuild the jar",
            ),
        }
    }
}

impl StdError for FieldError {}
