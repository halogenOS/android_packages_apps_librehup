// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io::{self, Read, Seek, SeekFrom};
use std::string::FromUtf8Error;

use miniz_oxide::inflate::{TINFLStatus, decompress_to_vec_with_limit};

const LOCAL_HEADER_SIGNATURE: u32 = 0x0403_4b50;
const CENTRAL_HEADER_SIGNATURE: u32 = 0x0201_4b50;
const END_OF_CENTRAL_DIRECTORY_SIGNATURE: u32 = 0x0605_4b50;
const LOCAL_HEADER_BYTES: usize = 30;
const VERSION_FIELDS_BYTES: usize = 4;
const LOCAL_VERSION_AND_FLAGS_BYTES: usize = 4;
const TIMESTAMP_AND_CRC_BYTES: usize = 8;
const LOCAL_SIZES_BYTES: usize = 8;
const DISK_AND_ATTRIBUTE_BYTES: usize = 8;
const END_OF_CENTRAL_DIRECTORY_BYTES: u16 = 22;
const ENCRYPTED_FLAG: u16 = 0x0001;
const STORED_METHOD: u16 = 0;
const DEFLATED_METHOD: u16 = 8;
const ZIP64_COUNT_MARKER: u16 = u16::MAX;
const ZIP64_FIELD_MARKER: u32 = u32::MAX;

#[derive(Debug)]
pub enum ZipError {
    Seek(io::Error),
    SeekLandedElsewhere {
        requested: u64,
        reached: u64,
    },
    ReadEndOfCentralDirectory(io::Error),
    MissingEndOfCentralDirectory,
    MultiDiskArchive,
    Zip64Archive,
    CentralDirectoryOutOfBounds,
    ReadCentralDirectory(io::Error),
    MalformedCentralDirectory,
    NonUtf8EntryName(FromUtf8Error),
    DuplicateEntry {
        name: String,
    },
    EntryNotFound {
        name: String,
    },
    EncryptedEntry {
        name: String,
    },
    UnsupportedCompression {
        name: String,
        method: u16,
    },
    EntryTooLarge {
        name: String,
        size: u64,
        limit: usize,
    },
    ReadLocalHeader(io::Error),
    MalformedLocalHeader {
        name: String,
    },
    LocalHeaderMismatch {
        name: String,
    },
    ReadEntryData(io::Error),
    Inflate {
        name: String,
        status: TINFLStatus,
    },
    SizeMismatch {
        name: String,
        expected: u64,
        actual: usize,
    },
}

impl Display for ZipError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Seek(_) => formatter.write_str("cannot seek in the ZIP archive"),
            Self::SeekLandedElsewhere { requested, reached } => write!(
                formatter,
                "seeking to offset {requested} in the ZIP archive reached offset {reached}"
            ),
            Self::ReadEndOfCentralDirectory(_) => {
                formatter.write_str("cannot read the end of the ZIP archive")
            }
            Self::MissingEndOfCentralDirectory => {
                formatter.write_str("the ZIP archive has no end of central directory record")
            }
            Self::MultiDiskArchive => formatter.write_str("the ZIP archive spans several disks"),
            Self::Zip64Archive => formatter.write_str("the ZIP archive needs ZIP64 records"),
            Self::CentralDirectoryOutOfBounds => {
                formatter.write_str("the ZIP central directory lies outside the archive")
            }
            Self::ReadCentralDirectory(_) => {
                formatter.write_str("cannot read the ZIP central directory")
            }
            Self::MalformedCentralDirectory => {
                formatter.write_str("the ZIP central directory is malformed")
            }
            Self::NonUtf8EntryName(_) => formatter.write_str("a ZIP entry name is not valid UTF-8"),
            Self::DuplicateEntry { name } => {
                write!(formatter, "the ZIP archive lists {name} more than once")
            }
            Self::EntryNotFound { name } => {
                write!(formatter, "the ZIP archive has no entry {name}")
            }
            Self::EncryptedEntry { name } => {
                write!(formatter, "the ZIP entry {name} is encrypted")
            }
            Self::UnsupportedCompression { name, method } => write!(
                formatter,
                "the ZIP entry {name} uses the unsupported compression method {method}"
            ),
            Self::EntryTooLarge { name, size, limit } => write!(
                formatter,
                "the ZIP entry {name} holds {size} bytes, more than the {limit}-byte limit"
            ),
            Self::ReadLocalHeader(_) => formatter.write_str("cannot read a ZIP local file header"),
            Self::MalformedLocalHeader { name } => {
                write!(formatter, "the local file header of {name} is malformed")
            }
            Self::LocalHeaderMismatch { name } => write!(
                formatter,
                "the local file header of {name} disagrees with the central directory"
            ),
            Self::ReadEntryData(_) => formatter.write_str("cannot read ZIP entry data"),
            Self::Inflate { name, status } => write!(
                formatter,
                "cannot inflate the ZIP entry {name}: the decompressor stopped with {status:?}"
            ),
            Self::SizeMismatch {
                name,
                expected,
                actual,
            } => write!(
                formatter,
                "the ZIP entry {name} holds {actual} bytes instead of the declared {expected}"
            ),
        }
    }
}

