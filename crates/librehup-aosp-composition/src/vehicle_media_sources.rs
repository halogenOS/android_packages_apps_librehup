// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;

use librehup_aosp_host::{LOG_TAG, Priority, log_warning, write_log};
use librehup_aosp_hosted_apps::{HostedAppsGlue, PlatformBinder};
use librehup_aosp_media_sessions::{DeviceSessionFollower, dispatch_media_key};
use librehup_aosp_permissions::SessionAccess;
use librehup_hosted_apps::{BindingId, HostedApps};
use librehup_media_core::{MediaAction, MediaSessionId, NowPlaying, PackageName, TransportAction};
use librehup_media_sessions::{
    Candidate, Control, DeviceSessionChange, DeviceSessions, Entries, Route, VehicleMedia,
};
use librehup_projection_api::SessionId;
use librehup_screens_taskbar::MediaApp;
use librehup_settings_core::AppAccessPolicy;
use librehup_shell_model::ProviderId;

use crate::app_identities::AppIdentities;
use crate::now_playing::{ShownMedia, media_app_for_provider};
use crate::paused_by_vehicle_file::PausedByVehicleFile;
use crate::vehicle_media_failure::VehicleMediaFailure;

type Hosted = HostedApps<PlatformBinder>;

pub(crate) struct VehicleMediaSources {
    device: DeviceSessions,
    vehicle: VehicleMedia<PausedByVehicleFile>,
    following: Option<Following>,
}

struct Following {
    vehicle: SessionId,
    follower: Option<DeviceSessionFollower>,
}

impl VehicleMediaSources {
    pub(crate) const fn new() -> Self {
        Self {
            device: DeviceSessions::new(),
            vehicle: VehicleMedia::new(),
            following: None,
        }
    }

    pub(crate) fn open_paused_by_vehicle(&mut self) -> Option<VehicleMediaFailure> {
        match PausedByVehicleFile::locate() {
            Ok(file) => self
                .vehicle
                .open(file)
                .err()
                .map(VehicleMediaFailure::PausedByVehicle),
            Err(error) => Some(VehicleMediaFailure::LocatePausedByVehicle(error)),
        }
    }

    pub(crate) fn follow_device(
        &mut self,
        vehicle: SessionId,
        apps: &HostedAppsGlue<'_>,
    ) -> Vec<VehicleMediaFailure> {
        let mut failures: Vec<VehicleMediaFailure> = (self.following.as_ref())
            .map(|earlier| earlier.vehicle)
            .and_then(|earlier| self.stop_following_device(earlier))
            .into_iter()
            .collect();
        let access = librehup_aosp_permissions::current_session_access().unwrap_or_else(|error| {
            failures.push(VehicleMediaFailure::SessionAccess(error));
            SessionAccess::Unavailable
        });
        let follower = match DeviceSessionFollower::open(apps, access, self.device.follow()) {
            Ok(follower) => Some(follower),
            Err(error) => {
                self.device.stop_following();
                failures.push(VehicleMediaFailure::Follow(error));
                None
            }
        };
        self.following = Some(Following { vehicle, follower });
        failures
    }

    pub(crate) fn stop_following_device(
        &mut self,
        vehicle: SessionId,
    ) -> Option<VehicleMediaFailure> {
        let following = self
            .following
            .take_if(|following| following.vehicle == vehicle)?;
        self.vehicle.stop_following();
        self.device.stop_following();
        let follower = following.follower?;
        follower
            .close()
            .err()
            .map(VehicleMediaFailure::StopFollowing)
    }

    pub(crate) fn apply(&mut self, change: DeviceSessionChange) {
        self.device.apply(change);
    }

