// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::fs;

use super::{
    ExtractError, ExtractedIdentity, VerifyError, certificate_not_after_unix,
    extract_from_apk_file, verify_file_sha256,
};
use crate::test_support::{ScratchDirectory, TestError, generate_test_identity};

const NOT_AFTER_UNIX: u64 = 2_000_000_000;
const ABC_SHA256: [u8; 32] = [
    0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae, 0x22, 0x23,
    0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61, 0xf2, 0x00, 0x15, 0xad,
];
const EMPTY_ZIP: [u8; 22] = [
    0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

#[test]
fn a_matching_certificate_and_key_form_an_identity_with_the_certificate_expiry()
-> Result<(), TestError> {
    let generated = generate_test_identity(NOT_AFTER_UNIX)?;

    let identity = ExtractedIdentity::new(
        generated.certificate_der.clone(),
        generated.private_key_pkcs8_der.clone(),
    )?;

    assert_eq!(identity.not_after_unix(), NOT_AFTER_UNIX);
    assert_eq!(identity.certificate_der(), generated.certificate_der);
    assert_eq!(
        identity.private_key_pkcs8_der(),
        generated.private_key_pkcs8_der.as_slice()
    );
    Ok(())
}

#[test]
fn a_key_for_another_certificate_is_rejected() -> Result<(), TestError> {
    let first = generate_test_identity(NOT_AFTER_UNIX)?;
    let second = generate_test_identity(NOT_AFTER_UNIX)?;

    let result = ExtractedIdentity::new(first.certificate_der, second.private_key_pkcs8_der);

    assert!(matches!(result, Err(ExtractError::InvalidIdentity(_))));
    Ok(())
}

#[test]
fn the_debug_output_leaves_out_the_private_key() -> Result<(), TestError> {
    let generated = generate_test_identity(NOT_AFTER_UNIX)?;
    let key_debug = format!("{:?}", generated.private_key_pkcs8_der.as_slice());
    let identity =
        ExtractedIdentity::new(generated.certificate_der, generated.private_key_pkcs8_der)?;

    let debug = format!("{identity:?}");

    assert!(!debug.contains(&key_debug));
    assert!(debug.contains("<redacted>"));
    Ok(())
}

#[test]
fn certificate_expiry_is_read_in_unix_seconds() -> Result<(), TestError> {
    for not_after in [1_800_000_000, 4_102_444_800, 32_503_680_000] {
        let generated = generate_test_identity(not_after)?;

        assert_eq!(
            certificate_not_after_unix(&generated.certificate_der)?,
            not_after
        );
    }
    Ok(())
}

#[test]
fn data_that_is_not_a_certificate_has_no_expiry() {
    assert!(certificate_not_after_unix(b"not a certificate").is_err());
}

#[test]
fn a_file_with_the_expected_size_and_digest_verifies() -> Result<(), TestError> {
    let scratch = ScratchDirectory::new("verify-match")?;
    let path = scratch.path().join("base.apk");
    fs::write(&path, b"abc")?;

    verify_file_sha256(&path, &ABC_SHA256, 3)?;
    Ok(())
}

#[test]
fn a_file_of_another_size_or_digest_is_rejected() -> Result<(), TestError> {
    let scratch = ScratchDirectory::new("verify-mismatch")?;
    let path = scratch.path().join("base.apk");
    fs::write(&path, b"abd")?;

    assert!(matches!(
        verify_file_sha256(&path, &ABC_SHA256, 4),
        Err(VerifyError::SizeMismatch {
            expected: 4,
            actual: 3
        })
    ));
    assert!(matches!(
        verify_file_sha256(&path, &ABC_SHA256, 3),
        Err(VerifyError::DigestMismatch)
    ));
    assert!(matches!(
        verify_file_sha256(&scratch.path().join("missing.apk"), &ABC_SHA256, 3),
        Err(VerifyError::Open(_))
    ));
    Ok(())
}

#[test]
fn a_file_that_is_not_a_zip_archive_is_rejected_as_an_archive() -> Result<(), TestError> {
    let scratch = ScratchDirectory::new("extract-not-zip")?;
    let path = scratch.path().join("base.apk");
    fs::write(&path, b"plain text")?;

    let result = extract_from_apk_file(&path);

    assert!(matches!(result, Err(ExtractError::Archive(_))));
    Ok(())
}

#[test]
fn an_empty_zip_without_dex_entries_yields_unsupported_archive() -> Result<(), TestError> {
    let scratch = ScratchDirectory::new("extract-unsupported")?;
    let path = scratch.path().join("base.apk");
    fs::write(&path, EMPTY_ZIP)?;

    let result = extract_from_apk_file(&path);

    assert!(matches!(result, Err(ExtractError::UnsupportedArchive)));
    Ok(())
}

#[test]
fn a_synthetic_apk_with_obfuscated_key_in_dex_extracts_and_validates() -> Result<(), TestError> {
    let (ca_pem, leaf_pem, leaf_cert_der, leaf_key_der) = generate_ca_and_leaf(NOT_AFTER_UNIX)?;
    let table: [u8; 256] = core::array::from_fn(|index| {
        let byte = u8::try_from(index).unwrap_or(0);
        byte.wrapping_mul(37).wrapping_add(11)
    });
    let key_pem = format_pem("PRIVATE KEY", &leaf_key_der);
    let ciphertext = encrypt_identity_key(
        &leaf_pem,
        &ca_pem,
        &table,
        key_pem.as_bytes(),
        TestSelfMixRead::OncePerStep,
    );
    let dex = build_synthetic_dex(
        &[leaf_pem.as_bytes(), ca_pem.as_bytes()],
        &[&table, &ciphertext],
    );
    let apk = build_stored_zip(&[("classes.dex", &dex)]);

    let scratch = ScratchDirectory::new("extract-dex-round-trip")?;
    let path = scratch.path().join("base.apk");
    fs::write(&path, apk)?;

    let extracted = extract_from_apk_file(&path)?;

    assert_eq!(extracted.certificate_der(), leaf_cert_der.as_slice());
    assert_eq!(extracted.private_key_pkcs8_der(), leaf_key_der.as_slice());
    assert_eq!(extracted.not_after_unix(), NOT_AFTER_UNIX);
    Ok(())
}

#[test]
fn a_key_schedule_that_rereads_the_mixed_byte_per_slot_extracts_and_validates()
-> Result<(), TestError> {
    let (ca_pem, leaf_pem, leaf_cert_der, leaf_key_der) = generate_ca_and_leaf(NOT_AFTER_UNIX)?;
    let table: [u8; 256] = core::array::from_fn(|index| {
        let byte = u8::try_from(index).unwrap_or(0);
        byte.wrapping_mul(91).wrapping_add(7)
    });
    let key_pem = format_pem("PRIVATE KEY", &leaf_key_der);
    let ciphertext = encrypt_identity_key(
        &leaf_pem,
        &ca_pem,
        &table,
        key_pem.as_bytes(),
        TestSelfMixRead::PerSlot,
    );
    assert_ne!(
        ciphertext,
        encrypt_identity_key(
            &leaf_pem,
            &ca_pem,
            &table,
            key_pem.as_bytes(),
            TestSelfMixRead::OncePerStep,
        )
    );
    let dex = build_synthetic_dex(
        &[leaf_pem.as_bytes(), ca_pem.as_bytes()],
        &[&table, &ciphertext],
    );
    let apk = build_stored_zip(&[("classes.dex", &dex)]);

    let scratch = ScratchDirectory::new("extract-dex-per-slot")?;
    let path = scratch.path().join("base.apk");
    fs::write(&path, apk)?;

    let extracted = extract_from_apk_file(&path)?;

    assert_eq!(extracted.certificate_der(), leaf_cert_der.as_slice());
    assert_eq!(extracted.private_key_pkcs8_der(), leaf_key_der.as_slice());
    Ok(())
}

#[test]
fn a_synthetic_apk_with_corrupted_ciphertext_is_rejected() -> Result<(), TestError> {
    let (ca_pem, leaf_pem, _, leaf_key_der) = generate_ca_and_leaf(NOT_AFTER_UNIX)?;
    let table = [0x5a_u8; 256];
    let key_pem = format_pem("PRIVATE KEY", &leaf_key_der);
    let mut ciphertext = encrypt_identity_key(
        &leaf_pem,
        &ca_pem,
        &table,
        key_pem.as_bytes(),
        TestSelfMixRead::OncePerStep,
    );
    ciphertext[0] ^= 0xff;
    let dex = build_synthetic_dex(
        &[leaf_pem.as_bytes(), ca_pem.as_bytes()],
        &[&table, &ciphertext],
    );
    let apk = build_stored_zip(&[("classes2.dex", &dex)]);

    let scratch = ScratchDirectory::new("extract-dex-corrupt")?;
    let path = scratch.path().join("base.apk");
    fs::write(&path, apk)?;

    let result = extract_from_apk_file(&path);

    assert!(matches!(result, Err(ExtractError::UnsupportedArchive)));
    Ok(())
}

#[test]
fn a_synthetic_apk_with_mismatched_key_is_rejected() -> Result<(), TestError> {
    let (ca_pem, leaf_pem, _, _) = generate_ca_and_leaf(NOT_AFTER_UNIX)?;
    let other = generate_test_identity(NOT_AFTER_UNIX)?;
    let table = [0x33_u8; 256];
    let key_pem = format_pem("PRIVATE KEY", &other.private_key_pkcs8_der);
    let ciphertext = encrypt_identity_key(
        &leaf_pem,
        &ca_pem,
        &table,
        key_pem.as_bytes(),
        TestSelfMixRead::OncePerStep,
    );
    let dex = build_synthetic_dex(
        &[leaf_pem.as_bytes(), ca_pem.as_bytes()],
        &[&table, &ciphertext],
    );
    let apk = build_stored_zip(&[("classes.dex", &dex)]);

    let scratch = ScratchDirectory::new("extract-dex-mismatch")?;
    let path = scratch.path().join("base.apk");
    fs::write(&path, apk)?;

    let result = extract_from_apk_file(&path);

    assert!(matches!(result, Err(ExtractError::UnsupportedArchive)));
    Ok(())
}

fn build_signed_cert(
    serial: u8,
    issuer: x509_cert::name::Name,
    subject: x509_cert::name::Name,
    public_key: &[u8],
    validity: x509_cert::time::Validity,
    extensions: Option<Vec<x509_cert::ext::Extension>>,
    signer: &ring::signature::EcdsaKeyPair,
) -> Result<Vec<u8>, TestError> {
    use der::asn1::{BitString, ObjectIdentifier};
    use der::{Any, Encode};
    use ring::rand::SystemRandom;
    use x509_cert::serial_number::SerialNumber;
    use x509_cert::spki::{AlgorithmIdentifierOwned, SubjectPublicKeyInfoOwned};
    use x509_cert::{Certificate, TbsCertificate, Version};

    const ECDSA_WITH_SHA256: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.4.3.2");
    const EC_PUBLIC_KEY: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.2.1");
    const PRIME256V1: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.3.1.7");

    let random = SystemRandom::new();
    let sig_alg = AlgorithmIdentifierOwned {
        oid: ECDSA_WITH_SHA256,
        parameters: None,
    };
    let tbs = TbsCertificate {
        version: Version::V3,
        serial_number: SerialNumber::new(&[serial])?,
        signature: sig_alg.clone(),
        issuer,
        validity,
        subject,
        subject_public_key_info: SubjectPublicKeyInfoOwned {
            algorithm: AlgorithmIdentifierOwned {
                oid: EC_PUBLIC_KEY,
                parameters: Some(Any::encode_from(&PRIME256V1)?),
            },
            subject_public_key: BitString::from_bytes(public_key)?,
        },
        issuer_unique_id: None,
        subject_unique_id: None,
        extensions,
    };
    let signature = signer.sign(&random, &tbs.to_der()?)?;
    Ok(Certificate {
        tbs_certificate: tbs,
        signature_algorithm: sig_alg,
        signature: BitString::from_bytes(signature.as_ref())?,
    }
    .to_der()?)
}

fn generate_ca_and_leaf(
    not_after_unix: u64,
) -> Result<(String, String, Vec<u8>, Vec<u8>), TestError> {
    use der::asn1::{
        GeneralizedTime, ObjectIdentifier, OctetString, SetOfVec, UtcTime, Utf8StringRef,
    };
    use der::{Any, Encode};
    use ring::rand::SystemRandom;
    use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
    use std::time::Duration;
    use x509_cert::attr::AttributeTypeAndValue;
    use x509_cert::ext::Extension;
    use x509_cert::ext::pkix::BasicConstraints;
    use x509_cert::name::{Name, RelativeDistinguishedName};
    use x509_cert::time::{Time, Validity};

    const OID_CN: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.4.3");
    const OID_BC: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.29.19");

    let make_name = |cn: &str| -> Result<Name, TestError> {
        let value = Any::encode_from(&Utf8StringRef::new(cn)?)?;
        let mut set = SetOfVec::new();
        set.insert(AttributeTypeAndValue { oid: OID_CN, value })?;
        Ok(x509_cert::name::RdnSequence(vec![
            RelativeDistinguishedName(set),
        ]))
    };

    let random = SystemRandom::new();
    let ca_pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &random)?;
    let ca_pair =
        EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, ca_pkcs8.as_ref(), &random)?;
    let leaf_pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &random)?;
    let leaf_pair = EcdsaKeyPair::from_pkcs8(
        &ECDSA_P256_SHA256_ASN1_SIGNING,
        leaf_pkcs8.as_ref(),
        &random,
    )?;

    let ca_name = make_name("Google Automotive Link")?;
    let leaf_name = make_name("CarService")?;
    let bc_ext = Extension {
        extn_id: OID_BC,
        critical: true,
        extn_value: OctetString::new(
            BasicConstraints {
                ca: true,
                path_len_constraint: None,
            }
            .to_der()?,
        )?,
    };
    let validity = Validity {
        not_before: Time::UtcTime(UtcTime::from_unix_duration(Duration::from_secs(
            1_700_000_000,
        ))?),
        not_after: Time::GeneralTime(GeneralizedTime::from_unix_duration(Duration::from_secs(
            not_after_unix,
        ))?),
    };

    let ca_der = build_signed_cert(
        1,
        ca_name.clone(),
        ca_name.clone(),
        ca_pair.public_key().as_ref(),
        validity,
        Some(vec![bc_ext]),
        &ca_pair,
    )?;
    let leaf_der = build_signed_cert(
        2,
        ca_name,
        leaf_name,
        leaf_pair.public_key().as_ref(),
        validity,
        None,
        &ca_pair,
    )?;

    Ok((
        format_pem("CERTIFICATE", &ca_der),
        format_pem("CERTIFICATE", &leaf_der),
        leaf_der,
        leaf_pkcs8.as_ref().to_vec(),
    ))
}

