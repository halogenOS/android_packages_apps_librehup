// SPDX-License-Identifier: GPL-3.0-only
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

pub(crate) struct Latest<T> {
    slot: Mutex<Slot<T>>,
    changed: Condvar,
}

struct Slot<T> {
    value: Option<T>,
    closed: bool,
}

impl<T> Latest<T> {
    pub(crate) const fn new() -> Self {
        Self {
            slot: Mutex::new(Slot {
                value: None,
                closed: false,
            }),
            changed: Condvar::new(),
        }
    }

    pub(crate) fn post(&self, value: T) {
        self.lock().value = Some(value);
        self.changed.notify_one();
    }

    pub(crate) fn close(&self) {
        self.lock().closed = true;
        self.changed.notify_all();
    }

    pub(crate) fn take(&self) -> Option<T> {
        let mut slot = self.wait_for_value_or_close();
        if slot.closed { None } else { slot.value.take() }
    }

    pub(crate) fn take_until_drained(&self) -> Option<T> {
        self.wait_for_value_or_close().value.take()
    }

    fn wait_for_value_or_close(&self) -> MutexGuard<'_, Slot<T>> {
        self.changed
            .wait_while(self.lock(), |slot| slot.value.is_none() && !slot.closed)
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn lock(&self) -> MutexGuard<'_, Slot<T>> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;

    use super::Latest;

    #[test]
    fn a_value_posted_before_the_last_one_was_taken_is_replaced() {
        let latest = Latest::new();
        latest.post(1);
        latest.post(2);

        assert_eq!(latest.take(), Some(2));
    }

    #[test]
    fn taking_waits_for_a_value_from_another_thread() {
        let latest = Arc::new(Latest::new());
        let poster = Arc::clone(&latest);
        let posting = thread::spawn(move || poster.post("cover"));

        assert_eq!(latest.take(), Some("cover"));
        assert!(posting.join().is_ok());
    }

    #[test]
    fn closing_ends_a_waiting_take() {
        let latest = Arc::new(Latest::<&str>::new());
        let taker = Arc::clone(&latest);
        let taking = thread::spawn(move || taker.take());

        latest.close();

        assert_eq!(taking.join().ok(), Some(None));
    }

    #[test]
    fn draining_hands_out_the_value_posted_before_closing_and_then_ends() {
        let latest = Latest::new();
        latest.post("settings");

        latest.close();

        assert_eq!(latest.take_until_drained(), Some("settings"));
        assert_eq!(latest.take_until_drained(), None);
    }

    #[test]
    fn a_closed_mailbox_drops_the_value_not_taken() {
        let latest = Latest::new();
        latest.post("cover");

        latest.close();

        assert_eq!(latest.take(), None);
    }
}
