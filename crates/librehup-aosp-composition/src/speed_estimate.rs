// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use librehup_aosp_host::worker_result;
use librehup_ndk_motion::{MotionError, MotionSensing};
use librehup_projection_api::SessionId;
use librehup_vehicle_data::{Arrival, VehicleDataPublisher, VehicleDataSubscriber};
use librehup_vitals_speed::{
    DeviceMotion, FilterRun, SPEED_TRACK_PERIOD, SensorSwitch, SpeedEstimator,
};

use crate::inbox::Inbox;
use crate::worker::WorkerMessage;
use crate::{SpeedEstimateFailure, VehicleScreenFailure};

enum EstimateMessage {
    Vehicle(Arrival),
    Motion(Result<DeviceMotion, MotionError>),
    End,
}

impl From<Arrival> for EstimateMessage {
    fn from(arrival: Arrival) -> Self {
        Self::Vehicle(arrival)
    }
}

#[derive(Clone)]
struct EstimateFailures {
    id: SessionId,
    worker: Inbox<WorkerMessage>,
}

impl EstimateFailures {
    fn report(&self, failure: SpeedEstimateFailure) {
        self.worker.post(WorkerMessage::VehicleScreenFailed {
            id: self.id,
            failure: VehicleScreenFailure::SpeedEstimate(failure),
        });
    }

    fn report_filter(&self, run: FilterRun) {
        if run == FilterRun::StartedAgain {
            self.report(SpeedEstimateFailure::FilterStartedAgain);
        }
    }
}

pub(crate) struct SpeedEstimate {
    messages: Inbox<EstimateMessage>,
    thread: Option<JoinHandle<()>>,
}

impl SpeedEstimate {
    pub(crate) fn start(
        vehicle_data: &VehicleDataSubscriber,
        publisher: VehicleDataPublisher,
        id: SessionId,
        worker: Inbox<WorkerMessage>,
    ) -> Option<Self> {
        let failures = EstimateFailures { id, worker };
        let (messages, received) = Inbox::new();
        vehicle_data.forward_arrivals(messages.sender());
        let motion = messages.clone();
        let reported = failures.clone();
        let thread = thread::Builder::new()
            .name("speed estimate".to_owned())
            .spawn(move || {
                let estimated =
                    worker_result(|| estimate(&received, &motion, &publisher, &reported));
                publisher.publish_speed_track(None);
                if estimated.is_err() {
                    reported.report(SpeedEstimateFailure::Stopped);
                }
            });
        match thread {
            Ok(thread) => Some(Self {
                messages,
                thread: Some(thread),
            }),
            Err(error) => {
                failures.report(SpeedEstimateFailure::Start(error));
                None
            }
        }
    }
}

impl Drop for SpeedEstimate {
    fn drop(&mut self) {
        self.messages.post(EstimateMessage::End);
        if let Some(thread) = self.thread.take() {
            thread
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        }
    }
}

enum Wake {
    Message(EstimateMessage),
    Tick(Instant),
}

fn wait(received: &Receiver<EstimateMessage>, next_tick: Option<Instant>) -> Option<Wake> {
    let Some(tick) = next_tick else {
        return received.recv().ok().map(Wake::Message);
    };
    match received.recv_timeout(tick.saturating_duration_since(Instant::now())) {
        Ok(message) => Some(Wake::Message(message)),
        Err(RecvTimeoutError::Timeout) => Some(Wake::Tick(tick)),
        Err(RecvTimeoutError::Disconnected) => None,
    }
}

fn estimate(
    received: &Receiver<EstimateMessage>,
    motion: &Inbox<EstimateMessage>,
    publisher: &VehicleDataPublisher,
    failures: &EstimateFailures,
) {
    let mut estimator = SpeedEstimator::new(Instant::now());
    let mut sensing = None;
    let mut next_tick = None;
    while let Some(wake) = wait(received, next_tick) {
        let message = match wake {
            Wake::Tick(tick) => {
                publisher.publish_speed_track(estimator.publish(tick));
                next_tick = Some(Instant::now() + SPEED_TRACK_PERIOD);
                continue;
            }
            Wake::Message(message) => message,
        };
        match message {
            EstimateMessage::Vehicle(arrival) => {
                let followed = estimator.follow(&arrival);
                failures.report_filter(followed.filter);
                match followed.switch {
                    Some(SensorSwitch::On) => {
                        sensing = start_sensing(motion, failures);
                        next_tick = Some(Instant::now());
                    }
                    Some(SensorSwitch::Off) => {
                        drop(sensing.take());
                        next_tick = None;
                        publisher.publish_speed_track(None);
                    }
                    None => {}
                }
            }
            EstimateMessage::Motion(Ok(sample)) => failures.report_filter(estimator.sense(sample)),
            EstimateMessage::Motion(Err(error)) => {
                drop(sensing.take());
                failures.report(SpeedEstimateFailure::MotionSensors(error));
            }
            EstimateMessage::End => return,
        }
    }
}

fn start_sensing(
    motion: &Inbox<EstimateMessage>,
    failures: &EstimateFailures,
) -> Option<MotionSensing> {
    let samples = motion.clone();
    MotionSensing::start(move |sample| samples.post(EstimateMessage::Motion(sample)))
        .map_err(|error| failures.report(SpeedEstimateFailure::StartMotionSensors(error)))
        .ok()
}