impl StdError for ZipError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Seek(error)
            | Self::ReadEndOfCentralDirectory(error)
            | Self::ReadCentralDirectory(error)
            | Self::ReadLocalHeader(error)
            | Self::ReadEntryData(error) => Some(error),
            Self::NonUtf8EntryName(error) => Some(error),
            _ => None,
        }
    }
}

pub struct ZipArchive<R> {
    reader: R,
    entries: BTreeMap<String, Entry>,
}

struct Entry {
    method: CompressionMethod,
    encrypted: bool,
    compressed_size: u64,
    uncompressed_size: u64,
    local_header_offset: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CompressionMethod {
    Stored,
    Deflated,
    Unsupported(u16),
}

impl From<u16> for CompressionMethod {
    fn from(method: u16) -> Self {
        match method {
            STORED_METHOD => Self::Stored,
            DEFLATED_METHOD => Self::Deflated,
            other => Self::Unsupported(other),
        }
    }
}

impl<R: Read + Seek> ZipArchive<R> {
    /// # Errors
    /// Rejects unreadable, multi-disk, ZIP64 and malformed archives and duplicate entry names.
    pub fn open(mut reader: R) -> Result<Self, ZipError> {
        let location = read_end_of_central_directory(&mut reader)?;
        let entries = read_central_directory(&mut reader, &location)?;
        Ok(Self { reader, entries })
    }

