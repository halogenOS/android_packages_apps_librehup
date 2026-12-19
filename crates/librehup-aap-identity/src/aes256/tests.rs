// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use super::{BLOCK_BYTES, DecryptError, decrypt_cbc, decrypt_cbc_pkcs7};

const NIST_KEY: [u8; 32] = [
    0x60, 0x3d, 0xeb, 0x10, 0x15, 0xca, 0x71, 0xbe, 0x2b, 0x73, 0xae, 0xf0, 0x85, 0x7d, 0x77, 0x81,
    0x1f, 0x35, 0x2c, 0x07, 0x3b, 0x61, 0x08, 0xd7, 0x2d, 0x98, 0x10, 0xa3, 0x09, 0x14, 0xdf, 0xf4,
];
const NIST_IV: [u8; BLOCK_BYTES] = [
    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f,
];
const NIST_CIPHERTEXT: [[u8; BLOCK_BYTES]; 4] = [
    [
        0xf5, 0x8c, 0x4c, 0x04, 0xd6, 0xe5, 0xf1, 0xba, 0x77, 0x9e, 0xab, 0xfb, 0x5f, 0x7b, 0xfb,
        0xd6,
    ],
    [
        0x9c, 0xfc, 0x4e, 0x96, 0x7e, 0xdb, 0x80, 0x8d, 0x67, 0x9f, 0x77, 0x7b, 0xc6, 0x70, 0x2c,
        0x7d,
    ],
    [
        0x39, 0xf2, 0x33, 0x69, 0xa9, 0xd9, 0xba, 0xcf, 0xa5, 0x30, 0xe2, 0x63, 0x04, 0x23, 0x14,
        0x61,
    ],
    [
        0xb2, 0xeb, 0x05, 0xe2, 0xc3, 0x9b, 0xe9, 0xfc, 0xda, 0x6c, 0x19, 0x07, 0x8c, 0x6a, 0x9d,
        0x1b,
    ],
];
const NIST_PLAINTEXT: [[u8; BLOCK_BYTES]; 4] = [
    [
        0x6b, 0xc1, 0xbe, 0xe2, 0x2e, 0x40, 0x9f, 0x96, 0xe9, 0x3d, 0x7e, 0x11, 0x73, 0x93, 0x17,
        0x2a,
    ],
    [
        0xae, 0x2d, 0x8a, 0x57, 0x1e, 0x03, 0xac, 0x9c, 0x9e, 0xb7, 0x6f, 0xac, 0x45, 0xaf, 0x8e,
        0x51,
    ],
    [
        0x30, 0xc8, 0x1c, 0x46, 0xa3, 0x5c, 0xe4, 0x11, 0xe5, 0xfb, 0xc1, 0x19, 0x1a, 0x0a, 0x52,
        0xef,
    ],
    [
        0xf6, 0x9f, 0x24, 0x45, 0xdf, 0x4f, 0x9b, 0x17, 0xad, 0x2b, 0x41, 0x7b, 0xe6, 0x6c, 0x37,
        0x10,
    ],
];

fn xor_blocks(blocks: [[u8; BLOCK_BYTES]; 3]) -> [u8; BLOCK_BYTES] {
    blocks
        .into_iter()
        .fold([0; BLOCK_BYTES], |mut result, block| {
            for (byte, other) in result.iter_mut().zip(block) {
                *byte ^= other;
            }
            result
        })
}

fn first_nist_block_decrypting_to(wanted: [u8; BLOCK_BYTES]) -> [u8; BLOCK_BYTES] {
    xor_blocks([NIST_IV, NIST_PLAINTEXT[0], wanted])
}

#[test]
fn cbc_decryption_reproduces_the_nist_sp_800_38a_aes256_vectors() -> Result<(), DecryptError> {
    let plaintext = decrypt_cbc(&NIST_KEY, &NIST_IV, NIST_CIPHERTEXT.as_flattened())?;

    assert_eq!(plaintext.as_slice(), NIST_PLAINTEXT.as_flattened());
    Ok(())
}

#[test]
fn pkcs7_padding_is_removed_from_the_last_block() -> Result<(), DecryptError> {
    let wanted = *b"ten bytes!\x06\x06\x06\x06\x06\x06";
    let iv = first_nist_block_decrypting_to(wanted);

    let plaintext = decrypt_cbc_pkcs7(&NIST_KEY, &iv, &NIST_CIPHERTEXT[0])?;

    assert_eq!(plaintext.as_slice(), b"ten bytes!");
    Ok(())
}

#[test]
fn a_full_padding_block_leaves_the_blocks_before_it() -> Result<(), DecryptError> {
    let iv = first_nist_block_decrypting_to([16; BLOCK_BYTES]);

    let plaintext = decrypt_cbc_pkcs7(&NIST_KEY, &iv, &NIST_CIPHERTEXT[0])?;

    assert!(plaintext.is_empty());
    Ok(())
}

#[test]
fn padding_bytes_that_disagree_with_the_last_byte_are_rejected() {
    let iv = first_nist_block_decrypting_to(*b"twelve bytes\x05\x04\x04\x04");

    let result = decrypt_cbc_pkcs7(&NIST_KEY, &iv, &NIST_CIPHERTEXT[0]);

    assert_eq!(result.err(), Some(DecryptError::InvalidPadding));
}

#[test]
fn a_zero_or_oversized_padding_length_is_rejected() {
    for last_byte in [0, 17, 0xff] {
        let mut wanted = [last_byte; BLOCK_BYTES];
        wanted[0] = b'x';
        let iv = first_nist_block_decrypting_to(wanted);

        let result = decrypt_cbc_pkcs7(&NIST_KEY, &iv, &NIST_CIPHERTEXT[0]);

        assert_eq!(result.err(), Some(DecryptError::InvalidPadding));
    }
}

#[test]
fn ciphertext_that_does_not_fill_whole_blocks_is_rejected() {
    let ciphertext = &NIST_CIPHERTEXT.as_flattened()[..BLOCK_BYTES + 3];

    let result = decrypt_cbc_pkcs7(&NIST_KEY, &NIST_IV, ciphertext);

    assert_eq!(
        result.err(),
        Some(DecryptError::PartialBlock {
            length: BLOCK_BYTES + 3
        })
    );
}

#[test]
fn empty_ciphertext_is_rejected() {
    let result = decrypt_cbc_pkcs7(&NIST_KEY, &NIST_IV, &[]);

    assert_eq!(result.err(), Some(DecryptError::EmptyCiphertext));
}