fn format_pem(label: &str, der: &[u8]) -> String {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    let encoded = STANDARD.encode(der);
    let mut pem = format!("-----BEGIN {label}-----\n");
    for chunk in encoded.as_bytes().chunks(64) {
        pem.push_str(std::str::from_utf8(chunk).unwrap_or(""));
        pem.push('\n');
    }
    pem.push_str("-----END ");
    pem.push_str(label);
    pem.push_str("-----\n");
    pem
}

#[derive(Clone, Copy)]
enum TestSelfMixRead {
    OncePerStep,
    PerSlot,
}

fn encrypt_identity_key(
    leaf_pem: &str,
    ca_pem: &str,
    table: &[u8; 256],
    plaintext: &[u8],
    self_mix_read: TestSelfMixRead,
) -> Vec<u8> {
    let mut state = [0_u8; 48];
    for input in [leaf_pem.as_bytes(), ca_pem.as_bytes()] {
        for &byte in input {
            for (index, slot) in state.iter_mut().enumerate() {
                *slot = slot.rotate_left(1).wrapping_add(33) ^ table[index] ^ byte;
            }
        }
    }
    for _ in 0..7 {
        for source in 0..48 {
            let step_byte = state[source];
            for index in 0..48 {
                let byte = match self_mix_read {
                    TestSelfMixRead::OncePerStep => step_byte,
                    TestSelfMixRead::PerSlot => state[source],
                };
                state[index] = state[index].rotate_left(1).wrapping_add(33) ^ table[index] ^ byte;
            }
        }
    }
    let key: [u8; 32] = state[..32].try_into().unwrap_or([0; 32]);
    let iv: [u8; 16] = state[32..48].try_into().unwrap_or([0; 16]);
    aes256_cbc_encrypt_pkcs7(&key, &iv, plaintext)
}

