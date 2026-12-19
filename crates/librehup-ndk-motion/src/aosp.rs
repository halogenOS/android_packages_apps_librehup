// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::io::{self, PipeReader, PipeWriter};
use std::os::fd::AsRawFd;
use std::os::raw::c_int;
use std::ptr::{self, NonNull};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use librehup_vitals_speed::{DeviceMotion, MOTION_SAMPLING_PERIOD};
use ndk_sys::{
    ALOOPER_EVENT_INPUT, ALOOPER_POLL_ERROR, ALOOPER_PREPARE_ALLOW_NON_CALLBACKS,
    ASENSOR_TYPE_ACCELEROMETER, ASENSOR_TYPE_GYROSCOPE, ASensorEvent, ASensorEventQueue,
    ASensorManager,
};
use rustix::time::ClockId;

use crate::clock::{ClockReading, SensorClock};

const STOP_IDENT: c_int = 1;
const SENSOR_IDENT: c_int = 2;
const NO_BATCHING_US: i64 = 0;
const EVENTS_PER_READ: usize = 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MotionSensor {
    Accelerometer,
    Gyroscope,
}

impl MotionSensor {
    const ALL: [Self; 2] = [Self::Accelerometer, Self::Gyroscope];

    const fn sensor_type(self) -> c_int {
        match self {
            Self::Accelerometer => ASENSOR_TYPE_ACCELEROMETER,
            Self::Gyroscope => ASENSOR_TYPE_GYROSCOPE,
        }
    }

    fn of_type(sensor_type: c_int) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|sensor| sensor.sensor_type() == sensor_type)
    }

    const fn motion(self, at: Instant, [x, y, z]: [f64; 3]) -> DeviceMotion {
        match self {
            Self::Accelerometer => DeviceMotion::SpecificForce { at, x, y, z },
            Self::Gyroscope => DeviceMotion::TurnRate { at, x, y, z },
        }
    }
}

#[derive(Debug)]
pub enum MotionError {
    Looper,
    StopSignal,
    EventQueue,
    SamplingPeriod,
    Register { sensor: MotionSensor, status: c_int },
    BootClock,
    Poll,
    Events(isize),
}

impl Display for MotionError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Looper => formatter.write_str("cannot prepare the looper of the motion sensors"),
            Self::StopSignal => {
                formatter.write_str("cannot watch the stop signal of the motion sensors")
            }
            Self::EventQueue => {
                formatter.write_str("cannot create the event queue of the motion sensors")
            }
            Self::SamplingPeriod => formatter
                .write_str("the sampling period of the motion sensors has no microsecond count"),
            Self::Register { sensor, status } => {
                write!(
                    formatter,
                    "cannot register the {sensor:?} for motion samples, status {status}"
                )
            }
            Self::BootClock => formatter.write_str("cannot read the time since boot"),
            Self::Poll => formatter.write_str("cannot wait for motion samples"),
            Self::Events(status) => {
                write!(formatter, "cannot read motion samples, status {status}")
            }
        }
    }
}

impl Error for MotionError {}

#[derive(Debug)]
pub struct MotionSensing {
    stop: Option<PipeWriter>,
    thread: Option<JoinHandle<()>>,
}

impl MotionSensing {
    /// # Errors
    /// Returns an error when the thread or its stop signal cannot start.
    pub fn start(
        mut deliver: impl FnMut(Result<DeviceMotion, MotionError>) + Send + 'static,
    ) -> io::Result<Self> {
        let (stopped, stop) = io::pipe()?;
        let thread = thread::Builder::new()
            .name("device motion".to_owned())
            .spawn(move || {
                if let Err(failure) = sense(&stopped, &mut deliver) {
                    deliver(Err(failure));
                }
            })?;
        Ok(Self {
            stop: Some(stop),
            thread: Some(thread),
        })
    }
}

impl Drop for MotionSensing {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            thread
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        }
    }
}

struct EventQueue {
    manager: NonNull<ASensorManager>,
    queue: NonNull<ASensorEventQueue>,
}

impl Drop for EventQueue {
    fn drop(&mut self) {
        // SAFETY: The queue was created by this manager and is destroyed only here, once. The
        // NDK offers no other way to release it.
        let status = unsafe {
            ndk_sys::ASensorManager_destroyEventQueue(self.manager.as_ptr(), self.queue.as_ptr())
        };
        if status != 0 {
            log::warn!("cannot destroy the event queue of the motion sensors, status {status}");
        }
    }
}

