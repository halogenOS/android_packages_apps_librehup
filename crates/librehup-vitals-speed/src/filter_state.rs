// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::array;
use std::f64::consts::PI;
use std::time::Duration;

use crate::device_sample::DeviceSample;
use crate::error_state::{Block, Covariance, STATE_SIZE};
use crate::gear_log::Travel;
use crate::low_pass::approached;
use crate::matrix3::Matrix3;
use crate::reading_step::ReadingStep;
use crate::time::Moment;
use crate::vector::{Vector2, Vector3};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FilterState {
    pub at: Moment,
    pub attitude: Matrix3,
    pub velocity: Vector2,
    pub heading: Option<f64>,
    pub accelerometer_bias: Vector3,
    pub gyroscope_bias: Vector3,
    pub scale: f64,
    pub lever_arm: Vector3,
    pub offset: f64,
    pub speedometer_scale: f64,
    pub sideslip: f64,
    pub covariance: Covariance,
    pub turn_rate: f64,
    pub level_turn_rate: Vector2,
    pub force: Vector3,
    pub acceleration: f64,
    pub calibrations: u32,
    pub forward_axis: Option<Vector3>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct VehicleMotion {
    pub forward: f64,
    pub sideways: f64,
    pub velocity: Vector2,
    pub cos: f64,
    pub sin: f64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct VehicleAxes {
    pub up: Vector3,
    pub ahead: Vector3,
}

struct StartSpreads {
    tilt: f64,
    speed: f64,
    heading: f64,
}

const AT_REST: StartSpreads = StartSpreads {
    tilt: 0.05,
    speed: 0.02,
    heading: 0.0,
};
const MOVING: StartSpreads = StartSpreads {
    tilt: 0.02,
    speed: 0.3,
    heading: 0.05,
};

const NEAR_VERTICAL: f64 = 0.9;
const YAW_SPREAD: f64 = 0.01;
const ACCELEROMETER_BIAS_SPREAD: f64 = 0.2;
const GYROSCOPE_BIAS_SPREAD: f64 = 0.003;
const SCALE_SPREAD: f64 = 0.05;
const SPEEDOMETER_SCALE_SPREAD: f64 = 0.03;
pub(crate) const LEVER_ARM_PRIOR: Vector3 = Vector3::new(1.5, 0.0, 0.4);
pub(crate) const LEVER_ARM_SPREAD: Vector3 = Vector3::new(1.0, 0.5, 0.3);
const SPEEDOMETER_SCALE_PRIOR: f64 = 1.03;
const SIDESLIP_PRIOR: f64 = 0.005;
const SIDESLIP_PRIOR_SPREAD: f64 = 0.003;
pub(crate) const HEADING_SPEED: f64 = 2.0;
const TRAVEL_SPREAD: f64 = 0.05;
const TURN_GROWTH: f64 = 5.0;
const TURN_SMOOTHING: Duration = Duration::from_millis(100);
const ACCELERATION_SMOOTHING: Duration = Duration::from_millis(80);
const SLOW_SPEED: f64 = 0.3;
const ATTITUDE_WALK: f64 = 2e-7;
const VELOCITY_WALK: f64 = 0.03 * 0.03;
const ACCELEROMETER_BIAS_WALK: f64 = 1e-6;
const GYROSCOPE_BIAS_WALK: f64 = 1e-11;
const SCALE_WALK: f64 = 1e-7;
const LEVER_ARM_WALK: f64 = 1e-6;
const SPEEDOMETER_SCALE_WALK: f64 = 1e-8;
const SIDESLIP_WALK: f64 = 1e-11;

impl Block {
    const fn walk(self, headed: bool) -> f64 {
        match self {
            Self::Attitude => ATTITUDE_WALK,
            Self::Velocity => VELOCITY_WALK,
            Self::Heading => {
                if headed {
                    ATTITUDE_WALK
                } else {
                    0.0
                }
            }
            Self::AccelerometerBias => ACCELEROMETER_BIAS_WALK,
            Self::GyroscopeBias => GYROSCOPE_BIAS_WALK,
            Self::Scale => SCALE_WALK,
            Self::LeverArm => LEVER_ARM_WALK,
            Self::Offset => 0.0,
            Self::SpeedometerScale => SPEEDOMETER_SCALE_WALK,
            Self::Sideslip => SIDESLIP_WALK,
        }
    }
}

impl FilterState {
    pub(crate) fn at_rest(
        at: Moment,
        force: Vector3,
        gyroscope_bias: Vector3,
        step: ReadingStep,
    ) -> Self {
        let up = force.direction();
        let guess = if up.x.abs() < NEAR_VERTICAL {
            Vector3::new(1.0, 0.0, 0.0)
        } else {
            Vector3::new(0.0, 1.0, 0.0)
        };
        let axes = VehicleAxes {
            up,
            ahead: guess.across(up).direction(),
        };
        let started = Self::started(at, axes, &start_covariance(step, &AT_REST));
        Self {
            gyroscope_bias,
            ..started
        }
    }

    pub(crate) fn moving(
        at: Moment,
        axes: VehicleAxes,
        speed: f64,
        acceleration: f64,
        step: ReadingStep,
    ) -> Self {
        let started = Self::started(at, axes, &start_covariance(step, &MOVING));
        Self {
            velocity: Vector2::new(speed, 0.0),
            heading: Some(0.0),
            acceleration,
            ..started
        }
    }

    fn started(at: Moment, axes: VehicleAxes, covariance: &Covariance) -> Self {
        Self {
            at,
            attitude: Matrix3::new(axes.ahead, axes.up.cross(axes.ahead), axes.up),
            velocity: Vector2::ZERO,
            heading: None,
            accelerometer_bias: Vector3::ZERO,
            gyroscope_bias: Vector3::ZERO,
            scale: 1.0,
            lever_arm: LEVER_ARM_PRIOR,
            offset: 0.0,
            speedometer_scale: SPEEDOMETER_SCALE_PRIOR,
            sideslip: SIDESLIP_PRIOR,
            covariance: *covariance,
            turn_rate: 0.0,
            level_turn_rate: Vector2::ZERO,
            force: Vector3::ZERO,
            acceleration: 0.0,
            calibrations: 0,
            forward_axis: None,
        }
    }

    pub(crate) fn motion(&self) -> VehicleMotion {
        let Some(heading) = self.heading else {
            let speed = self.velocity.length();
            return VehicleMotion {
                forward: speed,
                sideways: 0.0,
                velocity: Vector2::new(speed, 0.0),
                cos: 1.0,
                sin: 0.0,
            };
        };
        let (sin, cos) = heading.sin_cos();
        let Vector2 { x, y } = self.velocity;
        let ahead = cos * x + sin * y;
        let left = -sin * x + cos * y;
        let arm = self.lever_arm;
        VehicleMotion {
            forward: ahead + self.turn_rate * arm.y - self.level_turn_rate.y * arm.z,
            sideways: left - self.turn_rate * arm.x
                + self.level_turn_rate.x * arm.z
                + self.sideslip * self.turn_rate * ahead * ahead.abs(),
            velocity: Vector2::new(ahead, left),
            cos,
            sin,
        }
    }

    pub(crate) fn forward_speed(&self) -> f64 {
        self.motion().forward
    }

    pub(crate) fn horizontal_speed(&self) -> f64 {
        self.velocity.length()
    }

    pub(crate) fn road_factor(&self) -> f64 {
        self.forward_axis.map_or(1.0, |axis| {
            let rise = self.attitude.z.dot(axis);
            (1.0 - rise * rise).sqrt().recip()
        })
    }

    pub(crate) fn shown_speed(&self) -> f64 {
        self.scale * self.motion().forward.abs() * self.road_factor()
    }

    pub(crate) fn shown_acceleration(&self) -> f64 {
        self.scale * self.acceleration * self.road_factor()
    }

    pub(crate) fn fix_scale(&self) -> f64 {
        self.scale / self.speedometer_scale
    }

    pub(crate) fn turn_of_velocity(&self) -> Option<f64> {
        let squared_speed = self.velocity.squared_length();
        let Vector2 { x, y } = self.velocity;
        (squared_speed != 0.0).then(|| (x * self.force.y - y * self.force.x) / squared_speed)
    }

    pub(crate) fn is_finite(&self) -> bool {
        self.attitude.rows().into_iter().all(Vector3::is_finite)
            && self.velocity.is_finite()
            && self.heading.is_none_or(f64::is_finite)
            && self.accelerometer_bias.is_finite()
            && self.gyroscope_bias.is_finite()
            && [
                self.scale,
                self.offset,
                self.speedometer_scale,
                self.sideslip,
            ]
            .iter()
            .all(|value| value.is_finite())
            && self.lever_arm.is_finite()
            && self.covariance.is_finite()
            && self.turn_rate.is_finite()
            && self.level_turn_rate.is_finite()
            && self.force.is_finite()
            && self.acceleration.is_finite()
            && self.forward_axis.is_none_or(Vector3::is_finite)
    }

    pub(crate) fn propagated(
        &self,
        sample: &DeviceSample,
        hand_turn: Option<f64>,
        turn_against_travel: f64,
    ) -> Self {
        let step = sample.at - self.at;
        let rate = sample.rate - self.gyroscope_bias;
        let world_force = self.attitude * (sample.force - self.accelerometer_bias);
        let world_rate = self.attitude * rate;
        let turned =
            (self.heading).map(|heading| heading + hand_turn.unwrap_or(world_rate.z) * step);
        let steering = match hand_turn {
            Some(_) => Steering::ByHand,
            None => Steering::ByVehicle(turn_against_travel),
        };
        let next = Self {
            at: sample.at,
            attitude: self.attitude * Matrix3::rotation(rate * step),
            velocity: self.velocity + Vector2::new(world_force.x, world_force.y) * step,
            heading: turned,
            covariance: self.propagated_covariance(step, world_force, steering),
            turn_rate: approached(self.turn_rate, world_rate.z, step, TURN_SMOOTHING),
            level_turn_rate: turned.map_or(Vector2::ZERO, |heading| {
                approached(
                    self.level_turn_rate,
                    level_rates(heading, world_rate),
                    step,
                    TURN_SMOOTHING,
                )
            }),
            force: world_force,
            ..self.clone()
        };
        let forward = next.forward_acceleration(world_rate);
        Self {
            acceleration: approached(self.acceleration, forward, step, ACCELERATION_SMOOTHING),
            ..next
        }
    }

    fn propagated_covariance(
        &self,
        step: f64,
        world_force: Vector3,
        steering: Steering,
    ) -> Covariance {
        let attitude = self.attitude;
        let mut transition = Covariance::identity();
        transition.set_blocks(Block::Attitude, Block::GyroscopeBias, attitude * -step);
        let along_x = Vector3::new(0.0, world_force.z, -world_force.y) * step;
        let along_y = Vector3::new(-world_force.z, 0.0, world_force.x) * step;
        transition.set_block(Block::Velocity.at(0), Block::Attitude, along_x);
        transition.set_block(Block::Velocity.at(1), Block::Attitude, along_y);
        transition.set_block(
            Block::Velocity.at(0),
            Block::AccelerometerBias,
            attitude.x * -step,
        );
        transition.set_block(
            Block::Velocity.at(1),
            Block::AccelerometerBias,
            attitude.y * -step,
        );
        if self.heading.is_some() && matches!(steering, Steering::ByVehicle(_)) {
            transition.set_block(
                Block::Heading.index(),
                Block::GyroscopeBias,
                attitude.z * -step,
            );
        }
        let mut covariance = transition * self.covariance * transition.transposed();
        let headed = self.heading.is_some();
        for block in Block::ALL {
            for index in block.indices() {
                covariance[(index, index)] += block.walk(headed) * step;
            }
        }
        let heading = Block::Heading.index();
        if !headed {
            covariance.clear(heading);
            return covariance;
        }
        let yaw = Block::Attitude.at(2);
        covariance[(yaw, heading)] += ATTITUDE_WALK * step;
        covariance[(heading, yaw)] += ATTITUDE_WALK * step;
        if let Steering::ByVehicle(turn) = steering {
            covariance[(heading, heading)] += TURN_GROWTH * turn * turn * step;
        }
        covariance
    }

    fn forward_acceleration(&self, world_rate: Vector3) -> f64 {
        let motion = self.motion();
        let along = if self.heading.is_some() {
            motion.cos * self.force.x + motion.sin * self.force.y + world_rate.z * motion.velocity.y
        } else {
            (self.velocity.x * self.force.x + self.velocity.y * self.force.y)
                / self.velocity.length().max(SLOW_SPEED)
        };
        1.0_f64.copysign(motion.forward) * along
    }

    pub(crate) fn headed_along_travel(&self, travel: Option<Travel>) -> Self {
        let squared_speed = self.velocity.squared_length();
        let slope = Vector2::new(
            -self.velocity.y / squared_speed,
            self.velocity.x / squared_speed,
        );
        let (along_x, along_y) = (Block::Velocity.at(0), Block::Velocity.at(1));
        let row: [f64; STATE_SIZE] = array::from_fn(|index| {
            slope.x * self.covariance[(along_x, index)]
                + slope.y * self.covariance[(along_y, index)]
        });
        let variance = row[along_x] * slope.x
            + row[along_y] * slope.y
            + TRAVEL_SPREAD * TRAVEL_SPREAD / squared_speed;
        let reversed = if travel == Some(Travel::Backward) {
            PI
        } else {
            0.0
        };
        let heading = Block::Heading.index();
        let mut covariance = self.covariance;
        for (index, entry) in row.into_iter().enumerate() {
            covariance[(heading, index)] = entry;
            covariance[(index, heading)] = entry;
        }
        covariance[(heading, heading)] = variance;
        Self {
            heading: Some(self.velocity.y.atan2(self.velocity.x) + reversed),
            covariance,
            ..self.clone()
        }
    }

    pub(crate) fn without_heading(&self) -> Self {
        let mut covariance = self.covariance;
        covariance.clear(Block::Heading.index());
        Self {
            heading: None,
            covariance,
            ..self.clone()
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Steering {
    ByHand,
    ByVehicle(f64),
}

fn start_covariance(step: ReadingStep, spreads: &StartSpreads) -> Covariance {
    let mut spread = [0.0; STATE_SIZE];
    spread[Block::Attitude.at(0)] = spreads.tilt;
    spread[Block::Attitude.at(1)] = spreads.tilt;
    spread[Block::Attitude.at(2)] = YAW_SPREAD;
    spread[Block::Velocity.indices()].fill(spreads.speed);
    spread[Block::Heading.index()] = spreads.heading;
    spread[Block::AccelerometerBias.indices()].fill(ACCELEROMETER_BIAS_SPREAD);
    spread[Block::GyroscopeBias.indices()].fill(GYROSCOPE_BIAS_SPREAD);
    spread[Block::Scale.index()] = SCALE_SPREAD;
    spread[Block::LeverArm.indices()].copy_from_slice(&LEVER_ARM_SPREAD.axes());
    spread[Block::Offset.index()] = step.size() / 2.0;
    spread[Block::SpeedometerScale.index()] = SPEEDOMETER_SCALE_SPREAD;
    spread[Block::Sideslip.index()] = SIDESLIP_PRIOR_SPREAD;
    Covariance::diagonal(spread.map(|spread| spread * spread))
}

fn level_rates(heading: f64, world_rate: Vector3) -> Vector2 {
    let (sin, cos) = heading.sin_cos();
    Vector2::new(
        cos * world_rate.x + sin * world_rate.y,
        -sin * world_rate.x + cos * world_rate.y,
    )
}
