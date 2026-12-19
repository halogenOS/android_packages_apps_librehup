// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use librehup_hosted_windows::Finger;

use crate::TouchPointer;

#[test]
fn each_of_the_first_sixteen_fingers_is_the_pointer_of_its_slot() {
    let pointers: Vec<Option<i32>> = (0..=16)
        .map(|slot| TouchPointer::of(Finger::new(slot)).map(TouchPointer::id))
        .collect();

    let expected: Vec<Option<i32>> = (0..16).map(Some).chain([None]).collect();
    assert_eq!(pointers, expected);
}
