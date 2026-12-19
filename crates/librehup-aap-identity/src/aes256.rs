// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use zeroize::Zeroizing;

const BLOCK_BYTES: usize = 16;
const ROUNDS: usize = 14;
const KEY_WORDS: usize = 8;
const WORD_BYTES: usize = 4;
const BLOCK_WORDS: usize = BLOCK_BYTES / WORD_BYTES;
const ROUND_KEY_WORDS: usize = BLOCK_WORDS * (ROUNDS + 1);

type Block = [u8; BLOCK_BYTES];
type Word = [u8; WORD_BYTES];
type RoundKeys = [Block; ROUNDS + 1];

const REDUCTION: u8 = 0x1b;
const AFFINE_CONSTANT: u8 = 0x63;
const INVERSE_AFFINE_CONSTANT: u8 = 0x05;
const SUBSTITUTION: [u8; 256] = build_substitution_table();
const INVERSE_SUBSTITUTION: [u8; 256] = build_inverse_substitution_table();

#[derive(Debug, PartialEq, Eq)]
pub enum DecryptError {
    EmptyCiphertext,
    PartialBlock { length: usize },
    InvalidPadding,
}

impl Display for DecryptError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyCiphertext => formatter.write_str("the ciphertext is empty"),
            Self::PartialBlock { length } => write!(
                formatter,
                "the ciphertext length {length} is not a multiple of the {BLOCK_BYTES}-byte block"
            ),
            Self::InvalidPadding => formatter.write_str("the decrypted PKCS#7 padding is invalid"),
        }
    }
}

impl StdError for DecryptError {}

/// # Errors
/// Rejects empty ciphertext, ciphertext that does not fill whole blocks and invalid padding.
pub fn decrypt_cbc_pkcs7(
    key: &[u8; 32],
    iv: &[u8; BLOCK_BYTES],
    ciphertext: &[u8],
) -> Result<Zeroizing<Vec<u8>>, DecryptError> {
    let mut plaintext = decrypt_cbc(key, iv, ciphertext)?;
    let unpadded_length = unpadded_length(&plaintext)?;
    plaintext.truncate(unpadded_length);
    Ok(plaintext)
}

fn decrypt_cbc(
    key: &[u8; 32],
    iv: &[u8; BLOCK_BYTES],
    ciphertext: &[u8],
) -> Result<Zeroizing<Vec<u8>>, DecryptError> {
    if ciphertext.is_empty() {
        return Err(DecryptError::EmptyCiphertext);
    }
    let (blocks, remainder) = ciphertext.as_chunks::<BLOCK_BYTES>();
    if !remainder.is_empty() {
        return Err(DecryptError::PartialBlock {
            length: ciphertext.len(),
        });
    }
    let round_keys = expand_key(key);
    let mut plaintext = Zeroizing::new(Vec::with_capacity(ciphertext.len()));
    let mut previous = iv;
    for block in blocks {
        let mut state = Zeroizing::new(*block);
        decrypt_block(&round_keys, &mut state);
        xor_into(&mut state, previous);
        plaintext.extend_from_slice(state.as_slice());
        previous = block;
    }
    Ok(plaintext)
}

fn unpadded_length(plaintext: &[u8]) -> Result<usize, DecryptError> {
    let pad = plaintext
        .last()
        .copied()
        .ok_or(DecryptError::InvalidPadding)?;
    let pad_length = usize::from(pad);
    if pad_length == 0 || pad_length > BLOCK_BYTES {
        return Err(DecryptError::InvalidPadding);
    }
    let unpadded_length = plaintext
        .len()
        .checked_sub(pad_length)
        .ok_or(DecryptError::InvalidPadding)?;
    plaintext
        .get(unpadded_length..)
        .is_some_and(|padding| padding.iter().all(|byte| *byte == pad))
        .then_some(unpadded_length)
        .ok_or(DecryptError::InvalidPadding)
}