fn aes256_cbc_encrypt_pkcs7(key: &[u8; 32], iv: &[u8; 16], plaintext: &[u8]) -> Vec<u8> {
    let sbox = build_test_sbox();
    let round_keys = expand_test_key(key, &sbox);
    let pad = 16 - (plaintext.len() % 16);
    let pad_byte = u8::try_from(pad).unwrap_or(16);
    let mut padded = plaintext.to_vec();
    padded.resize(plaintext.len() + pad, pad_byte);
    let mut out = Vec::with_capacity(padded.len());
    let mut prev = *iv;
    for chunk in padded.as_chunks::<16>().0 {
        let mut block = [0_u8; 16];
        for (index, slot) in block.iter_mut().enumerate() {
            *slot = chunk[index] ^ prev[index];
        }
        encrypt_test_block(&round_keys, &sbox, &mut block);
        out.extend_from_slice(&block);
        prev = block;
    }
    out
}

fn test_gmul(mut left: u8, mut right: u8) -> u8 {
    let mut product = 0;
    while right != 0 {
        if right & 1 != 0 {
            product ^= left;
        }
        let carry = left & 0x80 != 0;
        left <<= 1;
        if carry {
            left ^= 0x1b;
        }
        right >>= 1;
    }
    product
}

fn build_test_sbox() -> [u8; 256] {
    let mut table = [0_u8; 256];
    for (index, slot) in table.iter_mut().enumerate() {
        let value = u8::try_from(index).unwrap_or(0);
        let mut inv = 1_u8;
        let mut base = value;
        let mut exp = 254_u8;
        while exp != 0 {
            if exp & 1 != 0 {
                inv = test_gmul(inv, base);
            }
            base = test_gmul(base, base);
            exp >>= 1;
        }
        *slot = inv
            ^ inv.rotate_left(1)
            ^ inv.rotate_left(2)
            ^ inv.rotate_left(3)
            ^ inv.rotate_left(4)
            ^ 0x63;
    }
    table
}

