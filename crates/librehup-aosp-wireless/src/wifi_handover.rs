// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use librehup_wireless_transport::BluetoothAddress;

use crate::PathRun;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum PathKind {
    Listen,
    RememberedWifi,
    Dial,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StopMode {
    Normal,
    HandoverWifi {
        claimant: PathKind,
        vehicle: BluetoothAddress,
    },
}

pub trait WifiLeaseHandle: Sized {
    type Error;

    /// # Errors
    /// Returns the platform failure if retaining the active Wi-Fi lease fails.
    fn retain(&self) -> Result<Option<Self>, Self::Error>;

    /// # Errors
    /// Returns the platform failure if closing the Wi-Fi lease fails.
    fn close(self) -> Result<(), Self::Error>;

    fn log_drop_failure(error: &Self::Error);
}

struct ParkedWifiLease<L: WifiLeaseHandle>(Option<L>);

impl<L: WifiLeaseHandle> ParkedWifiLease<L> {
    const fn new(lease: L) -> Self {
        Self(Some(lease))
    }

    fn release(mut self) -> Result<(), L::Error> {
        match self.0.take() {
            Some(lease) => lease.close(),
            None => Ok(()),
        }
    }
}

impl<L: WifiLeaseHandle> Drop for ParkedWifiLease<L> {
    fn drop(&mut self) {
        if let Some(lease) = self.0.take()
            && let Err(error) = lease.close()
        {
            L::log_drop_failure(&error);
        }
    }
}

struct ParkedLease<L: WifiLeaseHandle> {
    claimant: PathKind,
    vehicle: BluetoothAddress,
    lease: ParkedWifiLease<L>,
}

impl<L: WifiLeaseHandle> ParkedLease<L> {
    fn matches(&self, claimant: PathKind, vehicle: &BluetoothAddress) -> bool {
        self.claimant == claimant && self.vehicle == *vehicle
    }
}

struct HandoverState<L: WifiLeaseHandle> {
    active: BTreeMap<PathRun, Arc<L>>,
    parked: Option<ParkedLease<L>>,
}

pub struct WifiHandover<L: WifiLeaseHandle> {
    state: Arc<Mutex<HandoverState<L>>>,
}

impl<L: WifiLeaseHandle> Clone for WifiHandover<L> {
    fn clone(&self) -> Self {
        Self {
            state: Arc::clone(&self.state),
        }
    }
}

impl<L: WifiLeaseHandle> Default for WifiHandover<L> {
    fn default() -> Self {
        Self::new()
    }
}

impl<L: WifiLeaseHandle> WifiHandover<L> {
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(HandoverState {
                active: BTreeMap::new(),
                parked: None,
            })),
        }
    }

    fn lock(&self) -> MutexGuard<'_, HandoverState<L>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn track(&self, run: PathRun, lease: L) {
        let replaced = self.lock().active.insert(run, Arc::new(lease));
        drop(replaced);
    }

    pub fn untrack(&self, run: PathRun) {
        let removed = self.lock().active.remove(&run);
        drop(removed);
    }

    /// # Errors
    /// Returns any platform failure when retaining `run`'s active Wi-Fi lease or releasing an
    /// earlier parked lease.
    pub fn park(
        &self,
        run: PathRun,
        claimant: PathKind,
        vehicle: BluetoothAddress,
    ) -> Result<(), L::Error> {
        let observer = self.lock().active.get(&run).map(Arc::clone);
        let Some(observer) = observer else {
            return Ok(());
        };
        let Some(retained) = observer.retain()? else {
            return Ok(());
        };
        let previous = self.lock().parked.replace(ParkedLease {
            claimant,
            vehicle,
            lease: ParkedWifiLease::new(retained),
        });
        if let Some(previous) = previous {
            previous.lease.release()?;
        }
        Ok(())
    }

    /// # Errors
    /// Returns any platform failure when releasing a matching parked lease.
    pub fn release_claimed(
        &self,
        claimant: PathKind,
        vehicle: &BluetoothAddress,
    ) -> Result<(), L::Error> {
        let parked = {
            let mut state = self.lock();
            if state
                .parked
                .as_ref()
                .is_some_and(|parked| parked.matches(claimant, vehicle))
            {
                state.parked.take()
            } else {
                None
            }
        };
        if let Some(parked) = parked {
            parked.lease.release()?;
        }
        Ok(())
    }

    /// # Errors
    /// Returns any platform failure when releasing a parked lease belonging to a different vehicle.
    pub fn release_for_other_vehicle(&self, vehicle: &BluetoothAddress) -> Result<(), L::Error> {
        let parked = {
            let mut state = self.lock();
            if state
                .parked
                .as_ref()
                .is_some_and(|parked| parked.vehicle != *vehicle)
            {
                state.parked.take()
            } else {
                None
            }
        };
        if let Some(parked) = parked {
            parked.lease.release()?;
        }
        Ok(())
    }

    /// # Errors
    /// Returns any platform failure when releasing a parked lease claimed by the finishing path.
    pub fn path_finished(
        &self,
        run: PathRun,
        claimant: Option<(PathKind, &BluetoothAddress)>,
    ) -> Result<(), L::Error> {
        let (removed, parked) = {
            let mut state = self.lock();
            let removed = state.active.remove(&run);
            let parked = if let Some((kind, vehicle)) = claimant
                && state
                    .parked
                    .as_ref()
                    .is_some_and(|parked| parked.matches(kind, vehicle))
            {
                state.parked.take()
            } else {
                None
            };
            (removed, parked)
        };
        drop(removed);
        if let Some(parked) = parked {
            parked.lease.release()?;
        }
        Ok(())
    }

    /// # Errors
    /// Returns any platform failure when releasing a parked lease.
    pub fn clear(&self) -> Result<(), L::Error> {
        let parked = self.lock().parked.take();
        if let Some(parked) = parked {
            parked.lease.release()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use librehup_wireless_transport::BluetoothAddress;

    use crate::PathRun;

    use super::{PathKind, WifiHandover, WifiLeaseHandle};

    fn address(text: &str) -> BluetoothAddress {
        match BluetoothAddress::new(text) {
            Ok(address) => address,
            Err(error) => panic!("invalid test address: {error}"),
        }
    }

    #[derive(Default)]
    struct SharedState {
        live: bool,
        leases: usize,
        closed: usize,
        unregistered: usize,
    }

    struct FakeLease {
        state: Rc<RefCell<SharedState>>,
        on_retain: Option<Box<dyn Fn()>>,
        on_close: Option<Rc<dyn Fn()>>,
    }

    impl FakeLease {
        fn open() -> (Self, Self, Rc<RefCell<SharedState>>) {
            let state = Rc::new(RefCell::new(SharedState {
                live: true,
                leases: 1,
                closed: 0,
                unregistered: 0,
            }));
            (
                Self {
                    state: Rc::clone(&state),
                    on_retain: None,
                    on_close: None,
                },
                Self {
                    state: Rc::clone(&state),
                    on_retain: None,
                    on_close: None,
                },
                state,
            )
        }
    }

    impl WifiLeaseHandle for FakeLease {
        type Error = ();

        fn retain(&self) -> Result<Option<Self>, ()> {
            if let Some(hook) = &self.on_retain {
                hook();
            }
            let mut state = self.state.borrow_mut();
            if !state.live {
                return Ok(None);
            }
            state.leases += 1;
            Ok(Some(Self {
                state: Rc::clone(&self.state),
                on_retain: None,
                on_close: self.on_close.clone(),
            }))
        }

        fn close(self) -> Result<(), ()> {
            if let Some(hook) = self.on_close {
                hook();
            }
            let mut state = self.state.borrow_mut();
            state.closed += 1;
            state.leases = state.leases.saturating_sub(1);
            if state.leases == 0 && state.live {
                state.live = false;
                state.unregistered += 1;
            }
            Ok(())
        }

        fn log_drop_failure(_error: &Self::Error) {}
    }

    #[test]
    fn parking_keeps_shared_wifi_request_alive_until_claiming_path_reuses_it() {
        let handover = WifiHandover::new();
        let vehicle = address("00:11:22:33:44:55");
        let remembered = PathRun::new(1);
        let dial = PathRun::new(2);
        let (remembered_lease, observer, shared) = FakeLease::open();
        let reuse_observer = FakeLease {
            state: Rc::clone(&shared),
            on_retain: None,
            on_close: None,
        };
        handover.track(remembered, observer);

        assert_eq!(
            handover.park(remembered, PathKind::Dial, vehicle.clone()),
            Ok(())
        );
        assert_eq!(remembered_lease.close(), Ok(()));
        assert_eq!(handover.path_finished(remembered, None), Ok(()));
        assert!(shared.borrow().live);
        assert_eq!(shared.borrow().leases, 1);
        assert_eq!(shared.borrow().unregistered, 0);

        let dial_lease = reuse_observer.retain().ok().flatten();
        assert!(dial_lease.is_some());
        assert_eq!(handover.release_claimed(PathKind::Dial, &vehicle), Ok(()));
        assert!(shared.borrow().live);
        assert_eq!(shared.borrow().leases, 1);
        assert_eq!(shared.borrow().unregistered, 0);

        if let Some(lease) = dial_lease {
            assert_eq!(lease.close(), Ok(()));
        }
        assert_eq!(
            handover.path_finished(dial, Some((PathKind::Dial, &vehicle))),
            Ok(())
        );
        assert!(!shared.borrow().live);
        assert_eq!(shared.borrow().unregistered, 1);
    }

    #[test]
    fn listen_claim_survives_dial_stop_and_finish_until_listen_releases_it() {
        let handover = WifiHandover::new();
        let vehicle = address("00:11:22:33:44:55");
        let listen = PathRun::new(1);
        let remembered = PathRun::new(2);
        let dial = PathRun::new(3);
        let (remembered_lease, observer, shared) = FakeLease::open();
        handover.track(remembered, observer);

        assert_eq!(
            handover.park(remembered, PathKind::Listen, vehicle.clone()),
            Ok(())
        );
        assert_eq!(handover.release_claimed(PathKind::Dial, &vehicle), Ok(()));
        assert_eq!(remembered_lease.close(), Ok(()));
        assert_eq!(handover.path_finished(remembered, None), Ok(()));
        assert_eq!(
            handover.path_finished(dial, Some((PathKind::Dial, &vehicle))),
            Ok(())
        );
        assert!(shared.borrow().live);
        assert_eq!(shared.borrow().leases, 1);
        assert_eq!(shared.borrow().unregistered, 0);

        assert_eq!(
            handover.path_finished(listen, Some((PathKind::Listen, &vehicle))),
            Ok(())
        );
        assert!(!shared.borrow().live);
        assert_eq!(shared.borrow().unregistered, 1);
    }

    #[test]
    fn dropping_handover_closes_parked_lease_via_drop_and_release_closes_once() {
        let handover = WifiHandover::new();
        let vehicle = address("00:11:22:33:44:55");
        let remembered = PathRun::new(1);
        let (remembered_lease, observer, shared) = FakeLease::open();
        handover.track(remembered, observer);

        assert_eq!(
            handover.park(remembered, PathKind::Dial, vehicle.clone()),
            Ok(())
        );
        assert_eq!(remembered_lease.close(), Ok(()));
        assert!(shared.borrow().live);
        assert_eq!(shared.borrow().closed, 1);

        drop(handover);
        assert!(!shared.borrow().live);
        assert_eq!(shared.borrow().closed, 2);
        assert_eq!(shared.borrow().unregistered, 1);

        let second_handover = WifiHandover::new();
        let (second_lease, second_observer, second_shared) = FakeLease::open();
        second_handover.track(remembered, second_observer);
        assert_eq!(
            second_handover.park(remembered, PathKind::Dial, vehicle.clone()),
            Ok(())
        );
        assert_eq!(second_lease.close(), Ok(()));
        assert_eq!(
            second_handover.release_claimed(PathKind::Dial, &vehicle),
            Ok(())
        );
        drop(second_handover);
        assert!(!second_shared.borrow().live);
        assert_eq!(second_shared.borrow().closed, 2);
        assert_eq!(second_shared.borrow().unregistered, 1);
    }

    #[test]
    fn other_vehicle_release_closes_parked_lease_without_affecting_same_vehicle() {
        let handover = WifiHandover::new();
        let first = address("00:11:22:33:44:55");
        let second = address("66:77:88:99:aa:bb");
        let remembered = PathRun::new(1);
        let (remembered_lease, observer, shared) = FakeLease::open();
        handover.track(remembered, observer);

        assert_eq!(
            handover.park(remembered, PathKind::Dial, first.clone()),
            Ok(())
        );
        assert_eq!(remembered_lease.close(), Ok(()));

        assert_eq!(handover.release_for_other_vehicle(&first), Ok(()));
        assert!(shared.borrow().live);

        assert_eq!(handover.release_for_other_vehicle(&second), Ok(()));
        assert!(!shared.borrow().live);
        assert_eq!(shared.borrow().unregistered, 1);
    }

    #[test]
    fn retain_and_close_run_without_holding_the_handover_mutex() {
        let handover = WifiHandover::new();
        let vehicle = address("00:11:22:33:44:55");
        let remembered = PathRun::new(1);
        let (remembered_lease, mut observer, shared) = FakeLease::open();
        let retain_probe = handover.clone();
        observer.on_retain = Some(Box::new(move || {
            retain_probe.untrack(PathRun::new(99));
        }));
        let close_probe = handover.clone();
        observer.on_close = Some(Rc::new(move || {
            close_probe.untrack(PathRun::new(100));
        }));
        handover.track(remembered, observer);

        assert_eq!(
            handover.park(remembered, PathKind::Dial, vehicle.clone()),
            Ok(())
        );
        assert_eq!(remembered_lease.close(), Ok(()));
        assert_eq!(handover.release_claimed(PathKind::Dial, &vehicle), Ok(()));
        assert!(!shared.borrow().live);
        assert_eq!(shared.borrow().unregistered, 1);
    }

    #[test]
    fn untracked_lease_is_not_parked() {
        let handover = WifiHandover::new();
        let vehicle = address("00:11:22:33:44:55");
        let remembered = PathRun::new(1);
        let (remembered_lease, observer, shared) = FakeLease::open();
        handover.track(remembered, observer);
        handover.untrack(remembered);

        assert_eq!(handover.park(remembered, PathKind::Dial, vehicle), Ok(()));
        assert_eq!(remembered_lease.close(), Ok(()));
        assert!(!shared.borrow().live);
        assert_eq!(shared.borrow().unregistered, 1);
    }
}
