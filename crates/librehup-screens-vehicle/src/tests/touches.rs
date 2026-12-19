// SPDX-License-Identifier: GPL-3.0-only
use librehup_screens_settings::{ChoiceOption, Part as SettingsPart};
use librehup_screens_taskbar::Part as TaskbarPart;
use librehup_settings_core::{DisplayChoice, DisplaySettings, TaskbarEdge};

use super::{SCREENS, TestResult, Vehicle, Video, WIDE};

fn side() -> String {
    SettingsPart::Option(ChoiceOption::Display(DisplayChoice::TaskbarEdge(
        TaskbarEdge::Side,
    )))
    .tag()
}

#[test]
fn touches_on_wide_square_narrow_and_stretched_screens_tap_the_part_under_them() -> TestResult {
    let stretched = [1.25, 0.8].map(|pixel_aspect_ratio| Video {
        pixel_aspect_ratio,
        ..WIDE
    });
    for video in SCREENS.into_iter().chain(stretched) {
        let mut vehicle = Vehicle::new(video, DisplaySettings::default())?;

        vehicle.open_settings()?;
        assert!(vehicle.composes(&SettingsPart::Tabs.tag()), "{video:?}");
        vehicle.tap(&side())?;
        let island = vehicle.bounds(&TaskbarPart::Island.tag())?;
        assert!(island.height > island.width, "{video:?}");
        vehicle.tap(&TaskbarPart::Back.tag())?;
        assert!(!vehicle.composes(&SettingsPart::Tabs.tag()), "{video:?}");
    }
    Ok(())
}
