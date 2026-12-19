// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::ops::RangeInclusive;

use crate::error_state::{Block, ErrorRow, STATE_SIZE, error_row};
use crate::filter_state::FilterState;
use crate::matrix::Matrix;
use crate::matrix3::Matrix3;
use crate::measurement::Applied;
use crate::normal;
use crate::vector::{Vector2, Vector3};

const NEGLIGIBLE_VARIANCE: f64 = 1e-12;
const NEGLIGIBLE_PROBABILITY: f64 = 1e-9;
const DIRECTION_SPEED: f64 = 1e-6;
const SIDEWAYS_SPREAD: f64 = 0.05;
const SIDESLIP_SPREAD: f64 = 0.001;

pub(crate) struct ReadingModel {
    pub forward: f64,
    pub sensitivity: ErrorRow,
}

impl FilterState {
    pub(crate) fn corrected(&self, error: &Matrix<STATE_SIZE, 1>) -> Self {
        let entry = |index: usize| error[(index, 0)];
        let block =
            |block: Block| Vector3::new(entry(block.at(0)), entry(block.at(1)), entry(block.at(2)));
        Self {
            attitude: Matrix3::rotation(block(Block::Attitude)) * self.attitude,
            velocity: self.velocity
                + Vector2::new(entry(Block::Velocity.at(0)), entry(Block::Velocity.at(1))),
            heading: (self.heading).map(|heading| heading + entry(Block::Heading.index())),
            accelerometer_bias: self.accelerometer_bias + block(Block::AccelerometerBias),
            gyroscope_bias: self.gyroscope_bias + block(Block::GyroscopeBias),
            scale: self.scale + entry(Block::Scale.index()),
            lever_arm: self.lever_arm + block(Block::LeverArm),
            offset: self.offset + entry(Block::Offset.index()),
            speedometer_scale: self.speedometer_scale + entry(Block::SpeedometerScale.index()),
            sideslip: self.sideslip + entry(Block::Sideslip.index()),
            ..self.clone()
        }
    }

    pub(crate) fn updated<const M: usize>(
        &self,
        sensitivity: &Matrix<M, STATE_SIZE>,
        innovation: &Matrix<M, 1>,
        noise: &Matrix<M, M>,
    ) -> Self {
        let Some(conditioning) = self.covariance.conditioned_on(sensitivity, noise) else {
            return self.clone();
        };
        Self {
            covariance: conditioning.covariance,
            ..self.corrected(&(conditioning.gain * *innovation))
        }
    }

    pub(crate) fn updated_within(
        &self,
        sensitivity: &ErrorRow,
        predicted: f64,
        range: &RangeInclusive<f64>,
        noise_variance: f64,
    ) -> Applied {
        let cross_covariance = self.covariance * sensitivity.transposed();
        let predicted_variance = (*sensitivity * cross_covariance)[(0, 0)];
        if predicted_variance <= NEGLIGIBLE_VARIANCE {
            return Applied::reading(self.clone(), 1.0);
        }
        let total_variance = predicted_variance + noise_variance;
        let spread = total_variance.sqrt();
        let low = (range.start() - predicted) / spread;
        let high = (range.end() - predicted) / spread;
        let probability = normal::cumulative(high) - normal::cumulative(low);
        let likelihood = probability / normal::probability_within((high - low) / 2.0);
        if probability < NEGLIGIBLE_PROBABILITY {
            let width = range.end() - range.start();
            let middle = (range.start() + range.end()) / 2.0;
            let innovation = Matrix::column([middle - predicted]);
            let noise = Matrix::diagonal([width * width / 12.0 + noise_variance]);
            return Applied::reading(self.updated(sensitivity, &innovation, &noise), likelihood);
        }
        let low_density = normal::density(low);
        let high_density = normal::density(high);
        let mean_shift = predicted_variance / spread * (low_density - high_density) / probability;
        let shrink = (high * high_density - low * low_density) / probability
            + ((high_density - low_density) / probability).powi(2);
        let posterior_variance =
            predicted_variance - predicted_variance * predicted_variance / total_variance * shrink;
        let outer = cross_covariance * cross_covariance.transposed();
        let change = (posterior_variance - predicted_variance) / predicted_variance.powi(2);
        let state = Self {
            covariance: (self.covariance + outer * change).symmetrized(),
            ..self.corrected(&(cross_covariance * (mean_shift / predicted_variance)))
        };
        Applied::reading(state, likelihood)
    }

    pub(crate) fn reading_model(&self) -> ReadingModel {
        let motion = self.motion();
        let signed = self.scale * 1.0_f64.copysign(motion.forward);
        let sensitivity = error_row(|row| {
            if self.heading.is_some() {
                row[(0, Block::Velocity.at(0))] = signed * motion.cos;
                row[(0, Block::Velocity.at(1))] = signed * motion.sin;
                row[(0, Block::Heading.index())] = signed * motion.velocity.y;
                row[(0, Block::LeverArm.at(1))] = signed * self.turn_rate;
                row[(0, Block::LeverArm.at(2))] = -signed * self.level_turn_rate.y;
                row.set_block(
                    0,
                    Block::GyroscopeBias,
                    self.attitude.z * (-signed * self.lever_arm.y),
                );
            } else {
                let speed = self.velocity.length().max(DIRECTION_SPEED);
                row[(0, Block::Velocity.at(0))] = self.scale * self.velocity.x / speed;
                row[(0, Block::Velocity.at(1))] = self.scale * self.velocity.y / speed;
            }
            row[(0, Block::Scale.index())] = motion.forward.abs();
        });
        ReadingModel {
            forward: motion.forward,
            sensitivity,
        }
    }

    pub(crate) fn without_sideways_motion(&self) -> Self {
        let motion = self.motion();
        let ahead = motion.velocity.x;
        let turn = self.turn_rate;
        let slip = 2.0 * self.sideslip * turn * ahead.abs();
        let sensitivity = error_row(|row| {
            row[(0, Block::Velocity.at(0))] = -motion.sin + slip * motion.cos;
            row[(0, Block::Velocity.at(1))] = motion.cos + slip * motion.sin;
            row[(0, Block::Heading.index())] = -ahead + slip * motion.velocity.y;
            row[(0, Block::LeverArm.at(0))] = -turn;
            row[(0, Block::LeverArm.at(2))] = self.level_turn_rate.x;
            row[(0, Block::Sideslip.index())] = turn * ahead * ahead.abs();
            row.set_block(0, Block::GyroscopeBias, self.attitude.z * self.lever_arm.x);
        });
        let spread = SIDEWAYS_SPREAD + SIDESLIP_SPREAD * ahead.abs() * (turn * ahead).abs();
        self.updated(
            &sensitivity,
            &Matrix::column([-motion.sideways]),
            &Matrix::diagonal([spread * spread]),
        )
    }
}

#[cfg(test)]
mod tests;
