// SPDX-License-Identifier: GPL-3.0-only
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::num::NonZeroUsize;
use std::thread::JoinHandle;
use std::time::Instant;

use librehup_aap_driver::{Driver, MonotonicClock, command_channel};
use librehup_aap_session::Session;
use librehup_aap_vehicle_services::VehicleServiceError;
use librehup_aosp_host::{LOG_TAG, Priority, log_warning, worker_result, write_log};
use librehup_aosp_wireless::AospPlatform;
use librehup_projection_api::{ProjectionMode, ProjectionSession, SessionId, Transport};
use librehup_projection_core::Connection;
use librehup_usb_transport::AccessoryStream;
use librehup_vehicle_data::{VehicleDataPublisher, VehicleDataSubscriber, vehicle_data_flow};
use librehup_vehicle_video::RunId;
use librehup_wireless_transport::{SocketBufferError, WirelessConnection, receive_buffer_capacity};

use crate::SessionStartError;
use crate::aap_identity::CertificateKeeperError;
use crate::certificate_update::SharedIdentityStore;
use crate::inbox::Inbox;
use crate::material::MaterialCache;
use crate::session_keys::UnlockPromptTracker;
use crate::session_playback::SessionPlayback;
use crate::speed_estimate::SpeedEstimate;
use crate::vehicle_services::{Commander, DriveError, Failure};
use crate::vehicle_session::VehicleSession;
use crate::video_encoding::OfferEncoders;
use crate::worker::WorkerMessage;

pub(crate) struct ActiveSession {
    pub(crate) id: SessionId,
    pub(crate) mode: ProjectionMode,
    pub(crate) commands: Commander,
    pub(crate) thread: Option<JoinHandle<()>>,
    pub(crate) vehicle: VehicleSession,
    pub(crate) playback: SessionPlayback,
    pub(crate) unlock_prompt: UnlockPromptTracker<RunId>,
    _speed_estimate: Option<SpeedEstimate>,
}

struct PreparedSession {
    session: Session<Connection<Failure>, VehicleServiceError>,
    vehicle_data: VehicleDataSubscriber,
    speed_publisher: VehicleDataPublisher,
    encoders: OfferEncoders,
}

pub(crate) struct StartFailure {
    pub(crate) transport: Transport,
    pub(crate) error: SessionStartError,
}

pub(crate) fn start_stream(
    stream: AccessoryStream,
    transport: Transport,
    id: SessionId,
    mode: ProjectionMode,
    material: &mut MaterialCache,
    identity_store: Result<&SharedIdentityStore, &CertificateKeeperError>,
    messages: &Inbox<WorkerMessage>,
) -> Result<ActiveSession, StartFailure> {
    let prepared = match prepare(transport.clone(), id, material, identity_store) {
        Ok(prepared) => prepared,
        Err(error) => return Err(StartFailure { transport, error }),
    };
    let parts = match stream.into_parts() {
        Ok(parts) => parts,
        Err(error) => {
            return Err(StartFailure {
                transport,
                error: SessionStartError::AccessorySplit(error),
            });
        }
    };
    let driver = Driver::new(parts.reader, parts.writer, parts.read_capacity, move || {
        parts.cancellation.cancel()
    });
    spawn(driver, prepared, id, mode, transport, messages)
}

