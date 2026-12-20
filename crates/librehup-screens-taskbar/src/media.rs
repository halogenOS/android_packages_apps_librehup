// SPDX-License-Identifier: GPL-3.0-only
use lavashell_components::UiExt;
use lavashell_core::prelude::{
    Align, Axis, Deferred, Dp, Icon, IconStyle, Image, ImageFit, Insets, Modifier, NodeRef, Size,
    Ui,
};
use librehup_media_core::{MediaAction, TransportAction};
use librehup_screens_controls::{
    compose_centered, compose_icon, compose_line, icon_options, pill, state_layer,
};

use crate::copy;
use crate::fit::MiddleFit;
use crate::island::{Island, across, filling, padding_along, sized};
use crate::metrics::{
    BAR_PLAY, DISC_GLYPH, IDENTITY_DISC, MARGIN, MEDIA_GLYPH, PLAY_PILL, TITLE_INSET,
    TITLE_LONGEST, TITLE_SHORTEST, WELL,
};
use crate::part::Part;
use crate::{Identity, MediaApp, ShownTrack, TaskbarAction};

#[derive(Clone, Copy)]
struct TransportButton {
    part: Part,
    glyph: Part,
    action: TransportAction,
    length: Dp,
}

const PREVIOUS: TransportButton = TransportButton {
    part: Part::Previous,
    glyph: Part::PreviousGlyph,
    action: TransportAction::Previous,
    length: WELL,
};

const NEXT: TransportButton = TransportButton {
    part: Part::Next,
    glyph: Part::NextGlyph,
    action: TransportAction::Next,
    length: WELL,
};

impl<A: Clone + 'static> Island<'_, A> {
    pub(crate) fn compose_media_well(
        &self,
        ui: &mut Ui,
        axis: Axis,
        track: &ShownTrack,
        fit: &MiddleFit,
    ) {
        let well = across(axis, WELL)
            .tag(Part::MediaWell.tag())
            .clip(pill(WELL))
            .background(self.theme.colors.well)
            .align_items(Align::Center);
        let play = |length| TransportButton {
            part: Part::PlayPause,
            glyph: Part::PlayPauseGlyph,
            action: TransportAction::play_or_pause(track.state),
            length,
        };
        ui.layout(axis, padding_along(axis, MARGIN), |ui| {
            ui.layout(axis, well, |ui| {
                self.compose_media_app(ui, axis, track, fit);
                match axis {
                    Axis::Horizontal => {
                        let show_skips = fit.show_skips();
                        self.compose_skip(ui, axis, track, PREVIOUS, show_skips.clone());
                        self.compose_play(ui, axis, track, play(BAR_PLAY));
                        self.compose_skip(ui, axis, track, NEXT, show_skips);
                    }
                    Axis::Vertical => self.compose_play(ui, axis, track, play(WELL)),
                }
            });
        });
    }

    fn compose_media_app(&self, ui: &mut Ui, axis: Axis, track: &ShownTrack, fit: &MiddleFit) {
        let colors = self.theme.colors;
        let opens = track.app == MediaApp::OpensFullScreen;
        let button = Modifier::new()
            .tag(Part::MediaApp.tag())
            .align_items(Align::Center)
            .accessible_name(copy::open_media_app_label(&track.app_name))
            .enabled(opens)
            .then(state_layer(colors.on_surface, pill(WELL)));
        ui.button(button, self.taps.on(TaskbarAction::OpenMediaApp), |ui| {
            ui.layout(axis, Modifier::new().align_items(Align::Center), |ui| {
                self.compose_identity(ui, &track.identity);
                if axis == Axis::Horizontal {
                    self.compose_title(ui, track, fit);
                }
            });
        });
    }

    fn compose_identity(&self, ui: &mut Ui, identity: &Identity) {
        let part = Modifier::new().tag(Part::Identity.tag()).size(WELL, WELL);
        let tagged = Modifier::new().tag(Part::IdentityDisc.tag());
        compose_centered(ui, part, |ui| match identity {
            Identity::Cover(cover) => compose_cover(ui, cover, tagged),
            Identity::AppIcon(icon) => compose_app_icon(ui, icon, tagged),
            Identity::MusicGlyph => self.compose_music_disc(ui, tagged),
        });
    }

    fn compose_music_disc(&self, ui: &mut Ui, tagged: Modifier) {
        let colors = self.theme.colors;
        let disc = (tagged.size(IDENTITY_DISC, IDENTITY_DISC))
            .clip(pill(IDENTITY_DISC))
            .background(colors.launcher_button);
        compose_centered(ui, disc, |ui| {
            let music = self.icons.music;
            compose_icon(ui, music, DISC_GLYPH, colors.on_surface, Modifier::new());
        });
    }

