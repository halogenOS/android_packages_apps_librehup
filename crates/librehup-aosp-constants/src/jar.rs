// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::error::Error as StdError;
use std::fmt::{self, Display, Formatter};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use miniz_oxide::inflate::{DecompressError, decompress_to_vec_with_limit};

use crate::byte_reader::ByteReader;

const LOCAL_HEADER_SIGNATURE: [u8; 4] = *b"PK\x03\x04";
const CENTRAL_HEADER_SIGNATURE: [u8; 4] = *b"PK\x01\x02";
const END_RECORD_SIGNATURE: [u8; 4] = *b"PK\x05\x06";
const LOCAL_HEADER_LENGTH: u32 = 30;
const END_RECORD_LENGTH: u16 = 22;
const STORED: u16 = 0;
const DEFLATED: u16 = 8;

struct CentralEntry {
    method: u16,
    compressed_size: u32,
    uncompressed_size: u32,
    local_header_offset: u32,
}

struct CentralDirectory {
    entry_count: u16,
    size: u32,
    offset: u32,
}

pub(crate) struct Jar {
    file: File,
    entries: BTreeMap<Vec<u8>, CentralEntry>,
}

impl Jar {
    pub(crate) fn open(path: &Path) -> Result<Self, JarError> {
        let mut file = File::open(path)?;
        let length = file.metadata()?.len();
        let tail_length = length.min(u64::from(END_RECORD_LENGTH) + u64::from(u16::MAX));
        let tail = read_at(&mut file, length - tail_length, tail_length)?;
        let directory = find_end_record(&tail).ok_or(JarError::NoCentralDirectory)?;
        if directory.entry_count == u16::MAX
            || directory.size == u32::MAX
            || directory.offset == u32::MAX
        {
            return Err(JarError::Zip64);
        }
        let headers = read_at(&mut file, directory.offset.into(), directory.size.into())?;
        let mut entries = BTreeMap::new();
        let mut reader = ByteReader::new(&headers);
        for _ in 0..directory.entry_count {
            let (name, entry) =
                read_central_header(&mut reader).ok_or(JarError::MalformedCentralDirectory)?;
            match entries.entry(name) {
                Entry::Vacant(slot) => drop(slot.insert(entry)),
                Entry::Occupied(slot) => {
                    return Err(JarError::DuplicateEntry(
                        String::from_utf8_lossy(slot.key()).into_owned(),
                    ));
                }
            }
        }
        Ok(Self { file, entries })
    }

    pub(crate) fn read(&mut self, name: &str) -> Result<Option<Vec<u8>>, JarError> {
        let Some(entry) = self.entries.get(name.as_bytes()) else {
            return Ok(None);
        };
        let header_offset = u64::from(entry.local_header_offset);
        let header = read_at(&mut self.file, header_offset, LOCAL_HEADER_LENGTH.into())?;
        let data_offset = header_offset
            + read_local_header_length(&header).ok_or(JarError::MalformedLocalHeader)?;
        let data = read_at(&mut self.file, data_offset, entry.compressed_size.into())?;
        let contents = match entry.method {
            STORED => data,
            DEFLATED => {
                let limit = usize::try_from(entry.uncompressed_size)
                    .map_err(|_| JarError::EntryTooLarge(entry.uncompressed_size))?;
                decompress_to_vec_with_limit(&data, limit).map_err(JarError::Inflate)?
            }
            method => return Err(JarError::CompressionMethod(method)),
        };
        if u32::try_from(contents.len()) == Ok(entry.uncompressed_size) {
            Ok(Some(contents))
        } else {
            Err(JarError::Length {
                expected: entry.uncompressed_size,
                found: contents.len(),
            })
        }
    }
}

