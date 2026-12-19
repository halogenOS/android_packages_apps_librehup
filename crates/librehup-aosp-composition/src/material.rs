// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

use jni::objects::JString;
use jni::{jni_sig, jni_str};
use librehup_aap_protocol::{GeneratedIdentity, Identity, SetupError};
use librehup_aap_session::Config;
use librehup_aap_vehicle_services::{VehicleServiceError, vehicle_services};
use librehup_aosp_host::{call_java, java_vm, log_warning};
use librehup_vehicle_data::VehicleDataPublisher;

use crate::aap_identity::CertificateKeeperError;
use crate::certificate_update::SharedIdentityStore;
use crate::event::SessionStartError;
use crate::installation::{InstallationError, InstallationId};
use crate::storage::{PrivateInstallationStore, StorageError};
use crate::video_encoding::{OfferEncoders, offer_encoders};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IdentitySource {
    Stored,
    GeneratedFallback,
}

struct LoadedMaterial {
    material: SessionMaterial,
    source: IdentitySource,
}

#[derive(Default)]
pub(crate) struct MaterialCache {
    stored: Option<SessionMaterial>,
}

impl MaterialCache {
    pub(crate) fn ensure_loaded(
        &mut self,
        identity_store: Result<&SharedIdentityStore, &CertificateKeeperError>,
    ) -> Result<(), MaterialError> {
        if self.stored.is_some() {
            return Ok(());
        }
        let loaded = SessionMaterial::load(identity_store)?;
        self.keep_if_stored(loaded);
        Ok(())
    }

    pub(crate) fn with_material<R, E>(
        &mut self,
        identity_store: Result<&SharedIdentityStore, &CertificateKeeperError>,
        map_err: impl FnOnce(MaterialError) -> E,
        use_material: impl FnOnce(&SessionMaterial) -> Result<R, E>,
    ) -> Result<R, E> {
        if let Some(material) = &self.stored {
            return use_material(material);
        }
        let loaded = SessionMaterial::load(identity_store).map_err(map_err)?;
        let result = use_material(&loaded.material);
        self.keep_if_stored(loaded);
        result
    }

    pub(crate) fn invalidate(&mut self) {
        self.stored = None;
    }

    fn keep_if_stored(&mut self, loaded: LoadedMaterial) {
        self.stored = match loaded.source {
            IdentitySource::Stored => Some(loaded.material),
            IdentitySource::GeneratedFallback => None,
        };
    }
}

pub(crate) struct SessionMaterial {
    identity: Identity,
    device_name: String,
    installation_id: InstallationId,
}

impl SessionMaterial {
    fn load(
        identity_store: Result<&SharedIdentityStore, &CertificateKeeperError>,
    ) -> Result<LoadedMaterial, MaterialError> {
        let (identity, source) = load_identity(identity_store)?;
        let mut store = PrivateInstallationStore::new().map_err(MaterialError::Storage)?;
        let installation_id =
            InstallationId::load(&mut store).map_err(MaterialError::Installation)?;
        let material = Self {
            identity,
            device_name: device_name()?,
            installation_id,
        };
        Ok(LoadedMaterial { material, source })
    }

    pub(crate) const fn identity(&self) -> &Identity {
        &self.identity
    }

    pub(crate) fn config(
        &self,
        vehicle_data: VehicleDataPublisher,
    ) -> Result<(Config<VehicleServiceError>, OfferEncoders), SessionStartError> {
        let encoders = offer_encoders().map_err(SessionStartError::CodecDiscovery)?;
        let config = Config::new(
            self.device_name.clone(),
            self.installation_id.to_string(),
            encoders.offers(),
            vehicle_services(vehicle_data),
        )
        .map_err(SessionStartError::Configuration)?;
        Ok((config, encoders))
    }
}

fn load_identity(
    identity_store: Result<&SharedIdentityStore, &CertificateKeeperError>,
) -> Result<(Identity, IdentitySource), MaterialError> {
    match identity_store {
        Ok(shared) => match shared.with(|guarded| guarded.load_identity()) {
            Ok(Some(loaded)) => return Ok((loaded.identity, IdentitySource::Stored)),
            Ok(None) => {}
            Err(error) => log_fallback(&error),
        },
        Err(error) => log_fallback(error),
    }
    Identity::generate()
        .map(GeneratedIdentity::into_identity)
        .map(|identity| (identity, IdentitySource::GeneratedFallback))
        .map_err(MaterialError::Generate)
}

fn log_fallback(error: &dyn StdError) {
    log_warning(
        "cannot load the stored AAP TLS identity; falling back to a generated identity",
        error,
    );
}

fn device_name() -> Result<String, MaterialError> {
    let vm = java_vm().ok_or(MaterialError::HostUnavailable)?;
    let model = call_java(vm, |env| {
        let model = env
            .get_static_field(
                jni_str!("android/os/Build"),
                jni_str!("MODEL"),
                jni_sig!("Ljava/lang/String;"),
            )?
            .l()?;
        // SAFETY: The resolved static field is android.os.Build.MODEL, whose declared type is
        // String. into_raw transfers this live local reference without creating another owner.
        let model = unsafe { JString::from_raw(env, model.into_raw()) };
        let model = model.mutf8_chars(env)?.to_str().into_owned();
        Ok(model)
    })
    .map_err(MaterialError::ReadDeviceName)?;
    if model.is_empty() {
        return Err(MaterialError::EmptyDeviceName);
    }
    Ok(model)
}

#[derive(Debug)]
pub enum MaterialError {
    HostUnavailable,
    ReadDeviceName(jni::errors::Error),
    EmptyDeviceName,
    Generate(SetupError),
    Storage(StorageError),
    Installation(InstallationError),
}

impl Display for MaterialError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::HostUnavailable => formatter.write_str("the Java VM is unavailable"),
            Self::ReadDeviceName(_) => formatter.write_str("cannot read the device model"),
            Self::EmptyDeviceName => formatter.write_str("the device model is empty"),
            Self::Generate(_) => {
                formatter.write_str("cannot create the TLS identity of the session")
            }
            Self::Storage(_) => formatter.write_str("cannot open the private installation store"),
            Self::Installation(_) => formatter.write_str("cannot load the installation id"),
        }
    }
}

impl StdError for MaterialError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::ReadDeviceName(error) => Some(error),
            Self::Generate(error) => Some(error),
            Self::Storage(error) => Some(error),
            Self::Installation(error) => Some(error),
            Self::HostUnavailable | Self::EmptyDeviceName => None,
        }
    }
}
