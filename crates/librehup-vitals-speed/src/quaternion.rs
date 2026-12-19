// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::f64::consts::{PI, TAU};
use std::ops::Mul;

use crate::matrix3::Matrix3;
use crate::vector::Vector3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Quaternion {
    v: Vector3,
    w: f64,
}

const SMALL_SINE: f64 = 1e-12;

impl Quaternion {
    pub(crate) const IDENTITY: Self = Self {
        v: Vector3::ZERO,
        w: 1.0,
    };

    pub(crate) fn inverse(self) -> Self {
        Self {
            v: self.v * -1.0,
            w: self.w,
        }
    }

    pub(crate) fn turned_by(self, rotation: Vector3) -> Self {
        let angle = rotation.length();
        if angle == 0.0 {
            return self;
        }
        let half = angle / 2.0;
        self * Self {
            v: rotation * (half.sin() / angle),
            w: half.cos(),
        }
    }

    pub(crate) fn matrix(self) -> Matrix3 {
        let Vector3 { x, y, z } = self.v;
        let w = self.w;
        Matrix3::new(
            Vector3::new(
                1.0 - 2.0 * (y * y + z * z),
                2.0 * (x * y - z * w),
                2.0 * (x * z + y * w),
            ),
            Vector3::new(
                2.0 * (x * y + z * w),
                1.0 - 2.0 * (x * x + z * z),
                2.0 * (y * z - x * w),
            ),
            Vector3::new(
                2.0 * (x * z - y * w),
                2.0 * (y * z + x * w),
                1.0 - 2.0 * (x * x + y * y),
            ),
        )
    }

    pub(crate) fn rotation_vector(self) -> Vector3 {
        let sine = self.v.length();
        if sine < SMALL_SINE {
            return self.v * 2.0;
        }
        let angle = 2.0 * sine.atan2(self.w);
        let angle = if angle > PI { angle - TAU } else { angle };
        self.v * (angle / sine)
    }
}

impl Mul for Quaternion {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        Self {
            v: other.v * self.w + self.v * other.w + self.v.cross(other.v),
            w: self.w * other.w - self.v.dot(other.v),
        }
    }
}
