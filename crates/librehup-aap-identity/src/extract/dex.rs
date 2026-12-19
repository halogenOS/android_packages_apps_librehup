// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use der::asn1::ObjectIdentifier;
use der::{Decode, Encode};
use x509_cert::Certificate;
use x509_cert::ext::pkix::BasicConstraints;
use x509_cert::name::Name;
use zeroize::Zeroizing;

use crate::aes256::decrypt_cbc_pkcs7;
use crate::extract::{ExtractError, ExtractedIdentity};

const DEX_HEADER_BYTES: usize = 112;
const DEX_MAGIC_PREFIX: &[u8; 4] = b"dex\n";
const DEX_FILE_SIZE_OFFSET: usize = 32;
const DEX_STRING_IDS_SIZE_OFFSET: usize = 56;
const DEX_STRING_IDS_OFF_OFFSET: usize = 60;
const DEX_CLASS_DEFS_SIZE_OFFSET: usize = 96;
const DEX_CLASS_DEFS_OFF_OFFSET: usize = 100;
const DEX_CLASS_DEF_BYTES: usize = 32;
const DEX_CLASS_DATA_OFF_FIELD: usize = 24;
const DEX_CODE_ITEM_HEADER_BYTES: usize = 16;
const DEX_CODE_INSNS_SIZE_OFFSET: usize = 12;

const OP_FILL_ARRAY_DATA: u8 = 0x26;
const FILL_ARRAY_DATA_IDENT: u16 = 0x0300;
const BYTE_ELEMENT_WIDTH: u16 = 1;

const PEM_CERT_BEGIN: &str = "-----BEGIN CERTIFICATE-----";
const PEM_CERT_END: &str = "-----END CERTIFICATE-----";
const PEM_KEY_BEGIN: &str = "-----BEGIN PRIVATE KEY-----";
const PEM_KEY_END: &str = "-----END PRIVATE KEY-----";

const MIX_TABLE_BYTES: usize = 256;
const KDF_STATE_BYTES: usize = 48;
const KDF_SELF_MIX_ROUNDS: usize = 7;
const KDF_ADDEND: u8 = 33;
const AES_KEY_BYTES: usize = 32;
const AES_BLOCK_BYTES: usize = 16;
const MIN_CIPHERTEXT_BYTES: usize = 128;
const MAX_CIPHERTEXT_BYTES: usize = 4096;

const OID_BASIC_CONSTRAINTS: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.29.19");
const OID_COMMON_NAME: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.4.3");

const PREFERRED_LEAF_CN: &str = "CarService";
const PREFERRED_ISSUER_CN: &str = "Google Automotive Link";

struct ParsedDexCert<'a> {
    pem_bytes: &'a [u8],
    der: Vec<u8>,
    issuer_der: Vec<u8>,
    subject_der: Vec<u8>,
    issuer_cn: Option<String>,
    subject_cn: Option<String>,
    is_ca: bool,
}

#[derive(Clone, Copy)]
enum SelfMixRead {
    OncePerStep,
    PerSlot,
}

impl SelfMixRead {
    const ALL: [Self; 2] = [Self::OncePerStep, Self::PerSlot];
}

struct MethodByteArrays<'a> {
    tables: Vec<&'a [u8; MIX_TABLE_BYTES]>,
    ciphertexts: Vec<&'a [u8]>,
}

