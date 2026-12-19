// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::io::Cursor;

use miniz_oxide::deflate::compress_to_vec;

use super::{
    CENTRAL_HEADER_SIGNATURE, DEFLATED_METHOD, ENCRYPTED_FLAG, END_OF_CENTRAL_DIRECTORY_SIGNATURE,
    LOCAL_HEADER_SIGNATURE, STORED_METHOD, ZipArchive, ZipError,
};

const LIMIT: usize = 1 << 20;
const DEFLATE_LEVEL: u8 = 6;

struct TestEntry {
    name: &'static str,
    method: u16,
    flags: u16,
    compressed_size: u32,
    uncompressed_size: u32,
    stored_bytes: Vec<u8>,
}

impl TestEntry {
    fn stored(name: &'static str, data: &[u8]) -> Self {
        Self {
            name,
            method: STORED_METHOD,
            flags: 0,
            compressed_size: length_u32(data),
            uncompressed_size: length_u32(data),
            stored_bytes: data.to_vec(),
        }
    }

    fn deflated(name: &'static str, data: &[u8]) -> Self {
        let stored_bytes = compress_to_vec(data, DEFLATE_LEVEL);
        Self {
            name,
            method: DEFLATED_METHOD,
            flags: 0,
            compressed_size: length_u32(&stored_bytes),
            uncompressed_size: length_u32(data),
            stored_bytes,
        }
    }
}

fn length_u32(bytes: &[u8]) -> u32 {
    u32::try_from(bytes.len()).unwrap_or(u32::MAX)
}

fn length_u16(bytes: &[u8]) -> u16 {
    u16::try_from(bytes.len()).unwrap_or(u16::MAX)
}

fn put_u16(archive: &mut Vec<u8>, value: u16) {
    archive.extend_from_slice(&value.to_le_bytes());
}

fn put_u32(archive: &mut Vec<u8>, value: u32) {
    archive.extend_from_slice(&value.to_le_bytes());
}

fn build_archive(entries: &[TestEntry], comment: &[u8]) -> Vec<u8> {
    let mut archive = Vec::new();
    let mut local_offsets = Vec::new();
    for entry in entries {
        local_offsets.push(length_u32(&archive));
        put_u32(&mut archive, LOCAL_HEADER_SIGNATURE);
        put_u16(&mut archive, 20);
        put_u16(&mut archive, entry.flags);
        put_u16(&mut archive, entry.method);
        put_u32(&mut archive, 0);
        put_u32(&mut archive, 0);
        put_u32(&mut archive, entry.compressed_size);
        put_u32(&mut archive, entry.uncompressed_size);
        put_u16(&mut archive, length_u16(entry.name.as_bytes()));
        put_u16(&mut archive, 3);
        archive.extend_from_slice(entry.name.as_bytes());
        archive.extend_from_slice(b"xyz");
        archive.extend_from_slice(&entry.stored_bytes);
    }
    archive.extend_from_slice(b"signing block stand-in");
    let directory_offset = length_u32(&archive);
    for (entry, local_offset) in entries.iter().zip(local_offsets) {
        put_u32(&mut archive, CENTRAL_HEADER_SIGNATURE);
        put_u16(&mut archive, 20);
        put_u16(&mut archive, 20);
        put_u16(&mut archive, entry.flags);
        put_u16(&mut archive, entry.method);
        put_u32(&mut archive, 0);
        put_u32(&mut archive, 0);
        put_u32(&mut archive, entry.compressed_size);
        put_u32(&mut archive, entry.uncompressed_size);
        put_u16(&mut archive, length_u16(entry.name.as_bytes()));
        put_u16(&mut archive, 0);
        put_u16(&mut archive, 2);
        put_u16(&mut archive, 0);
        put_u16(&mut archive, 0);
        put_u32(&mut archive, 0);
        put_u32(&mut archive, local_offset);
        archive.extend_from_slice(entry.name.as_bytes());
        archive.extend_from_slice(b"hi");
    }
    let directory_size = length_u32(&archive) - directory_offset;
    let entry_count = u16::try_from(entries.len()).unwrap_or(u16::MAX);
    put_u32(&mut archive, END_OF_CENTRAL_DIRECTORY_SIGNATURE);
    put_u16(&mut archive, 0);
    put_u16(&mut archive, 0);
    put_u16(&mut archive, entry_count);
    put_u16(&mut archive, entry_count);
    put_u32(&mut archive, directory_size);
    put_u32(&mut archive, directory_offset);
    put_u16(&mut archive, length_u16(comment));
    archive.extend_from_slice(comment);
    archive
}