    pub fn entry_names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// # Errors
    /// Rejects missing, encrypted, oversized and corrupt entries and unsupported compression.
    pub fn read_entry(&mut self, name: &str, max_bytes: usize) -> Result<Vec<u8>, ZipError> {
        let entry = self
            .entries
            .get(name)
            .ok_or_else(|| ZipError::EntryNotFound {
                name: name.to_owned(),
            })?;
        if entry.encrypted {
            return Err(ZipError::EncryptedEntry {
                name: name.to_owned(),
            });
        }
        if let CompressionMethod::Unsupported(method) = entry.method {
            return Err(ZipError::UnsupportedCompression {
                name: name.to_owned(),
                method,
            });
        }
        if usize::try_from(entry.uncompressed_size).map_or(true, |size| size > max_bytes) {
            return Err(ZipError::EntryTooLarge {
                name: name.to_owned(),
                size: entry.uncompressed_size,
                limit: max_bytes,
            });
        }
        seek_to_entry_data(&mut self.reader, name, entry)?;
        let compressed = read_exactly(&mut self.reader, entry.compressed_size)
            .map_err(ZipError::ReadEntryData)?;
        let data = match entry.method {
            CompressionMethod::Deflated => decompress_to_vec_with_limit(&compressed, max_bytes)
                .map_err(|error| match error.status {
                    TINFLStatus::HasMoreOutput => ZipError::EntryTooLarge {
                        name: name.to_owned(),
                        size: entry.uncompressed_size,
                        limit: max_bytes,
                    },
                    status => ZipError::Inflate {
                        name: name.to_owned(),
                        status,
                    },
                })?,
            CompressionMethod::Stored | CompressionMethod::Unsupported(_) => compressed,
        };
        if u64::try_from(data.len()).ok() != Some(entry.uncompressed_size) {
            return Err(ZipError::SizeMismatch {
                name: name.to_owned(),
                expected: entry.uncompressed_size,
                actual: data.len(),
            });
        }
        Ok(data)
    }
}

fn read_end_of_central_directory<R: Read + Seek>(
    reader: &mut R,
) -> Result<CentralDirectoryLocation, ZipError> {
    let archive_length = reader.seek(SeekFrom::End(0)).map_err(ZipError::Seek)?;
    let longest_record = u64::from(END_OF_CENTRAL_DIRECTORY_BYTES) + u64::from(u16::MAX);
    let tail_start = archive_length.saturating_sub(longest_record);
    seek_to(reader, tail_start)?;
    let mut tail = Vec::new();
    let tail_length = reader
        .read_to_end(&mut tail)
        .map_err(ZipError::ReadEndOfCentralDirectory)?;
    let last_candidate = tail_length
        .checked_sub(usize::from(END_OF_CENTRAL_DIRECTORY_BYTES))
        .ok_or(ZipError::MissingEndOfCentralDirectory)?;
    let (record_start, record) = (0..=last_candidate)
        .rev()
        .find_map(|start| {
            parse_end_of_central_directory(tail.get(start..)?).map(|record| (start, record))
        })
        .ok_or(ZipError::MissingEndOfCentralDirectory)?;
    let record_position = u64::try_from(record_start)
        .ok()
        .and_then(|offset| tail_start.checked_add(offset))
        .ok_or(ZipError::MissingEndOfCentralDirectory)?;
    locate_central_directory(&record, record_position)
}

struct EndOfCentralDirectoryRecord {
    this_disk: u16,
    central_directory_disk: u16,
    entries_on_this_disk: u16,
    entry_count: u16,
    central_directory_size: u32,
    central_directory_offset: u32,
}

struct CentralDirectoryLocation {
    offset: u64,
    size: u64,
    entry_count: u16,
}

fn parse_end_of_central_directory(record: &[u8]) -> Option<EndOfCentralDirectoryRecord> {
    let mut fields = LittleEndianFields::new(record);
    if fields.u32()? != END_OF_CENTRAL_DIRECTORY_SIGNATURE {
        return None;
    }
    let parsed = EndOfCentralDirectoryRecord {
        this_disk: fields.u16()?,
        central_directory_disk: fields.u16()?,
        entries_on_this_disk: fields.u16()?,
        entry_count: fields.u16()?,
        central_directory_size: fields.u32()?,
        central_directory_offset: fields.u32()?,
    };
    let comment_length = fields.u16()?;
    (usize::from(comment_length) == fields.remaining_length()).then_some(parsed)
}

fn locate_central_directory(
    record: &EndOfCentralDirectoryRecord,
    record_position: u64,
) -> Result<CentralDirectoryLocation, ZipError> {
    if record.this_disk != 0
        || record.central_directory_disk != 0
        || record.entries_on_this_disk != record.entry_count
    {
        return Err(ZipError::MultiDiskArchive);
    }
    if record.entry_count == ZIP64_COUNT_MARKER
        || record.central_directory_size == ZIP64_FIELD_MARKER
        || record.central_directory_offset == ZIP64_FIELD_MARKER
    {
        return Err(ZipError::Zip64Archive);
    }
    let offset = u64::from(record.central_directory_offset);
    let size = u64::from(record.central_directory_size);
    if offset + size > record_position {
        return Err(ZipError::CentralDirectoryOutOfBounds);
    }
    Ok(CentralDirectoryLocation {
        offset,
        size,
        entry_count: record.entry_count,
    })
}

fn read_central_directory<R: Read + Seek>(
    reader: &mut R,
    location: &CentralDirectoryLocation,
) -> Result<BTreeMap<String, Entry>, ZipError> {
    seek_to(reader, location.offset)?;
    let directory = read_exactly(reader, location.size).map_err(ZipError::ReadCentralDirectory)?;
    let mut fields = LittleEndianFields::new(&directory);
    let mut entries = BTreeMap::new();
    for _ in 0..location.entry_count {
        let header = read_central_header(&mut fields).ok_or(ZipError::MalformedCentralDirectory)?;
        let (name, entry) = header.into_entry()?;
        if entries.insert(name.clone(), entry).is_some() {
            return Err(ZipError::DuplicateEntry { name });
        }
    }
    if fields.remaining_length() != 0 {
        return Err(ZipError::MalformedCentralDirectory);
    }
    Ok(entries)
}

struct CentralHeader<'bytes> {
    flags: u16,
    method: u16,
    compressed_size: u32,
    uncompressed_size: u32,
    local_header_offset: u32,
    name: &'bytes [u8],
}

impl CentralHeader<'_> {
    fn into_entry(self) -> Result<(String, Entry), ZipError> {
        if [
            self.compressed_size,
            self.uncompressed_size,
            self.local_header_offset,
        ]
        .contains(&ZIP64_FIELD_MARKER)
        {
            return Err(ZipError::Zip64Archive);
        }
        let name = String::from_utf8(self.name.to_vec()).map_err(ZipError::NonUtf8EntryName)?;
        let entry = Entry {
            method: CompressionMethod::from(self.method),
            encrypted: self.flags & ENCRYPTED_FLAG != 0,
            compressed_size: u64::from(self.compressed_size),
            uncompressed_size: u64::from(self.uncompressed_size),
            local_header_offset: u64::from(self.local_header_offset),
        };
        Ok((name, entry))
    }
}