    pub(crate) fn show<R>(
        &mut self,
        hosted: &Hosted,
        identities: &AppIdentities,
        app_access: &AppAccessPolicy,
        show: impl FnOnce(Option<ShownMedia<'_>>) -> R,
    ) -> (R, Option<VehicleMediaFailure>) {
        self.with_entries(hosted, identities, |_, entries| {
            show(entries.shown().map(|shown| ShownMedia {
                key: shown.key(),
                playing: shown.playing(),
                app: media_app(hosted, shown.route(), app_access),
            }))
        })
    }

    pub(crate) fn shown_track(
        &mut self,
        hosted: &Hosted,
        identities: &AppIdentities,
    ) -> (Option<BindingId>, Option<VehicleMediaFailure>) {
        self.with_entries(hosted, identities, |_, entries| {
            entries.shown().and_then(|shown| match shown.route() {
                Route::Track(binding) => Some(binding),
                Route::Session(_) => None,
            })
        })
    }

    pub(crate) fn command_shown(
        &mut self,
        hosted: &mut Hosted,
        identities: &AppIdentities,
        wanted: TransportAction,
    ) -> Vec<VehicleMediaFailure> {
        let (control, followed) = self.with_entries(hosted, identities, |_, entries| {
            entries.command_shown(wanted)
        });
        let mut failures: Vec<VehicleMediaFailure> = followed.into_iter().collect();
        if let Some(control) = control {
            failures.extend(self.dispatch_control(hosted, MediaAction::from(wanted), control));
        } else {
            log_media_info(&format!(
                "no media control dispatched for shown media action {wanted:?}"
            ));
        }
        failures
    }

    pub(crate) fn command(
        &mut self,
        hosted: &mut Hosted,
        identities: &AppIdentities,
        wanted: MediaAction,
    ) -> Vec<VehicleMediaFailure> {
        let ((shown_route, commanded), followed) =
            self.with_entries(hosted, identities, |vehicle, entries| {
                (
                    entries.shown().map(Candidate::route),
                    vehicle.command(wanted, entries),
                )
            });
        let mut failures: Vec<VehicleMediaFailure> = followed.into_iter().collect();
        failures.extend(
            commanded
                .saved
                .err()
                .map(VehicleMediaFailure::PausedByVehicle),
        );
        if commanded.controls.is_empty() {
            let fallback = EmptyControlFallback::of(shown_route, wanted);
            let text = match fallback {
                EmptyControlFallback::NoShownSession => format!(
                    "no shown media session for vehicle media key {wanted:?}; dispatching \
                     platform media key event"
                ),
                EmptyControlFallback::ShownSessionDidNotOfferSkip => format!(
                    "shown device media session did not offer vehicle media key {wanted:?}; \
                     dispatching platform media key event"
                ),
                EmptyControlFallback::HoldBack => {
                    format!("no media control dispatched for vehicle media key {wanted:?}")
                }
            };
            log_media_info(&text);
            if fallback.dispatches_media_key()
                && let Err(error) = dispatch_media_key(wanted)
            {
                failures.push(VehicleMediaFailure::DispatchMediaKey(error));
            }
            return failures;
        }
        for control in commanded.controls {
            failures.extend(self.dispatch_control(hosted, wanted, control));
        }
        failures
    }

    fn dispatch_control(
        &self,
        hosted: &mut Hosted,
        wanted: MediaAction,
        control: Control<BindingId>,
    ) -> Option<VehicleMediaFailure> {
        let text = match control.route {
            Route::Track(_) => format!(
                "sending {:?} to hosted media track for requested {wanted:?}",
                control.action
            ),
            Route::Session(_) => format!(
                "sending {:?} to device media session for requested {wanted:?}",
                control.action
            ),
        };
        log_media_info(&text);
        let sent = match control.route {
            Route::Track(binding) => hosted
                .control_track(binding, control.action)
                .map_err(VehicleMediaFailure::ControlTrack),
            Route::Session(session) => (self.following.as_ref())
                .and_then(|following| following.follower.as_ref())
                .map_or(Ok(()), |follower| follower.control(session, control.action))
                .map_err(VehicleMediaFailure::ControlSession),
        };
        sent.err()
    }

    fn with_entries<R>(
        &mut self,
        hosted: &Hosted,
        identities: &AppIdentities,
        read: impl FnOnce(&mut VehicleMedia<PausedByVehicleFile>, &Entries<'_, '_, BindingId>) -> R,
    ) -> (R, Option<VehicleMediaFailure>) {
        let handed: BTreeSet<MediaSessionId> = hosted
            .handed_sessions()
            .map(|(_, session)| session)
            .collect();
        let candidates = candidates(&self.device, identities, hosted, &handed);
        let failure =
            (self.vehicle.follow(&candidates).err()).map(VehicleMediaFailure::PausedByVehicle);
        let entries = self.vehicle.entries(&candidates);
        (read(&mut self.vehicle, &entries), failure)
    }
}

enum EmptyControlFallback {
    NoShownSession,
    ShownSessionDidNotOfferSkip,
    HoldBack,
}

impl EmptyControlFallback {
    const fn of(shown_route: Option<Route<BindingId>>, wanted: MediaAction) -> Self {
        match shown_route {
            None => Self::NoShownSession,
            Some(Route::Session(_))
                if matches!(
                    wanted,
                    MediaAction::SkipToNext
                        | MediaAction::SkipToPrevious
                        | MediaAction::FastForward
                        | MediaAction::Rewind
                ) =>
            {
                Self::ShownSessionDidNotOfferSkip
            }
            Some(Route::Session(_) | Route::Track(_)) => Self::HoldBack,
        }
    }

    const fn dispatches_media_key(self) -> bool {
        matches!(
            self,
            Self::NoShownSession | Self::ShownSessionDidNotOfferSkip
        )
    }
}

fn log_media_info(message: &str) {
    if let Err(error) = write_log(Priority::Info, LOG_TAG, message) {
        log_warning("cannot write media control log", &error);
    }
}

fn media_app(hosted: &Hosted, route: Route<BindingId>, app_access: &AppAccessPolicy) -> MediaApp {
    let provider = match route {
        Route::Track(binding) => hosted
            .full_screen_apps()
            .find_map(|(service, app)| (app == binding).then(|| ProviderId::from(service))),
        Route::Session(_) => None,
    };
    media_app_for_provider(provider.as_ref(), app_access)
}

fn candidates<'a>(
    device: &'a DeviceSessions,
    identities: &'a AppIdentities,
    hosted: &'a Hosted,
    handed: &'a BTreeSet<MediaSessionId>,
) -> Vec<Candidate<'a, BindingId>> {
    let tracks = hosted.tracks().filter_map(|track| {
        let source = identities.of(&PackageName::new(track.app.package()))?;
        let playing = NowPlaying::of(&track.track.player, &track.track.actions, source);
        Candidate::sdk_track(track.binding, playing)
    });
    tracks.chain(device.candidates(handed)).collect()
}
