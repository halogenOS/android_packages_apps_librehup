// SPDX-License-Identifier: GPL-3.0-only
use std::collections::BTreeSet;
use std::time::Duration;

use lavashell_core::prelude::{Derived, NumberError, State, StreamImage, Ui};
use librehup_aap_control::{DriverPosition, VehicleDescription};
use librehup_aosp_screen::ContextFacts;
use librehup_hosted_windows::ShownField;
use librehup_projection_api::{ShellKey, UnlockKey};
use librehup_screens_launcher::{LaunchableActivity, ProjectedApp};
use librehup_screens_settings::{SettingsSources, settings_app};
use librehup_screens_taskbar::ShownTrack;
use librehup_screens_templated_apps::{TemplateImages, TemplatedAppScreens};
use librehup_screens_theme::{VehicleLook, VehicleTheme};
use librehup_screens_vehicle::{
    DeviceFormats, HostedWindowFrames, Projection, ShellApp, VehicleApps, VehicleCalls,
    VehicleScreen,
};
use librehup_screens_vehicle_home::{CardContents, WindowContents};
use librehup_screens_vitals::vitals_app;
use librehup_settings_core::{
    AppAccessPolicy, CardsOnHome, DeviceStatus, IntegrationsAction, IntegrationsStatus,
    LayoutError, Settings, SettingsSource, Side, ThemedIconsReport, TimeOfDay,
};
use librehup_shell_model::{
    ActivityName, HomeApp, HomeApps, HostedApp, ProviderId, Shell, ShellWindow, WindowError,
    WindowRequest,
};
use librehup_templated_apps::{TemplatedAppCatalog, TemplatedAppId};
use librehup_vehicle_apps::{HomeChoices, OfferedCard};
use librehup_vehicle_data::VehicleDataSubscriber;

use crate::VehicleVideoError;
use crate::cards_on_home::cards_on_home_choice;
use crate::file_keeper::Kept;
use crate::home_apps_file::home_apps_choice;

pub(crate) struct VehicleView {
    screen: VehicleScreen,
    settings: SettingsSource,
    themed_icons: State<ThemedIconsReport>,
    integrations: State<IntegrationsStatus>,
}

pub(crate) struct AppSources {
    pub(crate) vehicle_data: VehicleDataSubscriber,
    pub(crate) cards_on_home: Kept<CardsOnHome>,
    pub(crate) home_apps: Kept<HomeApps<HomeApp>>,
    pub(crate) activities: Vec<LaunchableActivity>,
}

pub(crate) struct SettingsStart {
    pub(crate) settings: Settings,
    pub(crate) themed_icons: ThemedIconsReport,
    pub(crate) integrations: IntegrationsStatus,
    pub(crate) on_refused: Box<dyn Fn(LayoutError)>,
    pub(crate) on_integration: Box<dyn Fn(IntegrationsAction)>,
}

impl VehicleView {
    pub(crate) fn new(
        projection: Projection,
        settings: SettingsStart,
        sources: AppSources,
        time: TimeOfDay,
        facts: &ContextFacts,
        look: VehicleLook,
        calls: VehicleCalls,
    ) -> Result<Self, VehicleVideoError> {
        let SettingsStart {
            settings,
            themed_icons,
            integrations,
            on_refused,
            on_integration,
        } = settings;
        let settings = SettingsSource::new(settings);
        let (themed_icons, integrations) = (State::new(themed_icons), State::new(integrations));
        let card_apps = vec![
            vitals_app(
                sources.vehicle_data,
                &facts.locale,
                facts.language,
                facts.unit_names.clone(),
            )
            .map_err(VehicleVideoError::BuildApp)?,
        ];
        let offered_cards = OfferedCard::of_apps(&card_apps);
        let cards_on_home = cards_on_home_choice(
            sources.cards_on_home,
            offered_cards.iter().map(|card| &card.id),
        );
        let templated_app_screens = TemplatedAppScreens::new(&facts.locale, facts.language)
            .map_err(VehicleVideoError::BuildTemplatedAppScreens)?;
        let home_apps = home_apps_choice(sources.home_apps);
        let available_homes = State::new(Vec::new());
        let settings_app = settings_app(SettingsSources {
            settings: settings.clone(),
            on_refused,
            themed_icons: themed_icons.clone(),
            home: HomeChoices {
                apps: home_apps.clone(),
                available: available_homes.clone(),
                cards: cards_on_home.clone(),
                offered_cards,
            },
            integrations: integrations.clone(),
            on_integration,
            language: facts.language,
        })
        .map_err(VehicleVideoError::BuildApp)?;
        let screen = VehicleScreen::new(
            projection,
            &settings,
            VehicleApps {
                apps: [settings_app].into_iter().chain(card_apps).collect(),
                activities: sources.activities,
                templated_app_screens,
                cards_on_home,
                home_apps,
                available_homes,
            },
            DeviceFormats {
                hour_cycle: facts.hour_cycle,
                units: facts.measurement_system,
                language: facts.language,
            },
            time,
            look,
            calls,
        )
        .map_err(VehicleVideoError::BuildScreen)?;
        Ok(Self {
            screen,
            settings,
            themed_icons,
            integrations,
        })
    }

    pub(crate) fn settings_source(&self) -> SettingsSource {
        self.settings.clone()
    }

    pub(crate) fn set_themed_icons(&self, report: ThemedIconsReport) {
        self.themed_icons.set_if_changed(report);
    }

