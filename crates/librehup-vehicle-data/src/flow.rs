// SPDX-License-Identifier: GPL-3.0-only
use std::fmt::{self, Debug, Formatter};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Instant;

use crate::latest::LatestVehicleData;
use crate::{Daylight, Sensor, SensorAvailability, SensorValues, SpeedTrack, VehicleData};

type Wake = dyn Fn() + Send + Sync;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum VehicleDataState {
    #[default]
    NothingSent,
    Latest(VehicleData),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VehicleReadings {
    pub daylight: Option<Daylight>,
    pub vitals: VehicleDataState,
    pub speed_track: Option<SpeedTrack>,
}

#[must_use]
pub fn vehicle_data_flow() -> (VehicleDataPublisher, VehicleDataSubscriber) {
    let published = Published::default();
    let subscriber = VehicleDataSubscriber {
        published: published.clone(),
        seen: None,
    };
    (VehicleDataPublisher { published }, subscriber)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arrival {
    pub at: Instant,
    pub message: VehicleMessage,
}

#[derive(Clone, Debug, PartialEq)]
pub enum VehicleMessage {
    Values(SensorValues),
    Availability {
        sensor: Sensor,
        availability: SensorAvailability,
    },
}

#[derive(Debug, Default)]
struct Edition {
    number: u64,
    latest: LatestVehicleData,
    forwards: Forwards,
}

type Forward = Box<dyn FnMut(&Arrival) -> bool + Send>;

#[derive(Default)]
struct Forwards(Vec<Forward>);

impl Forwards {
    fn deliver(&mut self, arrival: &Arrival) {
        self.0.retain_mut(|forward| forward(arrival));
    }
}

impl Debug for Forwards {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} forwards", self.0.len())
    }
}

#[derive(Default)]
struct Shared {
    edition: Mutex<Edition>,
    wakes: Mutex<Vec<Weak<Wake>>>,
}

#[derive(Clone, Default)]
struct Published(Arc<Shared>);

impl Published {
    fn with<R>(&self, change: impl FnOnce(&mut Edition) -> R) -> R {
        change(&mut lock(&self.0.edition))
    }

    fn change(&self, change: impl FnOnce(&mut Edition) -> bool) {
        if self.with(change) {
            self.wake();
        }
    }

    fn wake(&self) {
        let wakes: Vec<Arc<Wake>> = {
            let mut wakes = lock(&self.0.wakes);
            wakes.retain(|wake| wake.strong_count() > 0);
            wakes.iter().filter_map(Weak::upgrade).collect()
        };
        for wake in wakes {
            wake();
        }
    }

    fn watch(&self, wake: &Arc<Wake>) {
        lock(&self.0.wakes).push(Arc::downgrade(wake));
    }
}

impl Debug for Published {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let edition = lock(&self.0.edition);
        formatter
            .debug_struct("Published")
            .field("edition", &*edition)
            .finish_non_exhaustive()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Debug)]
pub struct VehicleDataPublisher {
    published: Published,
}

impl VehicleDataPublisher {
    pub fn publish(&self, values: SensorValues) {
        let arrival = Arrival {
            at: Instant::now(),
            message: VehicleMessage::Values(values.clone()),
        };
        self.published.change(|edition| {
            edition.forwards.deliver(&arrival);
            edition.latest.record(values);
            edition.number += 1;
            true
        });
    }

    pub fn publish_availability(&self, sensor: Sensor, availability: SensorAvailability) {
        let arrival = Arrival {
            at: Instant::now(),
            message: VehicleMessage::Availability {
                sensor,
                availability,
            },
        };
        self.published.change(|edition| {
            edition.forwards.deliver(&arrival);
            let changed = edition.latest.record_availability(sensor, availability);
            if changed {
                edition.number += 1;
            }
            changed
        });
    }

    pub fn publish_speed_track(&self, track: Option<SpeedTrack>) {
        self.published.change(|edition| {
            let changed = edition.latest.record_speed_track(track);
            if changed {
                edition.number += 1;
            }
            changed
        });
    }
}

#[derive(Clone, Debug)]
pub struct VehicleDataSubscriber {
    published: Published,
    seen: Option<u64>,
}

impl VehicleDataSubscriber {
    pub fn changed(&mut self) -> Option<VehicleReadings> {
        self.published.with(|edition| {
            (self.seen != Some(edition.number)).then(|| {
                self.seen = Some(edition.number);
                edition.latest.readings()
            })
        })
    }

    pub fn forward_arrivals<M: From<Arrival> + Send + 'static>(&self, receiver: Sender<M>) {
        let forward = move |arrival: &Arrival| receiver.send(M::from(arrival.clone())).is_ok();
        self.published
            .with(|edition| edition.forwards.0.push(Box::new(forward)));
    }

    pub fn on_publish(&self, wake: impl Fn() + Send + Sync + 'static) -> VehicleDataWatch {
        let wake: Arc<Wake> = Arc::new(wake);
        self.published.watch(&wake);
        VehicleDataWatch { _wake: wake }
    }
}

#[must_use = "the wake stops running once the watch is dropped"]
pub struct VehicleDataWatch {
    _wake: Arc<Wake>,
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::Instant;

    use super::{Arrival, VehicleDataState, VehicleMessage, VehicleReadings, vehicle_data_flow};
    use crate::{Gear, Sensor, SensorAvailability, SensorValues, VehicleData};