    fn compose_title(&self, ui: &mut Ui, track: &ShownTrack, fit: &MiddleFit) {
        let (colors, typography) = (self.theme.colors, self.theme.typography);
        let title_ref = NodeRef::new();
        let width = title_ref
            .natural_width()
            .zip(&fit.title_room())
            .map(|(natural, budget)| {
                let ceiling = TITLE_LONGEST.min(budget);
                let floor = TITLE_SHORTEST.min(ceiling);
                natural.clamp(floor, ceiling)
            });
        let block = Modifier::new()
            .node_ref(&title_ref)
            .tag(Part::Title.tag())
            .shown_when(fit.show_title())
            .width(width)
            .insets(Insets {
                left: TITLE_INSET,
                ..Insets::default()
            });
        ui.column(block, |ui| {
            let title = typography.media_title;
            compose_line(ui, &track.title, title, colors.on_surface, Modifier::new());
            if let Some(artist) = &track.artist {
                let style = typography.media_artist;
                compose_line(
                    ui,
                    artist,
                    style,
                    colors.on_surface_variant,
                    Modifier::new(),
                );
            }
        });
    }

    fn compose_skip(
        &self,
        ui: &mut Ui,
        axis: Axis,
        track: &ShownTrack,
        button: TransportButton,
        shown: Deferred<bool>,
    ) {
        let colors = self.theme.colors;
        let icon = self.icons.transport(button.action);
        let glyph = Modifier::new()
            .tag(button.glyph.tag())
            .color(colors.on_surface);
        let modifier = sized(axis, button.length, WELL)
            .tag(button.part.tag())
            .shown_when(shown)
            .then(transport_semantics(track, button))
            .then(state_layer(colors.on_surface, pill(WELL)));
        ui.button(modifier, self.taps.on(button.taskbar_action()), |ui| {
            compose_centered(ui, filling(), |ui| compose_glyph(ui, icon, glyph));
        });
    }

    fn compose_play(&self, ui: &mut Ui, axis: Axis, track: &ShownTrack, button: TransportButton) {
        let colors = self.theme.colors;
        let icon = self.icons.transport(button.action);
        let glyph = Modifier::new()
            .tag(button.glyph.tag())
            .color(colors.on_primary);
        let corners = pill(PLAY_PILL.height);
        let pill_button = Modifier::new()
            .tag(Part::PlayPill.tag())
            .size(PLAY_PILL.width.min(button.length), PLAY_PILL.height)
            .clip(corners)
            .background(colors.primary)
            .then(transport_semantics(track, button))
            .then(state_layer(colors.on_primary, corners));
        let target = sized(axis, button.length, WELL).tag(button.part.tag());
        ui.stack(target, |ui| {
            let offered = button.is_offered_in(track);
            self.compose_touch_target(ui, filling(), button.taskbar_action(), offered);
            compose_centered(ui, filling(), |ui| {
                ui.button(pill_button, self.taps.on(button.taskbar_action()), |ui| {
                    compose_centered(ui, filling(), |ui| compose_glyph(ui, icon, glyph));
                });
            });
        });
    }
}

impl TransportButton {
    const fn taskbar_action<A>(self) -> TaskbarAction<A> {
        TaskbarAction::Media(self.action)
    }

    fn is_offered_in(self, track: &ShownTrack) -> bool {
        MediaAction::from(self.action)
            .offered_in(track.state, &track.actions)
            .is_some()
    }
}

fn transport_semantics(track: &ShownTrack, button: TransportButton) -> Modifier {
    Modifier::new()
        .accessible_name(copy::transport_label(button.action))
        .enabled(button.is_offered_in(track))
}

fn compose_cover(ui: &mut Ui, cover: &Image, tagged: Modifier) {
    let disc = Size::new(IDENTITY_DISC, IDENTITY_DISC);
    let clipped = tagged.clip(pill(IDENTITY_DISC));
    ui.image(cover.clone(), disc, ImageFit::cover(), clipped);
}

fn compose_app_icon(ui: &mut Ui, icon: &Image, tagged: Modifier) {
    let disc = Size::new(IDENTITY_DISC, IDENTITY_DISC);
    ui.image(icon.clone(), disc, ImageFit::contain(), tagged);
}

fn compose_glyph(ui: &mut Ui, icon: &'static Icon, modifier: Modifier) {
    ui.icon(
        icon,
        icon_options(MEDIA_GLYPH, IconStyle::Outlined),
        modifier,
    );
}