fn sense(
    stopped: &PipeReader,
    deliver: &mut impl FnMut(Result<DeviceMotion, MotionError>),
) -> Result<(), MotionError> {
    let options =
        c_int::try_from(ALOOPER_PREPARE_ALLOW_NON_CALLBACKS).map_err(|_| MotionError::Looper)?;
    // SAFETY: Preparing the looper of this thread is the only way to wait for sensor events in
    // the NDK. Polling a descriptor and an event queue without callbacks needs the looper to
    // allow non-callbacks. The looper lives as long as this thread, which never hands it out.
    let looper = unsafe { ndk_sys::ALooper_prepare(options) };
    if looper.is_null() {
        return Err(MotionError::Looper);
    }
    let input = c_int::try_from(ALOOPER_EVENT_INPUT).map_err(|_| MotionError::StopSignal)?;
    // SAFETY: The looper belongs to this thread, and the descriptor stays open until this
    // function returns, after which this thread polls no more. Without a callback the data
    // pointer is never read.
    let added = unsafe {
        ndk_sys::ALooper_addFd(
            looper,
            stopped.as_raw_fd(),
            STOP_IDENT,
            input,
            None,
            ptr::null_mut(),
        )
    };
    if added != 1 {
        return Err(MotionError::StopSignal);
    }
    // SAFETY: A null package name asks the sensor service to attribute the app op to the
    // packages of the calling user, as frameworks/base/native/android/sensor.cpp documents. The
    // manager returned is a process-wide instance that is never freed.
    let manager = unsafe { ndk_sys::ASensorManager_getInstanceForPackage(ptr::null()) };
    let manager = NonNull::new(manager).ok_or(MotionError::EventQueue)?;
    // SAFETY: The manager and the looper are valid for the life of this thread; without a
    // callback the data pointer is never read.
    let queue = unsafe {
        ndk_sys::ASensorManager_createEventQueue(
            manager.as_ptr(),
            looper,
            SENSOR_IDENT,
            None,
            ptr::null_mut(),
        )
    };
    let queue = EventQueue {
        manager,
        queue: NonNull::new(queue).ok_or(MotionError::EventQueue)?,
    };
    register(&queue)?;
    let mut clock = SensorClock::new(read_clocks).ok_or(MotionError::BootClock)?;
    loop {
        // SAFETY: The looper of this thread was prepared above; null output pointers ask for
        // nothing back.
        let ident = unsafe {
            ndk_sys::ALooper_pollOnce(-1, ptr::null_mut(), ptr::null_mut(), ptr::null_mut())
        };
        match ident {
            STOP_IDENT => return Ok(()),
            SENSOR_IDENT => deliver_events(&queue, &mut clock, deliver)?,
            ALOOPER_POLL_ERROR => return Err(MotionError::Poll),
            _woken_or_callback => {}
        }
    }
}

fn register(queue: &EventQueue) -> Result<(), MotionError> {
    let period = i32::try_from(MOTION_SAMPLING_PERIOD.as_micros())
        .map_err(|_| MotionError::SamplingPeriod)?;
    for sensor in MotionSensor::ALL {
        // SAFETY: The manager is the valid process-wide instance.
        let found = unsafe {
            ndk_sys::ASensorManager_getDefaultSensor(queue.manager.as_ptr(), sensor.sensor_type())
        };
        if found.is_null() {
            continue;
        }
        // SAFETY: The queue is valid until dropped, and the sensor belongs to its manager.
        let status = unsafe {
            ndk_sys::ASensorEventQueue_registerSensor(
                queue.queue.as_ptr(),
                found,
                period,
                NO_BATCHING_US,
            )
        };
        if status < 0 {
            return Err(MotionError::Register { sensor, status });
        }
    }
    Ok(())
}

fn deliver_events(
    queue: &EventQueue,
    clock: &mut SensorClock<impl FnMut() -> Option<ClockReading>>,
    deliver: &mut impl FnMut(Result<DeviceMotion, MotionError>),
) -> Result<(), MotionError> {
    // SAFETY: ASensorEvent is plain data of integers and floats, for which all zero bytes are a
    // valid value.
    let mut events: [ASensorEvent; EVENTS_PER_READ] = unsafe { std::mem::zeroed() };
    loop {
        // SAFETY: The queue is valid until dropped, and the buffer holds the count of events
        // passed.
        let read = unsafe {
            ndk_sys::ASensorEventQueue_getEvents(
                queue.queue.as_ptr(),
                events.as_mut_ptr(),
                events.len(),
            )
        };
        let count = usize::try_from(read).map_err(|_| MotionError::Events(read))?;
        if count == 0 {
            return Ok(());
        }
        for event in events.iter().take(count) {
            let Some(sensor) = MotionSensor::of_type(event.type_) else {
                continue;
            };
            let Some(at) = u64::try_from(event.timestamp)
                .ok()
                .and_then(|nanoseconds| clock.instant_at(Duration::from_nanos(nanoseconds)))
            else {
                log::warn!(
                    "skips a motion sample whose time of {} ns has no monotonic time",
                    event.timestamp
                );
                continue;
            };
            // SAFETY: Every member of the union is plain data, so its first floats hold a value
            // for every event; for the accelerometer and the gyroscope they are the three axes.
            let axes = unsafe { event.__bindgen_anon_1.__bindgen_anon_1.data };
            let [x, y, z, ..] = axes.map(f64::from);
            deliver(Ok(sensor.motion(at, [x, y, z])));
        }
    }
}

fn read_clocks() -> Option<ClockReading> {
    let before = Instant::now();
    let boot = Duration::try_from(rustix::time::clock_gettime(ClockId::Boottime)).ok()?;
    Some(ClockReading {
        before,
        boot,
        after: Instant::now(),
    })
}
