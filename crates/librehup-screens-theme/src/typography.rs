// SPDX-License-Identifier: GPL-3.0-only
use lavashell_core::prelude::{
    Color, Dp, Em, FeatureTag, FontFeature, FontRole, FontRoles, FontWeight, Sp, TextAlignment,
    TextScaling, TextStyle, constant,
};

const MEDIA_LEADING: f64 = 1.3;
const STATUS_BADGE_WEIGHT: FontWeight = constant!(FontWeight::try_new(750.0));

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeStyle {
    pub role: FontRole,
    pub size: Sp,
    pub line_height: Option<Sp>,
    pub weight: FontWeight,
    pub letter_spacing: Em,
    pub alignment: TextAlignment,
    pub tabular_figures: bool,
}

impl TypeStyle {
    #[must_use]
    pub const fn new(role: FontRole, size: f64, weight: FontWeight) -> Self {
        Self {
            role,
            size: Sp::new(size),
            line_height: None,
            weight,
            letter_spacing: Em::ZERO,
            alignment: TextAlignment::Start,
            tabular_figures: false,
        }
    }

    const fn lines(self, line_height: f64) -> Self {
        Self {
            line_height: Some(Sp::new(line_height)),
            ..self
        }
    }

    #[must_use]
    pub const fn selected(self) -> Self {
        Self {
            weight: FontWeight::SEMI_BOLD,
            ..self
        }
    }

    #[must_use]
    pub const fn with_tracking(self, tracking: Sp) -> Self {
        Self {
            letter_spacing: Em::new(tracking.get() / self.size.get()),
            ..self
        }
    }

    #[must_use]
    pub const fn with_tabular_figures(self) -> Self {
        Self {
            tabular_figures: true,
            ..self
        }
    }

    #[must_use]
    pub fn style(self, color: Color, fonts: &FontRoles) -> TextStyle {
        let mut style = TextStyle {
            weight: self.weight,
            letter_spacing: self.letter_spacing,
            alignment: self.alignment,
            ..TextStyle::in_font(fonts.get(self.role), self.size, color)
        };
        if self.tabular_figures {
            style.features = style
                .features
                .iter()
                .copied()
                .chain([FontFeature::on(FeatureTag::TABULAR_FIGURES)])
                .collect();
        }
        style
    }

    #[must_use]
    pub fn line_height_under(self, scaling: &TextScaling) -> Option<Dp> {
        self.line_height
            .map(|line| scaling.to_dp(self.size) * (line.get() / self.size.get()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Typography {
    pub display_small: TypeStyle,
    pub headline_small: TypeStyle,
    pub title_medium: TypeStyle,
    pub body_large: TypeStyle,
    pub body_medium: TypeStyle,
    pub label_large: TypeStyle,
    pub label_medium: TypeStyle,
    pub setting: TypeStyle,
    pub control: TypeStyle,
    pub media_title: TypeStyle,
    pub media_artist: TypeStyle,
    pub clock: TypeStyle,
    pub status_badge: TypeStyle,
    pub status_badge_compact: TypeStyle,
    pub status_percent: TypeStyle,
    pub status_percent_compact: TypeStyle,
    pub app_name: TypeStyle,
}

impl Default for Typography {
    fn default() -> Self {
        Self {
            display_small: TypeStyle::new(FontRole::Display, 34.0, FontWeight::NORMAL)
                .lines(40.0)
                .with_tracking(Sp::new(-0.6)),
            headline_small: TypeStyle::new(FontRole::Headline, 26.0, FontWeight::NORMAL)
                .lines(32.0)
                .with_tracking(Sp::new(-0.4)),
            title_medium: TypeStyle::new(FontRole::Title, 18.0, FontWeight::NORMAL).lines(24.0),
            body_large: TypeStyle::new(FontRole::Body, 16.0, FontWeight::NORMAL).lines(20.0),
            body_medium: TypeStyle::new(FontRole::Body, 15.0, FontWeight::NORMAL).lines(22.0),
            label_large: TypeStyle::new(FontRole::Label, 15.0, FontWeight::NORMAL).lines(20.0),
            label_medium: TypeStyle::new(FontRole::Label, 13.0, FontWeight::NORMAL)
                .lines(18.0)
                .with_tracking(Sp::new(0.3)),
            setting: TypeStyle::new(FontRole::Body, 22.0, FontWeight::MEDIUM),
            control: TypeStyle::new(FontRole::Label, 20.0, FontWeight::MEDIUM),
            media_title: TypeStyle::new(FontRole::Title, 24.0, FontWeight::SEMI_BOLD)
                .lines(24.0 * MEDIA_LEADING),
            media_artist: TypeStyle::new(FontRole::Body, 18.0, FontWeight::NORMAL)
                .lines(18.0 * MEDIA_LEADING),
            clock: TypeStyle {
                alignment: TextAlignment::Center,
                ..TypeStyle::new(FontRole::Title, 24.0, FontWeight::SEMI_BOLD)
            },
            status_badge: TypeStyle::new(FontRole::Label, 9.5, STATUS_BADGE_WEIGHT)
                .with_tracking(Sp::new(-0.2)),
            status_badge_compact: TypeStyle::new(FontRole::Label, 8.5, STATUS_BADGE_WEIGHT)
                .with_tracking(Sp::new(-0.2)),
            status_percent: TypeStyle::new(FontRole::Label, 14.0, FontWeight::SEMI_BOLD)
                .with_tabular_figures(),
            status_percent_compact: TypeStyle::new(FontRole::Label, 12.0, FontWeight::SEMI_BOLD)
                .with_tabular_figures(),
            app_name: TypeStyle::new(FontRole::Title, 28.0, FontWeight::MEDIUM),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_styles_use_draft_weight_and_tabular_figures() {
        let typography = Typography::default();
        let fonts = FontRoles::default();
        let black = Color::rgba(0, 0xFF);
        let tabular = FontFeature::on(FeatureTag::TABULAR_FIGURES);

        assert_eq!(typography.status_badge.weight.get(), 750.0);
        assert_eq!(typography.status_badge_compact.weight.get(), 750.0);
        assert!(
            typography
                .status_percent
                .style(black, &fonts)
                .features
                .contains(&tabular)
        );
        assert!(
            typography
                .status_percent_compact
                .style(black, &fonts)
                .features
                .contains(&tabular)
        );
        assert!(
            !typography
                .status_badge
                .style(black, &fonts)
                .features
                .contains(&tabular)
        );
    }
}
