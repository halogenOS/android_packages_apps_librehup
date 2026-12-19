// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use lavashell_aosp::{HostConfiguration, JavaObjectError, configuration_of};
use lavashell_core::prelude::ColorScheme;
use librehup_aosp_host::{ApplicationError, with_application};
use librehup_aosp_screen::{SystemLookChange, SystemLookWatch, read_system_palettes};
use librehup_screens_theme::{SystemPalettes, VehicleLook};
use librehup_settings_core::{DisplaySettings, ThemedIconsReport};
use librehup_vehicle_data::{Daylight, VehicleDataSubscriber};

use crate::{VehicleScreenFailure, VehicleVideoError};

pub(crate) struct LookSources {
    watch: SystemLookWatch,
    vehicle: VehicleDataSubscriber,
    vehicle_daylight: Option<Daylight>,
    configuration: HostConfiguration,
    palettes: SystemPalettes,
    themed_icons: ThemedIconsReport,
}

pub(crate) struct OpenedLook {
    pub(crate) sources: LookSources,
    pub(crate) unanswered: Option<VehicleScreenFailure>,
}

type ConfigurationReading =
    Result<Result<HostConfiguration, JavaObjectError>, ApplicationError<jni::errors::Error>>;

impl LookSources {
    pub(crate) fn open(vehicle: VehicleDataSubscriber) -> Result<OpenedLook, VehicleVideoError> {
        let watch = SystemLookWatch::open().map_err(VehicleVideoError::FollowLook)?;
        let configuration = read_configuration()
            .map_err(VehicleVideoError::Configuration)?
            .map_err(VehicleVideoError::ReadConfiguration)?;
        let palettes =
            with_application(read_system_palettes).map_err(VehicleVideoError::Palettes)?;
        let (themed_icons, unanswered) = match watch.read_themed_icons() {
            Ok(report) => (report, None),
            Err(error) => (
                ThemedIconsReport::NoAnswer,
                Some(VehicleScreenFailure::ThemedIcons(error)),
            ),
        };
        let mut sources = Self {
            watch,
            vehicle,
            vehicle_daylight: None,
            configuration,
            palettes,
            themed_icons,
        };
        let _first_reading_is_in_the_first_look = sources.follow_vehicle();
        Ok(OpenedLook {
            sources,
            unanswered,
        })
    }

    pub(crate) fn look(&self, settings: &DisplaySettings) -> VehicleLook {
        VehicleLook {
            appearance: settings.appearance_mode(),
            vehicle: self.vehicle_daylight,
            device_dark: self.configuration.color_scheme == ColorScheme::Dark,
            palettes: self.palettes,
            icons_themed: self.themed_icons.icons_themed(settings),
        }
    }

    pub(crate) const fn themed_icons(&self) -> ThemedIconsReport {
        self.themed_icons
    }

    pub(crate) fn host_configuration(&self, look: &VehicleLook) -> HostConfiguration {
        HostConfiguration {
            color_scheme: look.color_scheme(),
            ..self.configuration.clone()
        }
    }

    pub(crate) fn follow_vehicle(&mut self) -> bool {
        let Some(readings) = self.vehicle.changed() else {
            return false;
        };
        let daylight = readings.daylight;
        let changed = daylight != self.vehicle_daylight;
        self.vehicle_daylight = daylight;
        changed
    }

    pub(crate) fn read_again(&mut self, change: SystemLookChange) -> Vec<VehicleScreenFailure> {
        match change {
            SystemLookChange::Configuration => {
                let configuration = match read_configuration() {
                    Ok(Ok(configuration)) => {
                        self.configuration = configuration;
                        None
                    }
                    Ok(Err(error)) => Some(VehicleScreenFailure::ReadConfiguration(error)),
                    Err(error) => Some(VehicleScreenFailure::Configuration(error)),
                };
                let palettes = match with_application(read_system_palettes) {
                    Ok(palettes) => {
                        self.palettes = palettes;
                        None
                    }
                    Err(error) => Some(VehicleScreenFailure::Palettes(error)),
                };
                configuration.into_iter().chain(palettes).collect()
            }
            SystemLookChange::LauncherThemedIcons => match self.watch.read_themed_icons() {
                Ok(report) => {
                    self.themed_icons = report;
                    Vec::new()
                }
                Err(error) => vec![VehicleScreenFailure::ThemedIcons(error)],
            },
        }
    }
}

pub(crate) fn read_safe_host_configuration() -> Result<HostConfiguration, VehicleVideoError> {
    let configuration = read_configuration()
        .map_err(VehicleVideoError::Configuration)?
        .map_err(VehicleVideoError::ReadConfiguration)?;
    Ok(HostConfiguration {
        color_scheme: ColorScheme::Dark,
        ..configuration
    })
}

fn read_configuration() -> ConfigurationReading {
    with_application(|env, context| Ok(configuration_of(env, context)))
}
