// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

pub(crate) trait PathResource {
    type Error;

    fn release(self) -> Result<(), Self::Error>;
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum ResourceKind {
    Bluetooth,
    Wifi,
    Socket,
}

struct Resources<R> {
    stopped: bool,
    held: BTreeMap<ResourceKind, R>,
}

pub(crate) struct PathCancellation<R> {
    resources: Arc<Mutex<Resources<R>>>,
}

impl<R> Clone for PathCancellation<R> {
    fn clone(&self) -> Self {
        Self {
            resources: Arc::clone(&self.resources),
        }
    }
}

#[derive(Debug)]
pub(crate) struct PathStopped<E> {
    pub(crate) unreleased: Option<E>,
}

pub(crate) struct Held<R> {
    cancellation: PathCancellation<R>,
    kind: ResourceKind,
}

impl<R> Drop for Held<R> {
    fn drop(&mut self) {
        let _released_by_its_owner = self.cancellation.lock().held.remove(&self.kind);
    }
}

impl<R> PathCancellation<R> {
    fn lock(&self) -> MutexGuard<'_, Resources<R>> {
        self.resources
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl<R: PathResource> PathCancellation<R> {
    pub(crate) fn new() -> Self {
        Self {
            resources: Arc::new(Mutex::new(Resources {
                stopped: false,
                held: BTreeMap::new(),
            })),
        }
    }

    pub(crate) fn stopped(&self) -> bool {
        self.lock().stopped
    }

    pub(crate) fn ensure_running(&self) -> Result<(), PathStopped<R::Error>> {
        if self.stopped() {
            Err(PathStopped { unreleased: None })
        } else {
            Ok(())
        }
    }

    pub(crate) fn keep(
        &self,
        kind: ResourceKind,
        resource: R,
    ) -> Result<(), PathStopped<R::Error>> {
        let refused = {
            let mut resources = self.lock();
            if resources.stopped {
                Some(resource)
            } else {
                let _one_resource_of_a_kind_at_a_time = resources.held.insert(kind, resource);
                None
            }
        };
        refused.map_or(Ok(()), |resource| {
            Err(PathStopped {
                unreleased: resource.release().err(),
            })
        })
    }

    pub(crate) fn hold(
        &self,
        kind: ResourceKind,
        resource: R,
    ) -> Result<Held<R>, PathStopped<R::Error>> {
        self.keep(kind, resource)?;
        Ok(Held {
            cancellation: self.clone(),
            kind,
        })
    }

    pub(crate) fn cancel(&self) -> Result<(), Vec<R::Error>> {
        let held = {
            let mut resources = self.lock();
            resources.stopped = true;
            std::mem::take(&mut resources.held)
        };
        let failures: Vec<R::Error> = held
            .into_values()
            .filter_map(|resource| resource.release().err())
            .collect();
        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::{PathCancellation, PathResource, PathStopped, ResourceKind};

    type Releases = Rc<RefCell<Vec<&'static str>>>;

    struct Recorded {
        name: &'static str,
        fails: bool,
        releases: Releases,
    }

    #[derive(Debug, Eq, PartialEq)]
    struct ReleaseFailed(&'static str);

    impl PathResource for Recorded {
        type Error = ReleaseFailed;

        fn release(self) -> Result<(), Self::Error> {
            self.releases.borrow_mut().push(self.name);
            if self.fails {
                Err(ReleaseFailed(self.name))
            } else {
                Ok(())
            }
        }
    }

    fn resource(name: &'static str, releases: &Releases) -> Recorded {
        Recorded {
            name,
            fails: false,
            releases: Rc::clone(releases),
        }
    }

    #[test]
    fn a_resource_made_after_the_stop_is_released_at_once_and_never_held() {
        let releases = Releases::default();
        let cancellation = PathCancellation::new();
        assert_eq!(cancellation.cancel(), Ok(()));

        let held = cancellation.hold(ResourceKind::Wifi, resource("wifi", &releases));

        assert!(matches!(held, Err(PathStopped { unreleased: None })));
        assert_eq!(*releases.borrow(), ["wifi"]);
        assert_eq!(cancellation.cancel(), Ok(()));
        assert_eq!(*releases.borrow(), ["wifi"]);
    }

    #[test]
    fn a_kept_socket_after_the_stop_is_released_at_once() {
        let releases = Releases::default();
        let cancellation = PathCancellation::new();
        assert_eq!(cancellation.cancel(), Ok(()));

        let kept = cancellation.keep(ResourceKind::Socket, resource("socket", &releases));

        assert!(matches!(kept, Err(PathStopped { unreleased: None })));
        assert_eq!(*releases.borrow(), ["socket"]);
    }

    #[test]
    fn a_stopped_path_does_not_go_on_to_a_blocking_call() {
        let cancellation = PathCancellation::<Recorded>::new();
        assert!(cancellation.ensure_running().is_ok());

        assert_eq!(cancellation.cancel(), Ok(()));

        assert!(cancellation.stopped());
        assert!(matches!(
            cancellation.ensure_running(),
            Err(PathStopped { unreleased: None })
        ));
    }

    #[test]
    fn a_stop_releases_every_held_resource_and_reports_each_failure() {
        let releases = Releases::default();
        let cancellation = PathCancellation::new();
        let _bluetooth =
            cancellation.hold(ResourceKind::Bluetooth, resource("bluetooth", &releases));
        let failing = Recorded {
            fails: true,
            ..resource("wifi", &releases)
        };
        let _wifi = cancellation.hold(ResourceKind::Wifi, failing);
        assert_eq!(
            cancellation
                .keep(ResourceKind::Socket, resource("socket", &releases))
                .ok(),
            Some(())
        );

        let cancelled = cancellation.cancel();

        assert_eq!(cancelled, Err(vec![ReleaseFailed("wifi")]));
        let mut sorted = releases.borrow().clone();
        sorted.sort_unstable();
        assert_eq!(sorted, ["bluetooth", "socket", "wifi"]);
    }

    #[test]
    fn a_resource_released_by_its_owner_is_no_longer_released_by_the_stop() {
        let releases = Releases::default();
        let cancellation = PathCancellation::new();
        let held = cancellation.hold(ResourceKind::Bluetooth, resource("bluetooth", &releases));
        assert!(held.is_ok());

        drop(held);

        assert_eq!(cancellation.cancel(), Ok(()));
        assert!(releases.borrow().is_empty());
    }

    #[test]
    fn a_failed_release_after_the_stop_is_returned_with_the_stop() {
        let releases = Releases::default();
        let cancellation = PathCancellation::new();
        assert_eq!(cancellation.cancel(), Ok(()));
        let failing = Recorded {
            fails: true,
            ..resource("bluetooth", &releases)
        };

        let held = cancellation.hold(ResourceKind::Bluetooth, failing);

        assert!(matches!(
            held,
            Err(PathStopped {
                unreleased: Some(ReleaseFailed("bluetooth"))
            })
        ));
    }
}