    pub(crate) fn set_integrations(&self, status: IntegrationsStatus) {
        self.integrations.set_if_changed(status);
    }

    pub(crate) fn composition(&self) -> impl FnMut(&mut Ui) + 'static {
        self.screen.composition()
    }

    pub(crate) fn follow_sources(&self) {
        self.screen.follow_sources();
    }

    pub(crate) fn follow_cards(&self) {
        self.screen.follow_cards();
    }

    pub(crate) fn theme(&self) -> VehicleTheme {
        self.screen.theme()
    }

    pub(crate) fn set_look(&self, look: VehicleLook) {
        self.screen.set_look(look);
    }

    pub(crate) fn set_projection(&self, projection: Projection) {
        self.screen.set_projection(projection);
    }

    pub(crate) fn set_time(&self, time: TimeOfDay) {
        self.screen.set_time(time);
    }

    pub(crate) fn set_device_status(&self, device: DeviceStatus) {
        self.screen.set_device_status(device);
    }

    pub(crate) fn set_vehicle_description(&self, description: &VehicleDescription) {
        let driver_side = match description.driver_position {
            DriverPosition::Left => Some(Side::Left),
            DriverPosition::Right => Some(Side::Right),
            DriverPosition::Center | DriverPosition::Unknown => None,
        };
        self.screen.set_reported_driver_side(driver_side);
        self.screen
            .set_reported_vehicle_shows_clock(description.receiver_status.shows_clock);
    }

    pub(crate) fn set_now_playing(&self, now_playing: Option<ShownTrack>) {
        self.screen.set_now_playing(now_playing);
    }

    pub(crate) fn press_key(&self, key: ShellKey) {
        self.screen.press_key(key);
    }

    pub(crate) fn set_app_access(&self, policy: AppAccessPolicy) {
        self.screen.set_app_access(policy);
    }

    pub(crate) fn set_session_locked(&self, locked: bool) {
        self.screen.set_session_locked(locked);
    }

    pub(crate) fn is_session_locked(&self) -> bool {
        self.screen.is_session_locked()
    }

    pub(crate) fn open_projected_app(&self, provider: ProviderId) {
        self.screen.open_projected_app(provider);
    }

    pub(crate) fn press_unlock_key(&self, key: UnlockKey) -> bool {
        self.screen.press_unlock_key(key)
    }

    pub(crate) fn advance(&self, passed: Duration) {
        self.screen.advance(passed);
    }

    pub(crate) fn next_advance(&self) -> Option<Duration> {
        self.screen.next_advance()
    }

    pub(crate) fn set_shell(&self, shell: Shell) {
        self.screen.set_shell(shell);
    }

    pub(crate) fn set_offered_homes(&self, offered: Vec<ProviderId>) {
        self.screen.set_offered_homes(offered);
    }

    pub(crate) fn set_projected_apps(&self, apps: Vec<ProjectedApp>) {
        self.screen.set_projected_apps(apps);
    }

    pub(crate) fn follow_home(&self) {
        self.screen.follow_home();
    }

    pub(crate) fn show_contents(&self, cards: CardContents, windows: WindowContents) {
        self.screen.set_card_contents(cards);
        self.screen.set_window_contents(windows);
    }

    pub(crate) fn apply_window_requests(
        &self,
        requests: Vec<WindowRequest<ProviderId>>,
    ) -> Vec<WindowError<ShellApp>> {
        self.screen.apply_window_requests(requests)
    }

    pub(crate) fn presser(
        &self,
    ) -> impl Fn(&ShellWindow<HostedApp>) -> Result<(), WindowError<ShellApp>> + 'static {
        self.screen.presser()
    }

    pub(crate) fn end_activity(&self, activity: ActivityName) -> Result<(), WindowError<ShellApp>> {
        self.screen.end_activity(activity)
    }

    pub(crate) fn activity_foregrounded(&self, activity: ActivityName, top_package: &str) {
        self.screen.activity_foregrounded(activity, top_package);
    }

    pub(crate) fn set_templated_apps(&self, catalog: TemplatedAppCatalog, images: TemplateImages) {
        self.screen.set_templated_app_images(images);
        self.screen.set_templated_apps(catalog);
    }

    pub(crate) fn set_templated_app_map_frame(
        &self,
        app: TemplatedAppId,
        frame: Option<StreamImage>,
    ) {
        self.screen.set_templated_app_map_frame(app, frame);
    }

    pub(crate) fn open_templated_app(&self, app: TemplatedAppId) {
        self.screen.open_templated_app(app);
    }

    pub(crate) fn end_templated_app(
        &self,
        app: TemplatedAppId,
    ) -> Result<(), WindowError<ShellApp>> {
        self.screen.end_templated_app(app)
    }

    pub(crate) fn shown_templated_apps(&self) -> Derived<BTreeSet<TemplatedAppId>> {
        self.screen.shown_templated_apps()
    }

    pub(crate) fn set_text_field(&self, window: ShellWindow<HostedApp>, field: Option<ShownField>) {
        self.screen.set_text_field(window, field);
    }

    pub(crate) fn follow_keyboard(&self) -> Result<(), NumberError> {
        self.screen.follow_keyboard()
    }

    pub(crate) fn hosted_window_frames(&self) -> HostedWindowFrames {
        self.screen.hosted_window_frames()
    }
}
