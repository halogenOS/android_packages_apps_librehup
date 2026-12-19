// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;

use librehup_aap_control::Error as ControlError;
use librehup_aap_input::{GeometryError, TouchError};
use librehup_aap_media::{MediaError, VideoError};

use crate::VehicleServiceError;

#[test]
fn a_wrapper_names_its_own_operation_and_returns_the_inner_error_as_source() {
    let Err(overflow) = u8::try_from(u16::MAX) else {
        panic!("u16::MAX fits into u8");
    };
    let control = || ControlError::TimestampOutOfRange(overflow);
    let video = || VideoError::Stream(MediaError::TimestampNotRepresentable(overflow));
    let touch = || TouchError::Geometry(GeometryError::EmptyFrame);
    let cases: [(&dyn StdError, String); 4] = [
        (
            &VehicleServiceError::Control(control()),
            control().to_string(),
        ),
        (&VehicleServiceError::Video(video()), video().to_string()),
        (&VehicleServiceError::Touch(touch()), touch().to_string()),
        (&touch(), GeometryError::EmptyFrame.to_string()),
    ];
    for (wrapper, inner) in cases {
        assert_eq!(
            wrapper.source().map(ToString::to_string),
            Some(inner.clone())
        );
        assert_ne!(wrapper.to_string(), inner);
    }
}
