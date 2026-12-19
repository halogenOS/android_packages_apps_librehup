// SPDX-License-Identifier: GPL-3.0-only
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use super::{AlreadyRegistered, NotRegistered, Observer};

#[test]
fn notifies_the_one_observer_registered_first() {
    let observer = Observer::new("steps");
    assert_eq!(observer.notify(1), Err(NotRegistered { of: "steps" }));
    let seen = Arc::new(AtomicU8::new(0));
    let first = Arc::clone(&seen);
    assert_eq!(
        observer.register(move |step| first.store(step, Ordering::Relaxed)),
        Ok(())
    );
    assert_eq!(
        observer.register(|_| {}),
        Err(AlreadyRegistered { of: "steps" })
    );
    assert_eq!(observer.notify(2), Ok(()));
    assert_eq!(seen.load(Ordering::Relaxed), 2);
}