fn expand_test_key(key: &[u8; 32], sbox: &[u8; 256]) -> [[u8; 16]; 15] {
    let mut words = [[0_u8; 4]; 60];
    for (index, chunk) in key.as_chunks::<4>().0.iter().enumerate() {
        words[index] = *chunk;
    }
    let mut rcon = 1_u8;
    for index in 8..60 {
        let mut word = words[index - 1];
        if index % 8 == 0 {
            word.rotate_left(1);
            for byte in &mut word {
                *byte = sbox[usize::from(*byte)];
            }
            word[0] ^= rcon;
            rcon = test_gmul(rcon, 2);
        } else if index % 8 == 4 {
            for byte in &mut word {
                *byte = sbox[usize::from(*byte)];
            }
        }
        for byte_index in 0..4 {
            word[byte_index] ^= words[index - 8][byte_index];
        }
        words[index] = word;
    }
    let mut round_keys = [[0_u8; 16]; 15];
    for (round, rk) in round_keys.iter_mut().enumerate() {
        for word_offset in 0..4 {
            rk[word_offset * 4..(word_offset + 1) * 4]
                .copy_from_slice(&words[round * 4 + word_offset]);
        }
    }
    round_keys
}

fn encrypt_test_block(round_keys: &[[u8; 16]; 15], sbox: &[u8; 256], state: &mut [u8; 16]) {
    let [first_round_key, rest_round_keys @ ..] = round_keys;
    for (slot, rk) in state.iter_mut().zip(first_round_key) {
        *slot ^= *rk;
    }
    for (offset, round_key) in rest_round_keys.iter().enumerate() {
        for byte in state.iter_mut() {
            *byte = sbox[usize::from(*byte)];
        }
        let original = *state;
        for (index, slot) in state.iter_mut().enumerate() {
            let row = index % 4;
            let col = index / 4;
            let src_col = (col + row) % 4;
            *slot = original[row + 4 * src_col];
        }
        if offset + 1 < rest_round_keys.len() {
            for col in state.as_chunks_mut::<4>().0 {
                let [a0, a1, a2, a3] = *col;
                col[0] = test_gmul(a0, 2) ^ test_gmul(a1, 3) ^ a2 ^ a3;
                col[1] = a0 ^ test_gmul(a1, 2) ^ test_gmul(a2, 3) ^ a3;
                col[2] = a0 ^ a1 ^ test_gmul(a2, 2) ^ test_gmul(a3, 3);
                col[3] = test_gmul(a0, 3) ^ a1 ^ a2 ^ test_gmul(a3, 2);
            }
        }
        for (slot, rk) in state.iter_mut().zip(round_key) {
            *slot ^= *rk;
        }
    }
}