fn expand_key(key: &[u8; 32]) -> Zeroizing<RoundKeys> {
    let mut words = Zeroizing::new([[0; WORD_BYTES]; ROUND_KEY_WORDS]);
    for (word, key_word) in words.iter_mut().zip(key.as_chunks::<WORD_BYTES>().0) {
        *word = *key_word;
    }
    let mut round_constant = 1;
    for index in KEY_WORDS..ROUND_KEY_WORDS {
        let mut word = Zeroizing::new(words[index - 1]);
        if index % KEY_WORDS == 0 {
            word.rotate_left(1);
            substitute_word(&mut word);
            word[0] ^= round_constant;
            round_constant = multiply(round_constant, 2);
        } else if index % KEY_WORDS == BLOCK_WORDS {
            substitute_word(&mut word);
        }
        xor_into(&mut word, &words[index - KEY_WORDS]);
        words[index] = *word;
    }
    let mut round_keys = Zeroizing::new([[0; BLOCK_BYTES]; ROUNDS + 1]);
    for (round_key, round_words) in round_keys
        .iter_mut()
        .zip(words.as_chunks::<BLOCK_WORDS>().0)
    {
        for (column, word) in round_key
            .as_chunks_mut::<WORD_BYTES>()
            .0
            .iter_mut()
            .zip(round_words)
        {
            *column = *word;
        }
    }
    round_keys
}

fn substitute_word(word: &mut Word) {
    for byte in word {
        *byte = SUBSTITUTION[usize::from(*byte)];
    }
}

fn decrypt_block(round_keys: &RoundKeys, state: &mut Block) {
    let [first_round_key, middle_round_keys @ .., last_round_key] = round_keys;
    xor_into(state, last_round_key);
    for round_key in middle_round_keys.iter().rev() {
        inverse_shift_rows(state);
        inverse_substitute_bytes(state);
        xor_into(state, round_key);
        inverse_mix_columns(state);
    }
    inverse_shift_rows(state);
    inverse_substitute_bytes(state);
    xor_into(state, first_round_key);
}

fn inverse_shift_rows(state: &mut Block) {
    state.swap(9, 13);
    state.swap(5, 9);
    state.swap(1, 5);
    state.swap(2, 10);
    state.swap(6, 14);
    state.swap(3, 7);
    state.swap(7, 11);
    state.swap(11, 15);
}

fn inverse_substitute_bytes(state: &mut Block) {
    for byte in state {
        *byte = INVERSE_SUBSTITUTION[usize::from(*byte)];
    }
}

fn inverse_mix_columns(state: &mut Block) {
    for column in state.as_chunks_mut::<WORD_BYTES>().0 {
        let [a0, a1, a2, a3] = *column;
        *column = [
            multiply(a0, 14) ^ multiply(a1, 11) ^ multiply(a2, 13) ^ multiply(a3, 9),
            multiply(a0, 9) ^ multiply(a1, 14) ^ multiply(a2, 11) ^ multiply(a3, 13),
            multiply(a0, 13) ^ multiply(a1, 9) ^ multiply(a2, 14) ^ multiply(a3, 11),
            multiply(a0, 11) ^ multiply(a1, 13) ^ multiply(a2, 9) ^ multiply(a3, 14),
        ];
    }
}

fn xor_into<const N: usize>(target: &mut [u8; N], other: &[u8; N]) {
    for (byte, other_byte) in target.iter_mut().zip(other) {
        *byte ^= other_byte;
    }
}

const fn multiply(mut left: u8, mut right: u8) -> u8 {
    let mut product = 0;
    while right != 0 {
        if right & 1 != 0 {
            product ^= left;
        }
        let carries = left & 0x80 != 0;
        left <<= 1;
        if carries {
            left ^= REDUCTION;
        }
        right >>= 1;
    }
    product
}

const fn multiplicative_inverse(value: u8) -> u8 {
    let mut result = 1;
    let mut base = value;
    let mut exponent: u8 = 254;
    while exponent != 0 {
        if exponent & 1 != 0 {
            result = multiply(result, base);
        }
        base = multiply(base, base);
        exponent >>= 1;
    }
    result
}

const fn build_substitution_table() -> [u8; 256] {
    let mut table = [0; 256];
    let mut index = 0;
    let mut value: u8 = 0;
    while index < table.len() {
        let inverse = multiplicative_inverse(value);
        table[index] = inverse
            ^ inverse.rotate_left(1)
            ^ inverse.rotate_left(2)
            ^ inverse.rotate_left(3)
            ^ inverse.rotate_left(4)
            ^ AFFINE_CONSTANT;
        index += 1;
        value = value.wrapping_add(1);
    }
    table
}

const fn build_inverse_substitution_table() -> [u8; 256] {
    let mut table = [0; 256];
    let mut index = 0;
    let mut value: u8 = 0;
    while index < table.len() {
        let affine_inverse = value.rotate_left(1)
            ^ value.rotate_left(3)
            ^ value.rotate_left(6)
            ^ INVERSE_AFFINE_CONSTANT;
        table[index] = multiplicative_inverse(affine_inverse);
        index += 1;
        value = value.wrapping_add(1);
    }
    table
}

#[cfg(test)]
mod tests;
