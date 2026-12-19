// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::num::TryFromIntError;

use ring::error::{KeyRejected, Unspecified};

#[derive(Debug)]
pub enum CertificateError {
    GenerateKey(Unspecified),
    LoadKey(KeyRejected),
    GenerateSerialNumber(Unspecified),
    EncodeToBeSigned(TryFromIntError),
    Sign(Unspecified),
    EncodeCertificate(TryFromIntError),
}

impl Display for CertificateError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::GenerateKey(_) => "cannot generate the ECDSA P-256 key pair",
            Self::LoadKey(_) => "cannot load the generated ECDSA P-256 key pair",
            Self::GenerateSerialNumber(_) => "cannot generate the certificate serial number",
            Self::EncodeToBeSigned(_) => "cannot encode the certificate contents to sign",
            Self::Sign(_) => "cannot sign the certificate",
            Self::EncodeCertificate(_) => "cannot encode the signed certificate",
        })
    }
}

impl StdError for CertificateError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::GenerateKey(error) | Self::GenerateSerialNumber(error) | Self::Sign(error) => {
                Some(error)
            }
            Self::LoadKey(error) => Some(error),
            Self::EncodeToBeSigned(error) | Self::EncodeCertificate(error) => Some(error),
        }
    }
}