fn read_at(file: &mut File, offset: u64, length: u64) -> io::Result<Vec<u8>> {
    let _position = file.seek(SeekFrom::Start(offset))?;
    let mut bytes = Vec::new();
    let _read = file.take(length).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn find_end_record(tail: &[u8]) -> Option<CentralDirectory> {
    (0..tail.len()).rev().find_map(|start| {
        let record = tail.get(start..)?;
        let mut reader = ByteReader::new(record);
        if reader.array().ok()? != END_RECORD_SIGNATURE {
            return None;
        }
        let _disk = reader.u16_le().ok()?;
        let _directory_disk = reader.u16_le().ok()?;
        let _entry_count_on_disk = reader.u16_le().ok()?;
        let entry_count = reader.u16_le().ok()?;
        let size = reader.u32_le().ok()?;
        let offset = reader.u32_le().ok()?;
        let comment_length = reader.u16_le().ok()?;
        (usize::from(END_RECORD_LENGTH) + usize::from(comment_length) == record.len()).then_some(
            CentralDirectory {
                entry_count,
                size,
                offset,
            },
        )
    })
}

fn read_central_header(reader: &mut ByteReader<'_>) -> Option<(Vec<u8>, CentralEntry)> {
    if reader.array().ok()? != CENTRAL_HEADER_SIGNATURE {
        return None;
    }
    let _version_made_by = reader.u16_le().ok()?;
    let _version_needed = reader.u16_le().ok()?;
    let _flags = reader.u16_le().ok()?;
    let method = reader.u16_le().ok()?;
    let _time = reader.u16_le().ok()?;
    let _date = reader.u16_le().ok()?;
    let _crc = reader.u32_le().ok()?;
    let compressed_size = reader.u32_le().ok()?;
    let uncompressed_size = reader.u32_le().ok()?;
    let name_length = reader.u16_le().ok()?;
    let extra_length = reader.u16_le().ok()?;
    let comment_length = reader.u16_le().ok()?;
    let _disk = reader.u16_le().ok()?;
    let _internal_attributes = reader.u16_le().ok()?;
    let _external_attributes = reader.u32_le().ok()?;
    let local_header_offset = reader.u32_le().ok()?;
    let name = reader.take(name_length.into()).ok()?.to_vec();
    reader.skip(extra_length.into()).ok()?;
    reader.skip(comment_length.into()).ok()?;
    Some((
        name,
        CentralEntry {
            method,
            compressed_size,
            uncompressed_size,
            local_header_offset,
        },
    ))
}

fn read_local_header_length(header: &[u8]) -> Option<u64> {
    let mut reader = ByteReader::new(header);
    if reader.array().ok()? != LOCAL_HEADER_SIGNATURE {
        return None;
    }
    let _version_needed = reader.u16_le().ok()?;
    let _flags = reader.u16_le().ok()?;
    let _method = reader.u16_le().ok()?;
    let _time = reader.u16_le().ok()?;
    let _date = reader.u16_le().ok()?;
    let _crc = reader.u32_le().ok()?;
    let _compressed_size = reader.u32_le().ok()?;
    let _uncompressed_size = reader.u32_le().ok()?;
    let name_length = reader.u16_le().ok()?;
    let extra_length = reader.u16_le().ok()?;
    Some(u64::from(LOCAL_HEADER_LENGTH) + u64::from(name_length) + u64::from(extra_length))
}

#[derive(Debug)]
pub enum JarError {
    Read(io::Error),
    NoCentralDirectory,
    Zip64,
    MalformedCentralDirectory,
    DuplicateEntry(String),
    MalformedLocalHeader,
    EntryTooLarge(u32),
    Length { expected: u32, found: usize },
    CompressionMethod(u16),
    Inflate(DecompressError),
}

impl From<io::Error> for JarError {
    fn from(error: io::Error) -> Self {
        Self::Read(error)
    }
}

impl Display for JarError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read(_) => formatter.write_str("cannot read the file"),
            Self::NoCentralDirectory => {
                formatter.write_str("the file has no zip central directory; pass a jar")
            }
            Self::Zip64 => formatter.write_str(
                "the jar is a ZIP64 archive, which is not read; pass a jar without ZIP64 records",
            ),
            Self::MalformedCentralDirectory => {
                formatter.write_str("the zip central directory of the jar is malformed")
            }
            Self::DuplicateEntry(name) => write!(formatter, "the jar holds {name} twice"),
            Self::MalformedLocalHeader => formatter
                .write_str("the local header of the zip entry is malformed; rebuild the jar"),
            Self::EntryTooLarge(size) => write!(
                formatter,
                "the zip entry holds {size} bytes, more than this machine can address"
            ),
            Self::Length { expected, found } => write!(
                formatter,
                "the zip entry holds {found} bytes, and the central directory says {expected}; \
                 rebuild the jar"
            ),
            Self::CompressionMethod(method) => write!(
                formatter,
                "the zip entry uses compression method {method}, and only stored and deflated \
                 entries are read; repack the jar with stored or deflated entries"
            ),
            Self::Inflate(error) => write!(formatter, "cannot inflate the zip entry: {error}"),
        }
    }
}

impl StdError for JarError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Read(error) => Some(error),
            Self::NoCentralDirectory
            | Self::Zip64
            | Self::MalformedCentralDirectory
            | Self::DuplicateEntry(_)
            | Self::MalformedLocalHeader
            | Self::EntryTooLarge(_)
            | Self::Length { .. }
            | Self::CompressionMethod(_)
            | Self::Inflate(_) => None,
        }
    }
}
