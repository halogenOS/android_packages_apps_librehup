// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;

use crate::{MediaError, VideoError};

#[test]
fn a_wrapper_names_its_own_operation_and_returns_the_inner_error_as_source() {
    let Err(overflow) = u8::try_from(u16::MAX) else {
        panic!("u16::MAX fits into u8");
    };
    let stream = || MediaError::TimestampNotRepresentable(overflow);
    let wrapper = VideoError::Stream(stream());
    assert_eq!(
        wrapper.source().map(ToString::to_string),
        Some(stream().to_string())
    );
    assert_ne!(wrapper.to_string(), stream().to_string());
}