pub(crate) fn extract_from_dex(dex: &[u8]) -> Result<ExtractedIdentity, ExtractError> {
    let header = parse_dex_header(dex).ok_or(ExtractError::UnsupportedArchive)?;
    let (certs, raw_private_keys) = collect_dex_pems(dex, &header);
    if certs.is_empty() {
        return Err(ExtractError::UnsupportedArchive);
    }

    if !raw_private_keys.is_empty() {
        for cert in &certs {
            if cert.is_ca {
                continue;
            }
            for pem_key in &raw_private_keys {
                if let Some(key_der) = decode_pem_block(pem_key, PEM_KEY_BEGIN, PEM_KEY_END)
                    && let Ok(identity) =
                        ExtractedIdentity::new(cert.der.clone(), Zeroizing::new(key_der))
                {
                    return Ok(identity);
                }
            }
        }
    }

    let pairs = candidate_cert_pairs(&certs);
    if pairs.is_empty() {
        return Err(ExtractError::UnsupportedArchive);
    }

    let method_arrays = collect_fill_array_candidates(dex, &header);

    for &(leaf, ca) in &pairs {
        for group in &method_arrays {
            for table in &group.tables {
                for ciphertext in &group.ciphertexts {
                    if let Some(identity) = try_decrypt_identity(leaf, ca, table, ciphertext) {
                        return Ok(identity);
                    }
                }
            }
        }
    }

    let all_tables: Vec<&[u8; MIX_TABLE_BYTES]> = method_arrays
        .iter()
        .flat_map(|group| group.tables.iter().copied())
        .collect();
    let all_ciphertexts: Vec<&[u8]> = method_arrays
        .iter()
        .flat_map(|group| group.ciphertexts.iter().copied())
        .collect();
    for &(leaf, ca) in &pairs {
        for table in &all_tables {
            for ciphertext in &all_ciphertexts {
                if let Some(identity) = try_decrypt_identity(leaf, ca, table, ciphertext) {
                    return Ok(identity);
                }
            }
        }
    }

    Err(ExtractError::UnsupportedArchive)
}

struct DexHeader {
    string_ids_size: usize,
    string_ids_off: usize,
    class_defs_size: usize,
    class_defs_off: usize,
}

fn parse_dex_header(dex: &[u8]) -> Option<DexHeader> {
    if dex.len() < DEX_HEADER_BYTES {
        return None;
    }
    if dex.get(0..4)? != DEX_MAGIC_PREFIX {
        return None;
    }
    let version = dex.get(4..7)?;
    if !version.iter().all(u8::is_ascii_digit) || *dex.get(7)? != 0 {
        return None;
    }
    let file_size = usize::try_from(read_u32_le(dex, DEX_FILE_SIZE_OFFSET)?).ok()?;
    if file_size > dex.len() {
        return None;
    }
    let string_ids_size = usize::try_from(read_u32_le(dex, DEX_STRING_IDS_SIZE_OFFSET)?).ok()?;
    let string_ids_off = usize::try_from(read_u32_le(dex, DEX_STRING_IDS_OFF_OFFSET)?).ok()?;
    let class_defs_size = usize::try_from(read_u32_le(dex, DEX_CLASS_DEFS_SIZE_OFFSET)?).ok()?;
    let class_defs_off = usize::try_from(read_u32_le(dex, DEX_CLASS_DEFS_OFF_OFFSET)?).ok()?;
    let string_table_end = string_ids_size
        .checked_mul(4)
        .and_then(|bytes| string_ids_off.checked_add(bytes))?;
    let class_table_end = class_defs_size
        .checked_mul(DEX_CLASS_DEF_BYTES)
        .and_then(|bytes| class_defs_off.checked_add(bytes))?;
    if string_table_end > dex.len() || class_table_end > dex.len() {
        return None;
    }
    Some(DexHeader {
        string_ids_size,
        string_ids_off,
        class_defs_size,
        class_defs_off,
    })
}

fn collect_dex_pems<'a>(
    dex: &'a [u8],
    header: &DexHeader,
) -> (Vec<ParsedDexCert<'a>>, Vec<&'a [u8]>) {
    let mut certs = Vec::new();
    let mut keys = Vec::new();
    for index in 0..header.string_ids_size {
        let Some(offset_pos) = header.string_ids_off.checked_add(index * 4) else {
            break;
        };
        let Some(data_off) =
            read_u32_le(dex, offset_pos).and_then(|value| usize::try_from(value).ok())
        else {
            continue;
        };
        let Some((_, text_start)) = read_uleb128(dex, data_off) else {
            continue;
        };
        let Some(rest) = dex.get(text_start..) else {
            continue;
        };
        let Some(nul_pos) = rest.iter().position(|byte| *byte == 0) else {
            continue;
        };
        let raw = &rest[..nul_pos];
        if raw.len() < PEM_CERT_BEGIN.len() {
            continue;
        }
        let Ok(text) = std::str::from_utf8(raw) else {
            continue;
        };
        if text.contains(PEM_CERT_BEGIN) && text.contains(PEM_CERT_END) {
            if let Some(parsed) = parse_dex_certificate(raw, text) {
                certs.push(parsed);
            }
        } else if text.contains(PEM_KEY_BEGIN) && text.contains(PEM_KEY_END) {
            keys.push(raw);
        }
    }
    (certs, keys)
}