fn read_central_header<'bytes>(
    fields: &mut LittleEndianFields<'bytes>,
) -> Option<CentralHeader<'bytes>> {
    if fields.u32()? != CENTRAL_HEADER_SIGNATURE {
        return None;
    }
    fields.skip(VERSION_FIELDS_BYTES)?;
    let flags = fields.u16()?;
    let method = fields.u16()?;
    fields.skip(TIMESTAMP_AND_CRC_BYTES)?;
    let compressed_size = fields.u32()?;
    let uncompressed_size = fields.u32()?;
    let name_length = fields.u16()?;
    let extra_length = fields.u16()?;
    let comment_length = fields.u16()?;
    fields.skip(DISK_AND_ATTRIBUTE_BYTES)?;
    let local_header_offset = fields.u32()?;
    let name = fields.bytes(usize::from(name_length))?;
    fields.skip(usize::from(extra_length))?;
    fields.skip(usize::from(comment_length))?;
    Some(CentralHeader {
        flags,
        method,
        compressed_size,
        uncompressed_size,
        local_header_offset,
        name,
    })
}

struct LocalHeader {
    method: u16,
    name_length: u16,
    extra_length: u16,
}

fn read_local_header(header: &[u8; LOCAL_HEADER_BYTES]) -> Option<LocalHeader> {
    let mut fields = LittleEndianFields::new(header);
    if fields.u32()? != LOCAL_HEADER_SIGNATURE {
        return None;
    }
    fields.skip(LOCAL_VERSION_AND_FLAGS_BYTES)?;
    let method = fields.u16()?;
    fields.skip(TIMESTAMP_AND_CRC_BYTES + LOCAL_SIZES_BYTES)?;
    Some(LocalHeader {
        method,
        name_length: fields.u16()?,
        extra_length: fields.u16()?,
    })
}

fn seek_to_entry_data<R: Read + Seek>(
    reader: &mut R,
    name: &str,
    entry: &Entry,
) -> Result<(), ZipError> {
    seek_to(reader, entry.local_header_offset)?;
    let mut header = [0; LOCAL_HEADER_BYTES];
    reader
        .read_exact(&mut header)
        .map_err(ZipError::ReadLocalHeader)?;
    let local = read_local_header(&header).ok_or_else(|| ZipError::MalformedLocalHeader {
        name: name.to_owned(),
    })?;
    let local_name =
        read_exactly(reader, u64::from(local.name_length)).map_err(ZipError::ReadLocalHeader)?;
    if CompressionMethod::from(local.method) != entry.method || local_name != name.as_bytes() {
        return Err(ZipError::LocalHeaderMismatch {
            name: name.to_owned(),
        });
    }
    reader
        .seek_relative(i64::from(local.extra_length))
        .map_err(ZipError::Seek)
}

fn seek_to<R: Seek>(reader: &mut R, offset: u64) -> Result<(), ZipError> {
    let reached = reader
        .seek(SeekFrom::Start(offset))
        .map_err(ZipError::Seek)?;
    if reached == offset {
        Ok(())
    } else {
        Err(ZipError::SeekLandedElsewhere {
            requested: offset,
            reached,
        })
    }
}

fn read_exactly<R: Read>(reader: &mut R, length: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let read = reader.by_ref().take(length).read_to_end(&mut bytes)?;
    if u64::try_from(read).ok() == Some(length) {
        Ok(bytes)
    } else {
        Err(io::ErrorKind::UnexpectedEof.into())
    }
}

struct LittleEndianFields<'bytes> {
    remaining: &'bytes [u8],
}

impl<'bytes> LittleEndianFields<'bytes> {
    const fn new(bytes: &'bytes [u8]) -> Self {
        Self { remaining: bytes }
    }

    const fn remaining_length(&self) -> usize {
        self.remaining.len()
    }

    fn u16(&mut self) -> Option<u16> {
        let (field, rest) = self.remaining.split_first_chunk()?;
        self.remaining = rest;
        Some(u16::from_le_bytes(*field))
    }

    fn u32(&mut self) -> Option<u32> {
        let (field, rest) = self.remaining.split_first_chunk()?;
        self.remaining = rest;
        Some(u32::from_le_bytes(*field))
    }

    fn bytes(&mut self, length: usize) -> Option<&'bytes [u8]> {
        let (field, rest) = self.remaining.split_at_checked(length)?;
        self.remaining = rest;
        Some(field)
    }

    fn skip(&mut self, length: usize) -> Option<()> {
        self.remaining = self.remaining.get(length..)?;
        Some(())
    }
}

#[cfg(test)]
mod tests;
