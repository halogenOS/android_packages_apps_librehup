// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum UsbCable {
    #[default]
    Detached,
    HostOnly,
    Vehicle(VehicleApproval),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VehicleApproval {
    Granted,
    Needed,
    Refused,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct UsbVehicleIdentity {
    pub manufacturer: String,
    pub model: String,
    pub description: Option<String>,
    pub version: Option<String>,
    pub serial: Option<String>,
}

impl UsbVehicleIdentity {
    #[must_use]
    pub fn new(
        manufacturer: impl Into<String>,
        model: impl Into<String>,
        description: Option<String>,
        version: Option<String>,
        serial: Option<String>,
    ) -> Self {
        Self {
            manufacturer: manufacturer.into(),
            model: model.into(),
            description,
            version,
            serial,
        }
    }

    #[must_use]
    pub fn display_label(&self) -> Option<&str> {
        self.description
            .as_deref()
            .filter(|text| !text.trim().is_empty())
            .or_else(|| (!self.model.trim().is_empty()).then_some(self.model.as_str()))
            .or_else(|| {
                self.serial
                    .as_deref()
                    .filter(|text| !text.trim().is_empty())
            })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UsbVehicleAttach {
    pub identity: UsbVehicleIdentity,
    pub approval: VehicleApproval,
}

impl UsbCable {
    #[must_use]
    pub const fn may_carry_projection(self) -> bool {
        matches!(
            self,
            Self::Vehicle(VehicleApproval::Granted | VehicleApproval::Needed)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::UsbVehicleIdentity;

    #[test]
    fn identity_preserves_raw_strings_without_trimming_or_mutating() {
        let raw = UsbVehicleIdentity::new(
            "  MotorWorks  ",
            " Touring\t",
            Some(" Cabin Display ".to_owned()),
            Some(" 1.0 ".to_owned()),
            Some(String::new()),
        );
        let trimmed = UsbVehicleIdentity::new(
            "MotorWorks",
            "Touring",
            Some("Cabin Display".to_owned()),
            Some("1.0".to_owned()),
            None,
        );

        assert_ne!(raw, trimmed);
        assert_eq!(raw.manufacturer, "  MotorWorks  ");
        assert_eq!(raw.model, " Touring\t");
        assert_eq!(raw.description.as_deref(), Some(" Cabin Display "));
        assert_eq!(raw.version.as_deref(), Some(" 1.0 "));
        assert_eq!(raw.serial.as_deref(), Some(""));
    }

    #[test]
    fn identity_distinguishes_vehicles_by_any_metadata_field() {
        let base = UsbVehicleIdentity::new(
            "MotorWorks",
            "Touring",
            Some("Cabin Display".to_owned()),
            Some("1.0".to_owned()),
            Some("SN-100".to_owned()),
        );
        let different_serial = UsbVehicleIdentity::new(
            "MotorWorks",
            "Touring",
            Some("Cabin Display".to_owned()),
            Some("1.0".to_owned()),
            Some("SN-200".to_owned()),
        );
        let different_version = UsbVehicleIdentity::new(
            "MotorWorks",
            "Touring",
            Some("Cabin Display".to_owned()),
            Some("2.0".to_owned()),
            Some("SN-100".to_owned()),
        );

        assert_ne!(base, different_serial);
        assert_ne!(base, different_version);
    }

    #[test]
    fn display_label_prefers_non_empty_description_then_model_then_serial() {
        let with_description = UsbVehicleIdentity::new(
            "MotorWorks",
            "Touring",
            Some("Roadster Unit".to_owned()),
            Some("1.0".to_owned()),
            Some("HU-001".to_owned()),
        );
        assert_eq!(with_description.display_label(), Some("Roadster Unit"));

        let empty_description_falls_back_to_model = UsbVehicleIdentity::new(
            "MotorWorks",
            "CabinMedia 7",
            Some(String::new()),
            None,
            Some("HU-002".to_owned()),
        );
        assert_eq!(
            empty_description_falls_back_to_model.display_label(),
            Some("CabinMedia 7")
        );

        let blank_description_and_model_falls_back_to_serial = UsbVehicleIdentity::new(
            "MotorWorks",
            "",
            Some("   ".to_owned()),
            Some("1.0".to_owned()),
            Some("SER-7741".to_owned()),
        );
        assert_eq!(
            blank_description_and_model_falls_back_to_serial.display_label(),
            Some("SER-7741")
        );

        let empty_fields = UsbVehicleIdentity::new(
            "MotorWorks",
            "",
            None,
            Some("1.0".to_owned()),
            Some(String::new()),
        );
        assert_eq!(empty_fields.display_label(), None);
    }
}