fn parse_dex_certificate<'a>(pem_bytes: &'a [u8], text: &str) -> Option<ParsedDexCert<'a>> {
    let der = decode_pem_block(text.as_bytes(), PEM_CERT_BEGIN, PEM_CERT_END)?;
    let cert = Certificate::from_der(&der).ok()?;
    let issuer_der = cert.tbs_certificate.issuer.to_der().ok()?;
    let subject_der = cert.tbs_certificate.subject.to_der().ok()?;
    let issuer_cn = extract_common_name(&cert.tbs_certificate.issuer);
    let subject_cn = extract_common_name(&cert.tbs_certificate.subject);
    let is_ca = cert
        .tbs_certificate
        .extensions
        .as_ref()
        .is_some_and(|extensions| {
            extensions.iter().any(|ext| {
                ext.extn_id == OID_BASIC_CONSTRAINTS
                    && BasicConstraints::from_der(ext.extn_value.as_bytes())
                        .is_ok_and(|constraints| constraints.ca)
            })
        });
    Some(ParsedDexCert {
        pem_bytes,
        der,
        issuer_der,
        subject_der,
        issuer_cn,
        subject_cn,
        is_ca,
    })
}

fn extract_common_name(name: &Name) -> Option<String> {
    for rdn in &name.0 {
        for atv in rdn.0.iter() {
            if atv.oid == OID_COMMON_NAME
                && let Ok(text) = std::str::from_utf8(atv.value.value())
            {
                return Some(text.to_owned());
            }
        }
    }
    None
}

fn candidate_cert_pairs<'a>(
    certs: &'a [ParsedDexCert<'a>],
) -> Vec<(&'a ParsedDexCert<'a>, &'a ParsedDexCert<'a>)> {
    let mut preferred = Vec::new();
    let mut fallback = Vec::new();
    for leaf in certs {
        if leaf.is_ca || leaf.issuer_der == leaf.subject_der {
            continue;
        }
        for ca in certs {
            if ca.subject_der != leaf.issuer_der {
                continue;
            }
            if !ca.is_ca && ca.issuer_der != ca.subject_der {
                continue;
            }
            let is_preferred = leaf.subject_cn.as_deref() == Some(PREFERRED_LEAF_CN)
                && leaf.issuer_cn.as_deref() == Some(PREFERRED_ISSUER_CN);
            if is_preferred {
                preferred.push((leaf, ca));
            } else {
                fallback.push((leaf, ca));
            }
        }
    }
    preferred.extend(fallback);
    preferred
}

fn collect_fill_array_candidates<'a>(
    dex: &'a [u8],
    header: &DexHeader,
) -> Vec<MethodByteArrays<'a>> {
    let mut groups = Vec::new();
    let mut visited_code_items = BTreeSet::new();
    for index in 0..header.class_defs_size {
        let Some(class_def_off) = header
            .class_defs_off
            .checked_add(index * DEX_CLASS_DEF_BYTES)
        else {
            break;
        };
        let Some(class_data_off) = read_u32_le(dex, class_def_off + DEX_CLASS_DATA_OFF_FIELD)
            .and_then(|value| usize::try_from(value).ok())
        else {
            continue;
        };
        if class_data_off == 0 {
            continue;
        }
        let Some(code_offsets) = parse_class_method_code_offsets(dex, class_data_off) else {
            continue;
        };
        for code_off in code_offsets {
            if !visited_code_items.insert(code_off) {
                continue;
            }
            if let Some(group) = scan_code_item_arrays(dex, code_off) {
                groups.push(group);
            }
        }
    }
    groups
}