fn open(archive: Vec<u8>) -> Result<ZipArchive<Cursor<Vec<u8>>>, ZipError> {
    ZipArchive::open(Cursor::new(archive))
}

fn sample_text() -> Vec<u8> {
    b"the projection identity lives in an asset of the base APK. ".repeat(40)
}

#[test]
fn stored_and_deflated_entries_read_back_unchanged() -> Result<(), ZipError> {
    let text = sample_text();
    let mut archive = open(build_archive(
        &[
            TestEntry::stored("assets/stored.bin", &text),
            TestEntry::deflated("assets/deflated.bin", &text),
            TestEntry::stored("assets/empty.bin", &[]),
        ],
        b"",
    ))?;

    assert_eq!(archive.read_entry("assets/stored.bin", LIMIT)?, text);
    assert_eq!(archive.read_entry("assets/deflated.bin", LIMIT)?, text);
    assert_eq!(
        archive.read_entry("assets/empty.bin", LIMIT)?,
        Vec::<u8>::new()
    );
    Ok(())
}

#[test]
fn entry_names_are_listed_in_sorted_order() -> Result<(), ZipError> {
    let archive = open(build_archive(
        &[
            TestEntry::stored("res/b", b"b"),
            TestEntry::stored("AndroidManifest.xml", b"m"),
            TestEntry::stored("assets/a", b"a"),
        ],
        b"",
    ))?;

    assert_eq!(
        archive.entry_names().collect::<Vec<_>>(),
        ["AndroidManifest.xml", "assets/a", "res/b"]
    );
    Ok(())
}

#[test]
fn the_end_record_is_found_behind_the_longest_comment() -> Result<(), ZipError> {
    let comment = vec![b'c'; usize::from(u16::MAX)];
    let mut archive = open(build_archive(&[TestEntry::stored("a", b"alpha")], &comment))?;

    assert_eq!(archive.read_entry("a", LIMIT)?, b"alpha");
    Ok(())
}

#[test]
fn an_entry_larger_than_the_limit_is_rejected_before_reading() -> Result<(), ZipError> {
    let text = sample_text();
    let mut archive = open(build_archive(
        &[
            TestEntry::stored("stored", &text),
            TestEntry::deflated("deflated", &text),
        ],
        b"",
    ))?;
    let limit = text.len() - 1;

    for name in ["stored", "deflated"] {
        let result = archive.read_entry(name, limit);

        assert!(matches!(
            result,
            Err(ZipError::EntryTooLarge { size, limit: rejected_limit, .. })
                if usize::try_from(size).ok() == Some(text.len()) && rejected_limit == limit
        ));
    }
    Ok(())
}

#[test]
fn a_deflated_entry_that_inflates_past_the_limit_is_rejected() -> Result<(), ZipError> {
    let text = sample_text();
    let mut understated = TestEntry::deflated("bomb", &text);
    understated.uncompressed_size = 10;
    let mut archive = open(build_archive(&[understated], b""))?;

    let result = archive.read_entry("bomb", 100);

    assert!(matches!(
        result,
        Err(ZipError::EntryTooLarge {
            size: 10,
            limit: 100,
            ..
        })
    ));
    Ok(())
}

#[test]
fn an_entry_whose_size_disagrees_with_its_header_is_rejected() -> Result<(), ZipError> {
    let mut overstated = TestEntry::deflated("short", b"twelve bytes");
    overstated.uncompressed_size = 13;
    let mut archive = open(build_archive(&[overstated], b""))?;

    let result = archive.read_entry("short", LIMIT);

    assert!(matches!(
        result,
        Err(ZipError::SizeMismatch {
            expected: 13,
            actual: 12,
            ..
        })
    ));
    Ok(())
}

