// SPDX-License-Identifier: GPL-3.0-only
use icu_locale_core::Locale;
use icu_locale_core::preferences::PreferenceKey;
use icu_locale_core::preferences::extensions::unicode::keywords::MeasurementSystem as ChosenSystem;
use librehup_vehicle_apps::MeasurementSystem;

pub(crate) fn chosen_measurement_system(locale: &Locale) -> Option<MeasurementSystem> {
    let key = ChosenSystem::unicode_extension_key()?;
    let value = locale.extensions.unicode.keywords.get(&key)?;
    match ChosenSystem::try_from(value).ok()? {
        ChosenSystem::Metric => Some(MeasurementSystem::Metric),
        ChosenSystem::USSystem | ChosenSystem::UKSystem => Some(MeasurementSystem::Imperial),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use icu_locale_core::{Locale, ParseError};
    use librehup_vehicle_apps::MeasurementSystem;

    use super::chosen_measurement_system;

    #[test]
    fn the_regional_preference_chooses_the_measurement_system() -> Result<(), ParseError> {
        for (tag, chosen) in [
            ("en-US-u-ms-metric", Some(MeasurementSystem::Metric)),
            ("de-DE-u-ms-ussystem", Some(MeasurementSystem::Imperial)),
            ("en-GB-u-ms-uksystem", Some(MeasurementSystem::Imperial)),
            ("de-DE", None),
            ("en-US-u-ms-unknown", None),
        ] {
            let locale = Locale::try_from_str(tag)?;
            assert_eq!(chosen_measurement_system(&locale), chosen, "{tag}");
        }
        Ok(())
    }
}
