// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{FieldPresses, FieldText, TextHints};
use librehup_hosted_windows::{FieldId, ShownField};
use librehup_shell_model::{PageNumber, ProviderId, ShellWindow};

use super::{Refused, Vehicle, music};
use crate::{BindingId, Change, WindowId, WindowTextField};

fn field(id: i64) -> ShownField {
    ShownField {
        id: FieldId::new(id),
        presses: FieldPresses(1),
        hints: TextHints::default(),
        multiline: false,
        text: FieldText::Unknown,
    }
}

fn reported(binding: i64, window: i32, field: Option<ShownField>) -> Change<Refused> {
    Change::TextField {
        binding: BindingId::new(binding),
        window: WindowId::new(window),
        field,
    }
}

fn page_of_music(window: i32) -> ShellWindow<ProviderId> {
    ShellWindow::Page {
        app: ProviderId::from(&music()),
        page: PageNumber::from(WindowId::new(window)),
    }
}

#[test]
fn a_field_that_an_attached_app_shows_or_hides_reaches_the_window_once_in_order() {
    let mut vehicle = Vehicle::attached();

    vehicle.apply(reported(1, 5, Some(field(3))));
    vehicle.apply(reported(1, 5, None));

    assert_eq!(
        vehicle.apps.take_text_fields(),
        [
            WindowTextField {
                window: page_of_music(5),
                field: Some(field(3)),
            },
            WindowTextField {
                window: page_of_music(5),
                field: None,
            },
        ]
    );
    assert_eq!(vehicle.apps.take_text_fields(), []);
}

#[test]
fn a_field_of_an_app_that_is_not_attached_is_dropped() {
    let mut vehicle = Vehicle::with_binding();

    vehicle.apply(reported(1, 5, Some(field(3))));
    vehicle.apply(reported(9, 5, Some(field(4))));

    assert_eq!(vehicle.apps.take_text_fields(), []);
}