fn build_synthetic_dex(strings: &[&[u8]], byte_arrays: &[&[u8]]) -> Vec<u8> {
    let mut dex = vec![0_u8; 112];
    dex[..8].copy_from_slice(b"dex\n035\0");

    let string_ids_off = dex.len();
    dex.resize(string_ids_off + strings.len() * 4, 0);

    let class_defs_off = dex.len();
    dex.resize(class_defs_off + 32, 0);

    for (index, text) in strings.iter().enumerate() {
        let data_off = u32::try_from(dex.len()).unwrap_or(0);
        dex[string_ids_off + index * 4..string_ids_off + (index + 1) * 4]
            .copy_from_slice(&data_off.to_le_bytes());
        write_uleb128(&mut dex, u32::try_from(text.len()).unwrap_or(0));
        dex.extend_from_slice(text);
        dex.push(0);
    }

    while !dex.len().is_multiple_of(4) {
        dex.push(0);
    }
    let code_off = dex.len();
    let mut insns: Vec<u16> = Vec::new();
    let mut patch_positions = Vec::new();
    for _ in byte_arrays {
        patch_positions.push(insns.len());
        insns.push(0x0026);
        insns.push(0);
        insns.push(0);
    }
    insns.push(0x000e);
    for (array_index, data) in byte_arrays.iter().enumerate() {
        if !insns.len().is_multiple_of(2) {
            insns.push(0);
        }
        let payload_unit = insns.len();
        let instr_unit = patch_positions[array_index];
        let rel = u32::try_from(payload_unit - instr_unit).unwrap_or(0);
        let rel_bytes = rel.to_le_bytes();
        insns[instr_unit + 1] = u16::from_le_bytes([rel_bytes[0], rel_bytes[1]]);
        insns[instr_unit + 2] = u16::from_le_bytes([rel_bytes[2], rel_bytes[3]]);

        insns.push(0x0300);
        insns.push(1);
        let size_bytes = u32::try_from(data.len()).unwrap_or(0).to_le_bytes();
        insns.push(u16::from_le_bytes([size_bytes[0], size_bytes[1]]));
        insns.push(u16::from_le_bytes([size_bytes[2], size_bytes[3]]));
        for pair in data.chunks(2) {
            let lo = pair[0];
            let hi = pair.get(1).copied().unwrap_or(0);
            insns.push(u16::from_le_bytes([lo, hi]));
        }
    }

    dex.extend_from_slice(&[0_u8; 12]);
    let insns_size = u32::try_from(insns.len()).unwrap_or(0);
    dex.extend_from_slice(&insns_size.to_le_bytes());
    for unit in insns {
        dex.extend_from_slice(&unit.to_le_bytes());
    }

    let class_data_off = dex.len();
    write_uleb128(&mut dex, 0);
    write_uleb128(&mut dex, 0);
    write_uleb128(&mut dex, 1);
    write_uleb128(&mut dex, 0);
    write_uleb128(&mut dex, 0);
    write_uleb128(&mut dex, 0);
    write_uleb128(&mut dex, u32::try_from(code_off).unwrap_or(0));

    let class_data_u32 = u32::try_from(class_data_off).unwrap_or(0);
    dex[class_defs_off + 24..class_defs_off + 28].copy_from_slice(&class_data_u32.to_le_bytes());

    let file_size = u32::try_from(dex.len()).unwrap_or(0);
    dex[32..36].copy_from_slice(&file_size.to_le_bytes());
    let str_count = u32::try_from(strings.len()).unwrap_or(0);
    dex[56..60].copy_from_slice(&str_count.to_le_bytes());
    let str_off = u32::try_from(string_ids_off).unwrap_or(0);
    dex[60..64].copy_from_slice(&str_off.to_le_bytes());
    dex[96..100].copy_from_slice(&1_u32.to_le_bytes());
    let cls_off = u32::try_from(class_defs_off).unwrap_or(0);
    dex[100..104].copy_from_slice(&cls_off.to_le_bytes());

    dex
}