fn parse_class_method_code_offsets(dex: &[u8], start: usize) -> Option<Vec<usize>> {
    let (static_fields, pos) = read_uleb128(dex, start)?;
    let (instance_fields, pos) = read_uleb128(dex, pos)?;
    let (direct_methods, pos) = read_uleb128(dex, pos)?;
    let (virtual_methods, mut pos) = read_uleb128(dex, pos)?;
    let field_count = static_fields.checked_add(instance_fields)?;
    for _ in 0..field_count {
        (_, pos) = read_uleb128(dex, pos)?;
        (_, pos) = read_uleb128(dex, pos)?;
    }
    let method_count = direct_methods.checked_add(virtual_methods)?;
    let mut offsets = Vec::new();
    for _ in 0..method_count {
        (_, pos) = read_uleb128(dex, pos)?;
        (_, pos) = read_uleb128(dex, pos)?;
        let (code_off, next) = read_uleb128(dex, pos)?;
        pos = next;
        if code_off != 0
            && let Ok(offset) = usize::try_from(code_off)
        {
            offsets.push(offset);
        }
    }
    Some(offsets)
}

fn scan_code_item_arrays(dex: &[u8], code_off: usize) -> Option<MethodByteArrays<'_>> {
    let insns_size = usize::try_from(read_u32_le(
        dex,
        code_off.checked_add(DEX_CODE_INSNS_SIZE_OFFSET)?,
    )?)
    .ok()?;
    let insns_start = code_off.checked_add(DEX_CODE_ITEM_HEADER_BYTES)?;
    let insns_bytes = insns_size.checked_mul(2)?;
    let code = dex.get(insns_start..insns_start.checked_add(insns_bytes)?)?;

    let mut tables = Vec::new();
    let mut ciphertexts = Vec::new();
    let mut seen_payloads = BTreeSet::new();

    if insns_size < 3 {
        return None;
    }
    for unit_index in 0..=(insns_size - 3) {
        let byte_pos = unit_index * 2;
        if code[byte_pos] != OP_FILL_ARRAY_DATA {
            continue;
        }
        let Some(rel_raw) = read_u32_le(code, byte_pos + 2) else {
            continue;
        };
        let rel = i32::from_le_bytes(rel_raw.to_le_bytes());
        let Some(payload_unit) = unit_index.checked_add_signed(isize::try_from(rel).ok()?) else {
            continue;
        };
        if payload_unit + 4 > insns_size || !seen_payloads.insert(payload_unit) {
            continue;
        }
        let payload_off = payload_unit * 2;
        let Some(ident) = read_u16_le(code, payload_off) else {
            continue;
        };
        let Some(element_width) = read_u16_le(code, payload_off + 2) else {
            continue;
        };
        if ident != FILL_ARRAY_DATA_IDENT || element_width != BYTE_ELEMENT_WIDTH {
            continue;
        }
        let Some(size) =
            read_u32_le(code, payload_off + 4).and_then(|value| usize::try_from(value).ok())
        else {
            continue;
        };
        let data_start = payload_off + 8;
        let Some(data_end) = data_start.checked_add(size) else {
            continue;
        };
        let Some(payload) = code.get(data_start..data_end) else {
            continue;
        };
        if let Ok(table) = <&[u8; MIX_TABLE_BYTES]>::try_from(payload) {
            tables.push(table);
        }
        if (MIN_CIPHERTEXT_BYTES..=MAX_CIPHERTEXT_BYTES).contains(&payload.len())
            && payload.len().is_multiple_of(AES_BLOCK_BYTES)
        {
            ciphertexts.push(payload);
        }
    }

    if tables.is_empty() && ciphertexts.is_empty() {
        None
    } else {
        Some(MethodByteArrays {
            tables,
            ciphertexts,
        })
    }
}

