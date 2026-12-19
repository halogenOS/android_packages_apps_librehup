// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::ops::{Add, Mul};

use crate::vector::Vector3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Matrix3 {
    pub x: Vector3,
    pub y: Vector3,
    pub z: Vector3,
}

const SMALL_ANGLE: f64 = 1e-12;

impl Matrix3 {
    pub(crate) const ZERO: Self = Self::new(Vector3::ZERO, Vector3::ZERO, Vector3::ZERO);
    pub(crate) const IDENTITY: Self = Self::new(
        Vector3::new(1.0, 0.0, 0.0),
        Vector3::new(0.0, 1.0, 0.0),
        Vector3::new(0.0, 0.0, 1.0),
    );

    pub(crate) const fn new(x: Vector3, y: Vector3, z: Vector3) -> Self {
        Self { x, y, z }
    }

    pub(crate) const fn rows(self) -> [Vector3; 3] {
        [self.x, self.y, self.z]
    }

    pub(crate) fn outer(left: Vector3, right: Vector3) -> Self {
        Self::new(right * left.x, right * left.y, right * left.z)
    }

    pub(crate) const fn diagonal(entries: Vector3) -> Self {
        Self::new(
            Vector3::new(entries.x, 0.0, 0.0),
            Vector3::new(0.0, entries.y, 0.0),
            Vector3::new(0.0, 0.0, entries.z),
        )
    }

    pub(crate) const fn cross_of(vector: Vector3) -> Self {
        Self::new(
            Vector3::new(0.0, -vector.z, vector.y),
            Vector3::new(vector.z, 0.0, -vector.x),
            Vector3::new(-vector.y, vector.x, 0.0),
        )
    }

    pub(crate) fn rotation(rotation: Vector3) -> Self {
        let angle = rotation.length();
        if angle < SMALL_ANGLE {
            return Self::IDENTITY + Self::cross_of(rotation);
        }
        let axis = Self::cross_of(rotation / angle);
        Self::IDENTITY + axis * angle.sin() + axis * axis * (1.0 - angle.cos())
    }

    pub(crate) fn transposed(self) -> Self {
        let Self { x, y, z } = self;
        Self::new(
            Vector3::new(x.x, y.x, z.x),
            Vector3::new(x.y, y.y, z.y),
            Vector3::new(x.z, y.z, z.z),
        )
    }

    pub(crate) fn inverse(self) -> Option<Self> {
        let Self { x, y, z } = self;
        let determinant = x.dot(y.cross(z));
        if determinant == 0.0 || !determinant.is_finite() {
            return None;
        }
        Some(Self::new(y.cross(z), z.cross(x), x.cross(y)).transposed() * determinant.recip())
    }
}

impl Mul<Vector3> for Matrix3 {
    type Output = Vector3;

    fn mul(self, vector: Vector3) -> Vector3 {
        Vector3::new(self.x.dot(vector), self.y.dot(vector), self.z.dot(vector))
    }
}

impl Mul<f64> for Matrix3 {
    type Output = Self;

    fn mul(self, factor: f64) -> Self {
        Self::new(self.x * factor, self.y * factor, self.z * factor)
    }
}

impl Mul for Matrix3 {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        let columns = other.transposed();
        Self::new(columns * self.x, columns * self.y, columns * self.z)
    }
}

impl Add for Matrix3 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}