    fn vitals(data: VehicleData) -> VehicleReadings {
        VehicleReadings {
            daylight: None,
            vitals: VehicleDataState::Latest(data),
            speed_track: None,
        }
    }

    fn driving() -> VehicleReadings {
        vitals(VehicleData {
            gear: Some(Gear::Drive),
            ..VehicleData::default()
        })
    }

    #[test]
    fn a_subscriber_sees_the_latest_state_once_and_then_only_changes() {
        let (publisher, mut subscriber) = vehicle_data_flow();
        assert_eq!(subscriber.changed(), Some(VehicleReadings::default()));
        assert_eq!(subscriber.changed(), None);

        publisher.publish(SensorValues::Gear(Gear::Neutral));
        publisher.publish(SensorValues::Gear(Gear::Drive));
        assert_eq!(subscriber.changed(), Some(driving()));
        assert_eq!(subscriber.changed(), None);
    }

    #[test]
    fn a_clone_follows_the_flow_on_its_own() {
        let (publisher, mut subscriber) = vehicle_data_flow();
        let mut clone = subscriber.clone();
        publisher.publish(SensorValues::Gear(Gear::Drive));

        assert_eq!(subscriber.changed(), Some(driving()));
        assert_eq!(clone.changed(), Some(driving()));
    }

    #[test]
    fn only_a_change_in_availability_is_published() {
        let (publisher, mut subscriber) = vehicle_data_flow();
        publisher.publish(SensorValues::Gear(Gear::Drive));
        let _first = subscriber.changed();

        publisher.publish_availability(Sensor::Gear, SensorAvailability::Available);
        assert_eq!(subscriber.changed(), None);
        publisher.publish_availability(Sensor::Gear, SensorAvailability::FailedForNow);
        assert_eq!(subscriber.changed(), Some(vitals(VehicleData::default())));
    }

    #[test]
    fn a_subscriber_on_another_thread_sees_what_was_published() {
        let (publisher, subscriber) = vehicle_data_flow();
        publisher.publish(SensorValues::Gear(Gear::Drive));
        let mut moved = subscriber.clone();

        let seen = thread::spawn(move || moved.changed()).join().ok().flatten();
        assert_eq!(seen, Some(driving()));
    }

    #[test]
    fn every_message_of_the_vehicle_is_forwarded_with_its_arrival() {
        let (publisher, subscriber) = vehicle_data_flow();
        let (forwarded, received) = mpsc::channel::<Arrival>();
        subscriber.forward_arrivals(forwarded);
        let before = Instant::now();
        publisher.publish(SensorValues::Gear(Gear::Drive));
        publisher.publish(SensorValues::Gear(Gear::Drive));
        publisher.publish_availability(Sensor::Gear, SensorAvailability::FailedForNow);
        let after = Instant::now();

        let arrivals: Vec<Arrival> = received.try_iter().collect();
        let messages: Vec<&VehicleMessage> =
            arrivals.iter().map(|arrival| &arrival.message).collect();
        assert_eq!(
            messages,
            [
                &VehicleMessage::Values(SensorValues::Gear(Gear::Drive)),
                &VehicleMessage::Values(SensorValues::Gear(Gear::Drive)),
                &VehicleMessage::Availability {
                    sensor: Sensor::Gear,
                    availability: SensorAvailability::FailedForNow,
                },
            ]
        );
        let times: Vec<Instant> = arrivals.iter().map(|arrival| arrival.at).collect();
        assert!(times.is_sorted() && times.iter().all(|at| (before..=after).contains(at)));
    }

    fn counting_wakes() -> (Arc<AtomicUsize>, impl Fn() + Send + Sync + 'static) {
        let wakes = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&wakes);
        (wakes, move || {
            assert_ne!(counted.fetch_add(1, Ordering::SeqCst), usize::MAX);
        })
    }

    #[test]
    fn a_watch_wakes_once_for_each_change_published() {
        let (publisher, subscriber) = vehicle_data_flow();
        let (wakes, wake) = counting_wakes();
        let _watch = subscriber.on_publish(wake);

        publisher.publish(SensorValues::Gear(Gear::Drive));
        publisher.publish_availability(Sensor::Gear, SensorAvailability::Available);
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        publisher.publish_availability(Sensor::Gear, SensorAvailability::FailedForNow);
        assert_eq!(wakes.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_dropped_watch_no_longer_wakes() {
        let (publisher, subscriber) = vehicle_data_flow();
        let (wakes, wake) = counting_wakes();
        drop(subscriber.on_publish(wake));

        publisher.publish(SensorValues::Gear(Gear::Drive));
        assert_eq!(wakes.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_wake_reads_the_change_it_was_woken_for() {
        let (publisher, subscriber) = vehicle_data_flow();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (reader, recorded) = (Mutex::new(subscriber.clone()), Arc::clone(&seen));
        let _watch = subscriber.on_publish(move || {
            if let (Ok(mut reader), Ok(mut seen)) = (reader.lock(), recorded.lock()) {
                seen.push(reader.changed());
            }
        });

        let publishing = thread::spawn(move || publisher.publish(SensorValues::Gear(Gear::Drive)));
        assert!(publishing.join().is_ok());
        assert_eq!(
            seen.lock().map(|seen| seen.clone()).ok(),
            Some(vec![Some(driving())])
        );
    }
}