pub(crate) fn start_wireless(
    connection: WirelessConnection<AospPlatform>,
    transport: Transport,
    id: SessionId,
    mode: ProjectionMode,
    material: &mut MaterialCache,
    identity_store: Result<&SharedIdentityStore, &CertificateKeeperError>,
    messages: &Inbox<WorkerMessage>,
) -> Result<ActiveSession, StartFailure> {
    let prepared = match prepare(transport.clone(), id, material, identity_store) {
        Ok(prepared) => prepared,
        Err(error) => return Err(StartFailure { transport, error }),
    };
    let reader = match connection.stream().try_clone() {
        Ok(reader) => reader,
        Err(error) => {
            return Err(StartFailure {
                transport,
                error: SessionStartError::Stream(error),
            });
        }
    };
    let cancellation = match connection.stream().try_clone() {
        Ok(cancellation) => cancellation,
        Err(error) => {
            return Err(StartFailure {
                transport,
                error: SessionStartError::Stream(error),
            });
        }
    };
    let capacity = match receive_buffer_capacity(connection.stream()) {
        Ok(capacity) => capacity,
        Err(error) => {
            return Err(StartFailure {
                transport,
                error: SessionStartError::Buffer(error),
            });
        }
    };
    let Some(read_capacity) = NonZeroUsize::new(capacity) else {
        return Err(StartFailure {
            transport,
            error: SessionStartError::Buffer(SocketBufferError::Invalid(0)),
        });
    };
    let driver = Driver::new(reader, connection, read_capacity, move || {
        let text = format!("session {} closing projection TCP socket", id.as_u64());
        if let Err(error) = write_log(Priority::Info, LOG_TAG, &text) {
            log_warning("cannot write TCP close log", &error);
        }
        cancellation.shutdown(Shutdown::Both)
    });
    spawn(driver, prepared, id, mode, transport, messages)
}

fn prepare(
    transport: Transport,
    id: SessionId,
    stored: &mut MaterialCache,
    identity_store: Result<&SharedIdentityStore, &CertificateKeeperError>,
) -> Result<PreparedSession, SessionStartError> {
    stored.with_material(identity_store, SessionStartError::Material, |material| {
        let identity = material.identity();
        let (publisher, vehicle_data) = vehicle_data_flow();
        let speed_publisher = publisher.clone();
        let (config, encoders) = material.config(publisher)?;
        let mut projection = Connection::new();
        projection
            .open_assigned(transport, id)
            .map_err(SessionStartError::Open)?;
        projection
            .consent_granted(id)
            .map_err(SessionStartError::Consent)?;
        let start = Instant::now();
        let session = Session::new(identity, config, projection, id, move || {
            let elapsed = start.elapsed();
            elapsed.as_secs() ^ u64::from(elapsed.subsec_nanos())
        })
        .map_err(SessionStartError::Session)?;
        Ok(PreparedSession {
            session,
            vehicle_data,
            speed_publisher,
            encoders,
        })
    })
}

fn spawn<R, W, F>(
    driver: Driver<R, W, F>,
    prepared: PreparedSession,
    id: SessionId,
    mode: ProjectionMode,
    transport: Transport,
    messages: &Inbox<WorkerMessage>,
) -> Result<ActiveSession, StartFailure>
where
    R: Read + Send + 'static,
    W: Write + Send + 'static,
    F: Fn() -> io::Result<()> + Send + Sync + 'static,
{
    let PreparedSession {
        session,
        vehicle_data,
        speed_publisher,
        encoders,
    } = prepared;
    let (commander, commands) = command_channel();
    let clock = MonotonicClock::new();
    let observer_messages = messages.clone();
    let finished_messages = messages.clone();
    let thread = std::thread::Builder::new().spawn(move || {
        let running = worker_result(|| {
            driver.run(session, clock, commands, move |event| {
                observer_messages.post(WorkerMessage::SessionEvent { id, event });
            })
        });
        let outcome = match running {
            Ok(outcome) => outcome,
            Err(_) => Err(DriveError::DriverStopped),
        };
        finished_messages.post(WorkerMessage::SessionFinished { id, outcome });
    });
    match thread {
        Ok(thread) => {
            let speed_estimate = (mode == ProjectionMode::Normal)
                .then(|| SpeedEstimate::start(&vehicle_data, speed_publisher, id, messages.clone()))
                .flatten();
            Ok(ActiveSession {
                _speed_estimate: speed_estimate,
                id,
                mode,
                vehicle: VehicleSession::new(
                    id,
                    mode,
                    commander.clone(),
                    messages.clone(),
                    vehicle_data,
                    encoders,
                ),
                playback: SessionPlayback::new(commander.clone(), clock),
                unlock_prompt: UnlockPromptTracker::new(),
                commands: commander,
                thread: Some(thread),
            })
        }
        Err(error) => Err(StartFailure {
            transport,
            error: SessionStartError::Spawn(error),
        }),
    }
}
