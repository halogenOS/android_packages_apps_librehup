// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::Color;
use librehup_screens_controls::STATE_CHANGE;
use librehup_screens_theme::DeviceColors;
use librehup_wireless_transport::FailureReason;

use super::{Shown, TestResult, vehicle};
use crate::part::Part;
use crate::{Connection, DeviceAction};

fn assert_controls_follow_the_pointer(
    connection: Connection,
    inks: impl Fn(&DeviceColors) -> Vec<(DeviceAction, Color)>,
) -> TestResult {
    let mut shown = Shown::new(connection)?;
    for (action, ink) in inks(&shown.theme.colors) {
        let tag = Part::Control(action.clone()).tag();
        let layers = shown.screen.ink_layers(&tag, ink, STATE_CHANGE)?;
        assert!(layers.follow_the_pointer(), "{action:?}: {layers:?}");
    }
    Ok(())
}

#[test]
fn filled_and_tonal_buttons_lie_under_their_content_colour_while_hovered_or_touched() -> TestResult
{
    let failed = Connection::Failed {
        reason: FailureReason::BluetoothOff,
        stage: None,
        remembered_vehicle: None,
    };
    assert_controls_follow_the_pointer(failed, |colors| {
        vec![
            (DeviceAction::OpenBluetoothSettings, colors.on_primary),
            (
                DeviceAction::ConnectWirelessly,
                colors.on_secondary_container,
            ),
        ]
    })
}

#[test]
fn vehicle_rows_and_disc_buttons_lie_under_their_content_colour_while_hovered_or_touched()
-> TestResult {
    let first = vehicle("Sample vehicle", "01")?;
    let second = vehicle("Héritage wagon", "02")?;
    let vehicles = vec![first.clone(), second.clone()];
    assert_controls_follow_the_pointer(Connection::ChoosingVehicle { vehicles }, |colors| {
        vec![
            (
                DeviceAction::ChooseVehicle(first.address.clone()),
                colors.on_surface,
            ),
            (
                DeviceAction::ChooseVehicle(second.address.clone()),
                colors.on_surface,
            ),
            (DeviceAction::RefreshVehicles, colors.on_surface_variant),
            (DeviceAction::GoBack, colors.on_surface),
            (
                DeviceAction::OpenBluetoothSettings,
                colors.on_secondary_container,
            ),
        ]
    })
}
