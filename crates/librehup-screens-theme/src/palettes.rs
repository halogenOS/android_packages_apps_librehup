// SPDX-License-Identifier: GPL-3.0-only
use std::cmp;
use std::convert::Infallible;

use lavashell_core::prelude::Color;
use lavashell_enum_values::enum_with_values;

enum_with_values! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ShadeTone {
        T100,
        T99,
        T95,
        T90,
        T80,
        T70,
        T60,
        T50,
        T40,
        T30,
        T20,
        T10,
        T0,
    }

    pub const ALL;
}

impl ShadeTone {
    #[must_use]
    pub const fn tone(self) -> u8 {
        match self {
            Self::T100 => 100,
            Self::T99 => 99,
            Self::T95 => 95,
            Self::T90 => 90,
            Self::T80 => 80,
            Self::T70 => 70,
            Self::T60 => 60,
            Self::T50 => 50,
            Self::T40 => 40,
            Self::T30 => 30,
            Self::T20 => 20,
            Self::T10 => 10,
            Self::T0 => 0,
        }
    }

    const fn index(self) -> usize {
        let mut index = 0;
        while Self::ALL[index].tone() != self.tone() {
            index += 1;
        }
        index
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemPaletteName {
    Accent1,
    Accent2,
    Neutral1,
    Neutral2,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SystemPalettes {
    pub accent1: SystemPalette,
    pub accent2: SystemPalette,
    pub neutral1: SystemPalette,
    pub neutral2: SystemPalette,
}

impl SystemPalettes {
    /// # Errors
    /// Returns the error returned by `palette`.
    pub fn try_from_fn<E>(
        mut palette: impl FnMut(SystemPaletteName) -> Result<SystemPalette, E>,
    ) -> Result<Self, E> {
        Ok(Self {
            accent1: palette(SystemPaletteName::Accent1)?,
            accent2: palette(SystemPaletteName::Accent2)?,
            neutral1: palette(SystemPaletteName::Neutral1)?,
            neutral2: palette(SystemPaletteName::Neutral2)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SystemPalette {
    shades: [Color; ShadeTone::ALL.len()],
}

impl SystemPalette {
    #[must_use]
    pub fn from_fn(mut shade: impl FnMut(ShadeTone) -> Color) -> Self {
        let Ok(palette) = Self::try_from_fn(|tone| Ok::<_, Infallible>(shade(tone)));
        palette
    }

    /// # Errors
    /// Returns the error returned by `shade`.
    pub fn try_from_fn<E>(mut shade: impl FnMut(ShadeTone) -> Result<Color, E>) -> Result<Self, E> {
        let mut shades = [Color::TRANSPARENT; ShadeTone::ALL.len()];
        for (slot, tone) in shades.iter_mut().zip(ShadeTone::ALL) {
            *slot = shade(tone)?;
        }
        Ok(Self { shades })
    }

    fn shade(&self, shade: ShadeTone) -> Color {
        self.shades[shade.index()]
    }

    pub(crate) fn tone<const TONE: u8>(&self) -> Color {
        const { assert!(TONE <= 100, "a tone lies from 0 to 100") };
        let lighter = (ShadeTone::ALL.into_iter())
            .filter(|shade| shade.tone() >= TONE)
            .fold(ShadeTone::T100, |a, b| cmp::min_by_key(a, b, |s| s.tone()));
        let darker = (ShadeTone::ALL.into_iter())
            .filter(|shade| shade.tone() <= TONE)
            .fold(ShadeTone::T0, |a, b| cmp::max_by_key(a, b, |s| s.tone()));
        if lighter == darker {
            return self.shade(lighter);
        }
        let from = grey_lightness(darker.tone());
        let share = (grey_lightness(TONE) - from) / (grey_lightness(lighter.tone()) - from);
        self.shade(darker).mix(self.shade(lighter), share)
    }
}

fn grey_lightness(tone: u8) -> f64 {
    let tone = f64::from(tone);
    let luminance = if tone > 8.0 {
        ((tone + 16.0) / 116.0).powi(3)
    } else {
        tone * 27.0 / 24389.0
    };
    luminance.cbrt()
}

#[cfg(test)]
mod tests;
