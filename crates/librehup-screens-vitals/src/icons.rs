// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::Icon;

use crate::app::VitalsView;

pub(crate) struct VitalsIcons {
    pub gauge: &'static Icon,
    pub dashboard: &'static Icon,
    pub parking_brake: &'static Icon,
    pub altitude: &'static Icon,
    pub heading: &'static Icon,
    pub fuel: &'static Icon,
    pub house_plus: &'static Icon,
}

impl VitalsIcons {
    pub(crate) fn new() -> Result<Self, lavashell_lucide::Error> {
        Ok(Self {
            gauge: lavashell_lucide::GAUGE.icon()?,
            dashboard: lavashell_lucide::LAYOUT_DASHBOARD.icon()?,
            parking_brake: lavashell_lucide::CIRCLE_LETTER_P.icon()?,
            altitude: lavashell_lucide::MOUNTAIN.icon()?,
            heading: lavashell_lucide::NAVIGATION_2.icon()?,
            fuel: lavashell_lucide::FUEL.icon()?,
            house_plus: lavashell_lucide::HOUSE_PLUS.icon()?,
        })
    }

    pub(crate) const fn view(&self, view: VitalsView) -> &'static Icon {
        match view {
            VitalsView::Cluster => self.dashboard,
            VitalsView::Gauge => self.gauge,
        }
    }
}