#[test]
fn encrypted_entries_and_unknown_methods_are_not_read() -> Result<(), ZipError> {
    let mut encrypted = TestEntry::stored("encrypted", b"secret");
    encrypted.flags = ENCRYPTED_FLAG;
    let mut bzip2 = TestEntry::stored("bzip2", b"data");
    bzip2.method = 12;
    let mut archive = open(build_archive(&[encrypted, bzip2], b""))?;

    assert!(matches!(
        archive.read_entry("encrypted", LIMIT),
        Err(ZipError::EncryptedEntry { .. })
    ));
    assert!(matches!(
        archive.read_entry("bzip2", LIMIT),
        Err(ZipError::UnsupportedCompression { method: 12, .. })
    ));
    assert!(matches!(
        archive.read_entry("missing", LIMIT),
        Err(ZipError::EntryNotFound { .. })
    ));
    Ok(())
}

#[test]
fn a_name_listed_twice_is_rejected() {
    let result = open(build_archive(
        &[
            TestEntry::stored("classes.dex", b"one"),
            TestEntry::stored("classes.dex", b"two"),
        ],
        b"",
    ));

    assert!(matches!(result, Err(ZipError::DuplicateEntry { name }) if name == "classes.dex"));
}

#[test]
fn an_archive_cut_before_its_end_record_is_rejected() {
    let mut archive = build_archive(&[TestEntry::stored("a", b"alpha")], b"");
    archive.truncate(archive.len() - 1);

    assert!(matches!(
        open(archive),
        Err(ZipError::MissingEndOfCentralDirectory)
    ));
    assert!(matches!(
        open(b"PK".to_vec()),
        Err(ZipError::MissingEndOfCentralDirectory)
    ));
}

#[test]
fn a_corrupt_central_header_is_rejected() {
    let mut archive = build_archive(&[TestEntry::stored("a", b"alpha")], b"");
    let signature = CENTRAL_HEADER_SIGNATURE.to_le_bytes();
    if let Some(position) = archive.windows(4).position(|window| window == signature) {
        archive[position] ^= 0xff;
    }

    assert!(matches!(
        open(archive),
        Err(ZipError::MalformedCentralDirectory)
    ));
}

#[test]
fn a_central_directory_pointing_past_the_end_record_is_rejected() {
    let mut archive = build_archive(&[TestEntry::stored("a", b"alpha")], b"");
    let offset_field = archive.len() - 6;
    archive[offset_field..offset_field + 4].copy_from_slice(&0x00ff_0000_u32.to_le_bytes());

    assert!(matches!(
        open(archive),
        Err(ZipError::CentralDirectoryOutOfBounds)
    ));
}

#[test]
fn a_corrupt_or_mismatched_local_header_is_rejected() -> Result<(), ZipError> {
    let mut corrupt = build_archive(&[TestEntry::stored("a", b"alpha")], b"");
    corrupt[0] ^= 0xff;
    let mut renamed = build_archive(&[TestEntry::stored("a", b"alpha")], b"");
    let local_name = 30;
    renamed[local_name] = b'b';

    assert!(matches!(
        open(corrupt)?.read_entry("a", LIMIT),
        Err(ZipError::MalformedLocalHeader { .. })
    ));
    assert!(matches!(
        open(renamed)?.read_entry("a", LIMIT),
        Err(ZipError::LocalHeaderMismatch { .. })
    ));
    Ok(())
}

#[test]
fn entry_data_cut_short_is_rejected() -> Result<(), ZipError> {
    let mut overstated = TestEntry::stored("a", b"alpha");
    overstated.compressed_size = 1_000_000;

    let result = open(build_archive(&[overstated], b""))?.read_entry("a", LIMIT);

    assert!(matches!(result, Err(ZipError::ReadEntryData(_))));
    Ok(())
}
