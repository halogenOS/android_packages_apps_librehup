// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::cell::RefCell;

use librehup_media_core::{PackageName, SourceApp};

use super::AppIdentities;

#[derive(Debug, PartialEq)]
struct Unreadable(PackageName);

fn package(name: &str) -> PackageName {
    PackageName::new(name)
}

fn identity_of(package: &PackageName) -> SourceApp {
    SourceApp {
        package: package.clone(),
        label: format!("Label of {}", package.as_str()),
        icon: None,
    }
}

struct Device {
    reads: RefCell<Vec<PackageName>>,
    unreadable: Vec<PackageName>,
}

impl Device {
    fn new(unreadable: Vec<PackageName>) -> Self {
        Self {
            reads: RefCell::new(Vec::new()),
            unreadable,
        }
    }

    fn read(&self, package: PackageName) -> Result<SourceApp, Unreadable> {
        self.reads.borrow_mut().push(package.clone());
        if self.unreadable.contains(&package) {
            return Err(Unreadable(package));
        }
        Ok(identity_of(&package))
    }

    fn taken_reads(&self) -> Vec<PackageName> {
        self.reads.take()
    }
}

#[test]
fn each_package_is_read_once_however_often_it_is_asked_for() {
    let device = Device::new(Vec::new());
    let mut identities = AppIdentities::new();
    let asked = [package("org.example.a"), package("org.example.a")];

    let failures = identities.read_missing(asked.clone(), |package| device.read(package));
    let again = identities.read_missing(asked, |package| device.read(package));

    assert_eq!((failures, again), (Vec::new(), Vec::new()));
    assert_eq!(device.taken_reads(), [package("org.example.a")]);
    let a = package("org.example.a");
    assert_eq!(identities.of(&a), Some(&identity_of(&a)));
}

#[test]
fn a_package_that_cannot_be_read_is_reported_and_read_again_when_next_asked_for() {
    let unreadable = package("org.example.broken");
    let device = Device::new(vec![unreadable.clone()]);
    let mut identities = AppIdentities::new();

    let failures = identities.read_missing([unreadable.clone()], |package| device.read(package));
    let again = identities.read_missing([unreadable.clone()], |package| device.read(package));

    assert_eq!(failures, [Unreadable(unreadable.clone())]);
    assert_eq!(again, [Unreadable(unreadable.clone())]);
    assert_eq!(
        device.taken_reads(),
        [unreadable.clone(), unreadable.clone()]
    );
    assert_eq!(identities.of(&unreadable), None);
}

#[test]
fn a_cleared_package_is_read_again() {
    let device = Device::new(Vec::new());
    let mut identities = AppIdentities::new();
    let a = package("org.example.a");
    let first = identities.read_missing([a.clone()], |package| device.read(package));

    identities.clear();

    assert_eq!(identities.of(&a), None);
    let second = identities.read_missing([a.clone()], |package| device.read(package));
    assert_eq!((first, second), (Vec::new(), Vec::new()));
    assert_eq!(device.taken_reads(), [a.clone(), a]);
}

#[test]
fn an_invalidated_package_is_read_again_while_other_packages_stay_read() {
    let device = Device::new(Vec::new());
    let mut identities = AppIdentities::new();
    let (a, b) = (package("org.example.a"), package("org.example.b"));
    let first = identities.read_missing([a.clone(), b.clone()], |package| device.read(package));

    identities.invalidate(&a);

    assert_eq!(identities.of(&a), None);
    assert_eq!(identities.of(&b), Some(&identity_of(&b)));
    let second = identities.read_missing([a.clone(), b.clone()], |package| device.read(package));
    assert_eq!((first, second), (Vec::new(), Vec::new()));
    assert_eq!(device.taken_reads(), [a.clone(), b, a]);
}
