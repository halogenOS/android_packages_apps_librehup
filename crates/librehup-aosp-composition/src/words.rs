// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#[cfg(target_os = "android")]
use librehup_aosp_host::{ApplicationError, with_application};
#[cfg(target_os = "android")]
use librehup_aosp_screen::{FactsError, read_language};

include!(concat!(env!("OUT_DIR"), "/words.rs"));

#[cfg(target_os = "android")]
pub(crate) fn device_words() -> Result<&'static Words, ApplicationError<FactsError>> {
    with_application(read_language).map(Words::of)
}

#[cfg(test)]
mod tests {
    use librehup_language::Language;

    use super::Words;

    #[test]
    fn all_localized_words_are_non_empty_in_every_language() {
        for language in Language::ALL {
            let words = Words::of(language);
            let entries = [
                words.connection_channel,
                words.connection_title,
                words.requests_channel,
                words.access_notice_title,
                words.access_notice_body,
                words.access_notice_app_info,
                words.audio_output_device,
                words.waiting_for_video,
                words.safe_mode_tap_button,
            ];
            for entry in entries {
                assert!(!entry.trim().is_empty(), "empty word in {language:?}");
            }
            assert!(words.safe_mode_taps.with(3).contains('3'));
        }
    }
}