fn write_uleb128(out: &mut Vec<u8>, mut value: u32) {
    loop {
        let mut byte = u8::try_from(value & 0x7f).unwrap_or(0);
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

fn build_stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = Vec::new();
    let mut central = Vec::new();
    for &(name, data) in entries {
        let local_offset = u32::try_from(zip.len()).unwrap_or(0);
        let name_len = u16::try_from(name.len()).unwrap_or(0);
        let data_len = u32::try_from(data.len()).unwrap_or(0);

        zip.extend_from_slice(&0x0403_4b50_u32.to_le_bytes());
        zip.extend_from_slice(&20_u16.to_le_bytes());
        zip.extend_from_slice(&0_u16.to_le_bytes());
        zip.extend_from_slice(&0_u16.to_le_bytes());
        zip.extend_from_slice(&[0_u8; 8]);
        zip.extend_from_slice(&data_len.to_le_bytes());
        zip.extend_from_slice(&data_len.to_le_bytes());
        zip.extend_from_slice(&name_len.to_le_bytes());
        zip.extend_from_slice(&0_u16.to_le_bytes());
        zip.extend_from_slice(name.as_bytes());
        zip.extend_from_slice(data);

        central.extend_from_slice(&0x0201_4b50_u32.to_le_bytes());
        central.extend_from_slice(&20_u16.to_le_bytes());
        central.extend_from_slice(&20_u16.to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes());
        central.extend_from_slice(&[0_u8; 8]);
        central.extend_from_slice(&data_len.to_le_bytes());
        central.extend_from_slice(&data_len.to_le_bytes());
        central.extend_from_slice(&name_len.to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes());
        central.extend_from_slice(&0_u16.to_le_bytes());
        central.extend_from_slice(&0_u32.to_le_bytes());
        central.extend_from_slice(&local_offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let cd_offset = u32::try_from(zip.len()).unwrap_or(0);
    let cd_size = u32::try_from(central.len()).unwrap_or(0);
    let count = u16::try_from(entries.len()).unwrap_or(0);
    zip.extend_from_slice(&central);

    zip.extend_from_slice(&0x0605_4b50_u32.to_le_bytes());
    zip.extend_from_slice(&0_u16.to_le_bytes());
    zip.extend_from_slice(&0_u16.to_le_bytes());
    zip.extend_from_slice(&count.to_le_bytes());
    zip.extend_from_slice(&count.to_le_bytes());
    zip.extend_from_slice(&cd_size.to_le_bytes());
    zip.extend_from_slice(&cd_offset.to_le_bytes());
    zip.extend_from_slice(&0_u16.to_le_bytes());
    zip
}