fn try_decrypt_identity(
    leaf: &ParsedDexCert<'_>,
    ca: &ParsedDexCert<'_>,
    table: &[u8; MIX_TABLE_BYTES],
    ciphertext: &[u8],
) -> Option<ExtractedIdentity> {
    SelfMixRead::ALL.into_iter().find_map(|self_mix_read| {
        let mut state = Zeroizing::new([0_u8; KDF_STATE_BYTES]);
        mix_slice(leaf.pem_bytes, &mut state, table);
        mix_slice(ca.pem_bytes, &mut state, table);
        for _ in 0..KDF_SELF_MIX_ROUNDS {
            mix_self(&mut state, table, self_mix_read);
        }
        decrypt_identity_key(leaf, &state, ciphertext)
    })
}

fn decrypt_identity_key(
    leaf: &ParsedDexCert<'_>,
    state: &[u8; KDF_STATE_BYTES],
    ciphertext: &[u8],
) -> Option<ExtractedIdentity> {
    let key: Zeroizing<[u8; AES_KEY_BYTES]> =
        Zeroizing::new(state.get(0..AES_KEY_BYTES)?.try_into().ok()?);
    let iv: Zeroizing<[u8; AES_BLOCK_BYTES]> =
        Zeroizing::new(state.get(AES_KEY_BYTES..KDF_STATE_BYTES)?.try_into().ok()?);
    let plaintext = decrypt_cbc_pkcs7(&key, &iv, ciphertext).ok()?;
    let key_der = Zeroizing::new(decode_pem_block(&plaintext, PEM_KEY_BEGIN, PEM_KEY_END)?);
    ExtractedIdentity::new(leaf.der.clone(), key_der).ok()
}

fn mix_slice(input: &[u8], state: &mut [u8; KDF_STATE_BYTES], table: &[u8; MIX_TABLE_BYTES]) {
    for &byte in input {
        for (index, slot) in state.iter_mut().enumerate() {
            *slot = mixed_slot(*slot, table[index], byte);
        }
    }
}

fn mix_self(state: &mut [u8; KDF_STATE_BYTES], table: &[u8; MIX_TABLE_BYTES], read: SelfMixRead) {
    for source_index in 0..KDF_STATE_BYTES {
        let step_byte = state[source_index];
        for index in 0..KDF_STATE_BYTES {
            let byte = match read {
                SelfMixRead::OncePerStep => step_byte,
                SelfMixRead::PerSlot => state[source_index],
            };
            state[index] = mixed_slot(state[index], table[index], byte);
        }
    }
}

const fn mixed_slot(slot: u8, table_byte: u8, input: u8) -> u8 {
    slot.rotate_left(1).wrapping_add(KDF_ADDEND) ^ table_byte ^ input
}

fn decode_pem_block(input: &[u8], begin_marker: &str, end_marker: &str) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(input).ok()?;
    let after_begin = text.split_once(begin_marker)?.1;
    let body = after_begin.split_once(end_marker)?.0;
    let mut compact = Zeroizing::new(String::with_capacity(body.len()));
    for ch in body.chars() {
        if !ch.is_ascii_whitespace() {
            compact.push(ch);
        }
    }
    if compact.is_empty() {
        return None;
    }
    STANDARD.decode(compact.as_bytes()).ok()
}

fn read_u16_le(bytes: &[u8], offset: usize) -> Option<u16> {
    let chunk: [u8; 2] = bytes.get(offset..offset.checked_add(2)?)?.try_into().ok()?;
    Some(u16::from_le_bytes(chunk))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let chunk: [u8; 4] = bytes.get(offset..offset.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_le_bytes(chunk))
}

fn read_uleb128(bytes: &[u8], mut offset: usize) -> Option<(u32, usize)> {
    let mut value: u32 = 0;
    for shift in (0_u32..35).step_by(7) {
        let byte = *bytes.get(offset)?;
        offset = offset.checked_add(1)?;
        let low = u32::from(byte & 0x7f);
        if shift == 28 && low > 0x0f {
            return None;
        }
        value |= low << shift;
        if byte & 0x80 == 0 {
            return Some((value, offset));
        }
    }
    None
}
