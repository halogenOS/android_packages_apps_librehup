// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use crate::matrix::Matrix;
use crate::matrix3::Matrix3;
use crate::vector::Vector3;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Block {
    Attitude,
    Velocity,
    Heading,
    AccelerometerBias,
    GyroscopeBias,
    Scale,
    LeverArm,
    Offset,
    SpeedometerScale,
    Sideslip,
}

impl Block {
    pub(crate) const ALL: [Self; 10] = [
        Self::Attitude,
        Self::Velocity,
        Self::Heading,
        Self::AccelerometerBias,
        Self::GyroscopeBias,
        Self::Scale,
        Self::LeverArm,
        Self::Offset,
        Self::SpeedometerScale,
        Self::Sideslip,
    ];

    pub(crate) const fn size(self) -> usize {
        match self {
            Self::Attitude | Self::AccelerometerBias | Self::GyroscopeBias | Self::LeverArm => 3,
            Self::Velocity => 2,
            Self::Heading
            | Self::Scale
            | Self::Offset
            | Self::SpeedometerScale
            | Self::Sideslip => 1,
        }
    }

    pub(crate) const fn start(self) -> usize {
        match self {
            Self::Attitude => 0,
            Self::Velocity => Self::Attitude.end(),
            Self::Heading => Self::Velocity.end(),
            Self::AccelerometerBias => Self::Heading.end(),
            Self::GyroscopeBias => Self::AccelerometerBias.end(),
            Self::Scale => Self::GyroscopeBias.end(),
            Self::LeverArm => Self::Scale.end(),
            Self::Offset => Self::LeverArm.end(),
            Self::SpeedometerScale => Self::Offset.end(),
            Self::Sideslip => Self::SpeedometerScale.end(),
        }
    }

    pub(crate) const fn end(self) -> usize {
        self.start() + self.size()
    }

    pub(crate) const fn at(self, offset: usize) -> usize {
        self.start() + offset
    }

    pub(crate) const fn index(self) -> usize {
        self.start()
    }

    pub(crate) fn indices(self) -> std::ops::Range<usize> {
        self.start()..self.end()
    }
}

pub(crate) const STATE_SIZE: usize = Block::Sideslip.end();

pub(crate) type Covariance = Matrix<STATE_SIZE, STATE_SIZE>;

pub(crate) type ErrorRow = Matrix<1, STATE_SIZE>;

impl<const R: usize> Matrix<R, STATE_SIZE> {
    pub(crate) fn set_block(&mut self, row: usize, block: Block, values: Vector3) {
        for (axis, value) in values.axes().into_iter().enumerate() {
            self[(row, block.at(axis))] = value;
        }
    }
}

impl Covariance {
    pub(crate) fn set_blocks(&mut self, rows: Block, columns: Block, block: Matrix3) {
        for (axis, values) in block.rows().into_iter().enumerate() {
            self.set_block(rows.at(axis), columns, values);
        }
    }

    pub(crate) fn clear(&mut self, index: usize) {
        for other in 0..STATE_SIZE {
            self[(index, other)] = 0.0;
            self[(other, index)] = 0.0;
        }
    }
}

pub(crate) fn error_row(write: impl FnOnce(&mut ErrorRow)) -> ErrorRow {
    let mut row = ErrorRow::ZERO;
    write(&mut row);
    row
}
