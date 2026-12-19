// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CertificateFailure {
    NetworkUnreachable,
    HttpStatus(u16),
    MetadataUnverified,
    DownloadUnverified,
    SignerMismatch,
    ExtractionUnsupported,
    LocalStorage,
    Internal,
}
