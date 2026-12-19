// SPDX-License-Identifier: GPL-3.0-only
use std::error::Error as StdError;
use std::fmt::{Display, Formatter};
use std::io;
use std::net::{Shutdown, TcpStream};
use std::num::TryFromIntError;
use std::os::fd::IntoRawFd;

use jni::objects::{Global, JObject, JObjectArray, JString, JValue};
use jni::signature::ReturnType;
use jni::strings::JNIStr;
use jni::{Env, JavaVM, jni_sig, jni_str};
use librehup_aosp_host::{LOG_TAG, Priority, call_java, load_app_class, log_warning, write_log};
use librehup_cause_chain::CauseChain;
use librehup_wireless_transport::{
    AccessPoint, BluetoothAddress, BluetoothError, BridgeBuffers, BridgeSocket, Frequency,
    InterfaceName, NetworkBlocks, NetworkRequestError, Platform, ProjectionAddress, RouteKind,
    ServiceUuid, SocketBinding, VehicleNetworkState, Vpn, VpnRoute,
};

use crate::PathRun;
use crate::aosp::ProjectionError;
use crate::aosp::constants;
use crate::aosp::socket::ProjectionSocket;
use crate::aosp::specifier::{prefer_frequency, specifier_builder};
use crate::cancellation::{self, Held, PathResource, PathStopped, ResourceKind};
use crate::connect_abort::{AbortTrigger, ConnectAbort, ConnectFailure};
use crate::wifi_handover::{PathKind, WifiHandover, WifiLeaseHandle};

const WIRELESS_GLUE: &JNIStr = jni_str!("org.halogenos.librehup.WirelessGlue");
const DIAL_BRIDGE: &JNIStr = jni_str!("dialBridge");
const LISTEN_BRIDGE: &JNIStr = jni_str!("listenBridge");

pub struct AospPlatform {
    vm: JavaVM,
    context: Global<JObject<'static>>,
    cancellation: PathCancellation,
    run: Option<PathRun>,
    claimant: Option<(PathKind, BluetoothAddress)>,
    wifi_handover: WifiHandover<JavaObject>,
}

impl AospPlatform {
    pub(crate) fn new(env: &mut Env<'_>, context: &JObject<'_>) -> jni::errors::Result<Self> {
        let vm = env.get_java_vm()?;
        Ok(Self {
            cancellation: PathCancellation::new(),
            run: None,
            claimant: None,
            wifi_handover: WifiHandover::new(),
            vm,
            context: env.new_global_ref(context)?,
        })
    }

    pub(crate) fn for_path(
        &self,
        run: PathRun,
        claimant: Option<(PathKind, BluetoothAddress)>,
    ) -> jni::errors::Result<(Self, PathCancellation)> {
        let cancellation = PathCancellation::new();
        let context = call_java(&self.vm, |env| env.new_global_ref(&self.context))?;
        let platform = Self {
            vm: self.vm.clone(),
            context,
            cancellation: cancellation.clone(),
            run: Some(run),
            claimant,
            wifi_handover: self.wifi_handover.clone(),
        };
        Ok((platform, cancellation))
    }

    pub(crate) fn wifi_handover(&self) -> WifiHandover<JavaObject> {
        self.wifi_handover.clone()
    }

    pub(crate) fn java_vm(&self) -> JavaVM {
        self.vm.clone()
    }

    fn bonded(&self, vehicle: &BluetoothAddress) -> Result<bool, AospError> {
        call_java(&self.vm, |env| {
            let class = load_app_class(env, WIRELESS_GLUE)?;
            let address = env.new_string(vehicle.as_str())?;
            env.call_static_method(
                &class,
                jni_str!("bondState"),
                jni_sig!(
                    (context: Context, address: JString) -> jint,
                    type_map = { Context => android.content.Context }
                ),
                &[
                    JValue::Object(self.context.as_obj()),
                    JValue::Object(&address),
                ],
            )?
            .i()
        })
        .map(|state| state == constants::BOND_BONDED)
        .map_err(|cause| AospError::Jni {
            operation: JavaOperation::ReadBond,
            cause,
        })
    }

    fn open_bridge(
        &self,
        factory: &JNIStr,
        operation: JavaOperation,
        vehicle: &BluetoothAddress,
        service: ServiceUuid,
        bridge: &BridgeSocket,
        buffers: BridgeBuffers,
    ) -> Result<BluetoothLease, BluetoothError<AospError>> {
        if !self.bonded(vehicle).map_err(BluetoothError::Platform)? {
            return Err(BluetoothError::NotPaired);
        }
        self.bridge(factory, operation, vehicle, service, bridge, buffers)
            .map_err(BluetoothError::Platform)
    }

    fn bridge(
        &self,
        factory: &JNIStr,
        operation: JavaOperation,
        vehicle: &BluetoothAddress,
        service: ServiceUuid,
        bridge: &BridgeSocket,
        buffers: BridgeBuffers,
    ) -> Result<BluetoothLease, AospError> {
        self.cancellation.ensure_running()?;
        let java_bridge = bridge.try_clone().map_err(AospError::Bridge)?;
        let inbound_buffer_size =
            i32::try_from(buffers.inbound()).map_err(AospError::BufferSize)?;
        let outbound_buffer_size =
            i32::try_from(buffers.outbound()).map_err(AospError::BufferSize)?;
        let object = call_java(&self.vm, |env| {
            let class = load_app_class(env, WIRELESS_GLUE)?;
            let signature = jni_sig!(
                (
                    context: Context,
                    address: JString,
                    service_most: jlong,
                    service_least: jlong,
                    bridge_fd: jint,
                    inbound_buffer_size: jint,
                    outbound_buffer_size: jint
                ) -> BluetoothBridge,
                type_map = {
                    Context => android.content.Context,
                    BluetoothBridge => org.halogenos.librehup.BluetoothBridge,
                }
            );
            let method = env.get_static_method_id(&class, factory, signature)?;
            let address = env.new_string(vehicle.as_str())?;
            let arguments = [
                JValue::Object(self.context.as_obj()),
                JValue::Object(&address),
                JValue::Long(unsigned_java(service.most_significant_bits())),
                JValue::Long(unsigned_java(service.least_significant_bits())),
                JValue::Int(java_bridge.into_raw_fd()),
                JValue::Int(inbound_buffer_size),
                JValue::Int(outbound_buffer_size),
            ];
            let raw_arguments: Vec<_> = arguments.iter().map(JValue::as_jni).collect();
            // SAFETY: The class and method were resolved above with this exact signature. Kotlin
            // adopts the descriptor before any other operation, including on exceptional exits.
            let object = unsafe {
                env.call_static_method_unchecked(
                    &class,
                    method,
                    ReturnType::Object,
                    &raw_arguments,
                )?
            }
            .l()?;
            env.new_global_ref(object)
        })
        .map_err(|cause| AospError::Jni { operation, cause })?;
        let lease = JavaLease(JavaObject {
            vm: self.vm.clone(),
            object,
            close: JavaOperation::CloseBluetooth,
        });
        let held = self.hold(ResourceKind::Bluetooth, &lease)?;
        self.cancellation.ensure_running()?;
        call_java(&self.vm, |env| {
            env.call_method(&lease.0.object, jni_str!("connect"), jni_sig!("()V"), &[])?
                .v()
        })
        .map_err(|cause| AospError::Jni { operation, cause })?;
        Ok(BluetoothLease {
            _lease: lease,
            _held: held,
        })
    }

    fn hold(
        &self,
        kind: ResourceKind,
        lease: &JavaLease,
    ) -> Result<Held<ActiveResource>, AospError> {
        let resource = ActiveResource::Java(lease.0.duplicate()?);
        Ok(self.cancellation.hold(kind, resource)?)
    }
}

pub(crate) type PathCancellation = cancellation::PathCancellation<ActiveResource>;

pub(crate) fn cancel_path(cancellation: &PathCancellation) -> Result<(), AospError> {
    cancellation.cancel().map_err(AospError::Cancellation)
}

pub(crate) fn close_listen_servers_on(vm: &JavaVM) -> Result<(), AospError> {
    call_java(vm, |env| {
        let class = load_app_class(env, WIRELESS_GLUE)?;
        env.call_static_method(&class, jni_str!("closeListenServers"), jni_sig!("()V"), &[])?
            .v()
    })
    .map_err(|cause| AospError::Jni {
        operation: JavaOperation::CloseListenServers,
        cause,
    })
}

pub(crate) enum ActiveResource {
    Java(JavaObject),
    Connect(AbortTrigger),
    Socket(TcpStream),
}

impl PathResource for ActiveResource {
    type Error = AospError;

    fn release(self) -> Result<(), Self::Error> {
        match self {
            Self::Java(object) => object.close(),
            Self::Connect(trigger) => trigger.pull().map_err(AospError::AbortConnect),
            Self::Socket(socket) => socket.shutdown(Shutdown::Both).map_err(AospError::Shutdown),
        }
    }
}

pub(crate) struct JavaObject {
    vm: JavaVM,
    object: Global<JObject<'static>>,
    close: JavaOperation,
}

impl JavaObject {
    fn duplicate(&self) -> Result<Self, AospError> {
        let object =
            call_java(&self.vm, |env| env.new_global_ref(&self.object)).map_err(|cause| {
                AospError::Jni {
                    operation: self.close,
                    cause,
                }
            })?;
        Ok(Self {
            vm: self.vm.clone(),
            object,
            close: self.close,
        })
    }

    fn close(&self) -> Result<(), AospError> {
        if self.close == JavaOperation::CloseWifi
            && let Err(error) = write_log(Priority::Info, LOG_TAG, "releasing vehicle Wi-Fi lease")
        {
            log_warning("cannot write Wi-Fi lease release log", &error);
        }
        call_java(&self.vm, |env| {
            env.call_method(&self.object, jni_str!("close"), jni_sig!("()V"), &[])?
                .v()
        })
        .map_err(|cause| AospError::Jni {
            operation: self.close,
            cause,
        })
    }

    fn retain_wifi(&self) -> Result<Option<Self>, AospError> {
        let retained = call_java(&self.vm, |env| {
            let object = env
                .call_method(
                    &self.object,
                    jni_str!("retain"),
                    jni_sig!(
                        () -> WifiLease,
                        type_map = { WifiLease => org.halogenos.librehup.WifiLease }
                    ),
                    &[],
                )?
                .l()?;
            if object.is_null() {
                Ok(None)
            } else {
                env.new_global_ref(object).map(Some)
            }
        })
        .map_err(|cause| AospError::Jni {
            operation: JavaOperation::RequestWifi,
            cause,
        })?;
        Ok(retained.map(|object| Self {
            vm: self.vm.clone(),
            object,
            close: JavaOperation::CloseWifi,
        }))
    }
}

impl WifiLeaseHandle for JavaObject {
    type Error = AospError;

    fn retain(&self) -> Result<Option<Self>, Self::Error> {
        self.retain_wifi()
    }

    fn close(self) -> Result<(), Self::Error> {
        Self::close(&self)
    }

    fn log_drop_failure(error: &Self::Error) {
        log_warning("cannot close a handed-over Wi-Fi request", error);
    }
}

struct JavaLease(JavaObject);

impl Drop for JavaLease {
    fn drop(&mut self) {
        if let Err(error) = JavaObject::close(&self.0) {
            log_warning("cannot close a wireless request", &error);
        }
    }
}

pub struct BluetoothLease {
    _lease: JavaLease,
    _held: Held<ActiveResource>,
}

pub struct NetworkLease {
    lease: JavaLease,
    handle: u64,
    _held: Held<ActiveResource>,
    _tracked: Option<TrackedWifi>,
}

struct TrackedWifi {
    run: PathRun,
    handover: WifiHandover<JavaObject>,
}

impl Drop for TrackedWifi {
    fn drop(&mut self) {
        self.handover.untrack(self.run);
    }
}

impl Platform for AospPlatform {
    type BluetoothLease = BluetoothLease;
    type NetworkLease = NetworkLease;
    type Error = AospError;

    fn dial_bluetooth(
        &mut self,
        vehicle: &BluetoothAddress,
        service: ServiceUuid,
        bridge: BridgeSocket,
        buffers: BridgeBuffers,
    ) -> Result<Self::BluetoothLease, BluetoothError<Self::Error>> {
        self.open_bridge(
            DIAL_BRIDGE,
            JavaOperation::DialBluetooth,
            vehicle,
            service,
            &bridge,
            buffers,
        )
    }

    fn listen_bluetooth(
        &mut self,
        vehicle: &BluetoothAddress,
        service: ServiceUuid,
        bridge: BridgeSocket,
        buffers: BridgeBuffers,
    ) -> Result<Self::BluetoothLease, BluetoothError<Self::Error>> {
        self.open_bridge(
            LISTEN_BRIDGE,
            JavaOperation::ListenBluetooth,
            vehicle,
            service,
            &bridge,
            buffers,
        )
    }

    fn request_network(
        &mut self,
        access_point: &AccessPoint,
        frequency: Option<Frequency>,
    ) -> Result<Self::NetworkLease, NetworkRequestError<Self::Error>> {
        self.cancellation
            .ensure_running()
            .map_err(|stopped| NetworkRequestError::Platform(stopped.into()))?;
        let builder = call_java(&self.vm, |env| specifier_builder(env, access_point))
            .map_err(|cause| wifi_failure(JavaOperation::RequestWifi, cause))?;
        if let Some(frequency) = frequency {
            call_java(&self.vm, |env| prefer_frequency(env, &builder, frequency)).map_err(
                |cause| match cause {
                    jni::errors::Error::CaughtJavaException { .. } => {
                        NetworkRequestError::FrequencyRejected
                    }
                    cause => wifi_failure(JavaOperation::RequestWifi, cause),
                },
            )?;
        }
        let object = call_java(&self.vm, |env| {
            let specifier = env
                .call_method(
                    &builder,
                    jni_str!("build"),
                    jni_sig!("()Landroid/net/wifi/WifiNetworkSpecifier;"),
                    &[],
                )?
                .l()?;
            let class = load_app_class(env, WIRELESS_GLUE)?;
            let lease = env.call_static_method(
                &class,
                jni_str!("requestWifi"),
                jni_sig!(
                    (context: Context, specifier: WifiNetworkSpecifier) -> WifiLease,
                    type_map = {
                        Context => android.content.Context,
                        WifiNetworkSpecifier => android.net.wifi.WifiNetworkSpecifier,
                        WifiLease => org.halogenos.librehup.WifiLease,
                    }
                ),
                &[
                    JValue::Object(self.context.as_obj()),
                    JValue::Object(&specifier),
                ],
            )?;
            env.new_global_ref(lease.l()?)
        })
        .map_err(|cause| wifi_failure(JavaOperation::RequestWifi, cause));
        if let Some((kind, vehicle)) = &self.claimant
            && let Err(error) = self.wifi_handover.release_claimed(*kind, vehicle)
        {
            log_warning("cannot release a handed-over Wi-Fi request", &error);
        }
        let object = object?;
        let lease = JavaLease(JavaObject {
            vm: self.vm.clone(),
            object,
            close: JavaOperation::CloseWifi,
        });
        let held = self
            .hold(ResourceKind::Wifi, &lease)
            .map_err(NetworkRequestError::Platform)?;
        let tracked = if let Some(run) = self.run {
            let observer = lease.0.duplicate().map_err(NetworkRequestError::Platform)?;
            self.wifi_handover.track(run, observer);
            Some(TrackedWifi {
                run,
                handover: self.wifi_handover.clone(),
            })
        } else {
            None
        };
        self.cancellation
            .ensure_running()
            .map_err(|stopped| NetworkRequestError::Platform(stopped.into()))?;
        let handle = call_java(&self.vm, |env| {
            env.call_method(
                &lease.0.object,
                jni_str!("networkHandle"),
                jni_sig!("()J"),
                &[],
            )?
            .j()
        })
        .map_err(|cause| wifi_failure(JavaOperation::AwaitWifi, cause))?;
        Ok(NetworkLease {
            lease,
            handle: unsigned_java_inverse(handle),
            _held: held,
            _tracked: tracked,
        })
    }

    fn vehicle_network(
        &mut self,
        network: &Self::NetworkLease,
        endpoint: ProjectionAddress,
    ) -> Result<VehicleNetworkState, Self::Error> {
        call_java(&self.vm, |env| {
            let host = env.new_string(endpoint.socket_addr().ip().to_string())?;
            let facts = env
                .call_method(
                    &network.lease.0.object,
                    jni_str!("vehicleNetwork"),
                    jni_sig!(
                        (endpoint_host: JString) -> VehicleNetworkFacts,
                        type_map = { VehicleNetworkFacts => org.halogenos.librehup.VehicleNetworkFacts }
                    ),
                    &[JValue::Object(&host)],
                )?
                .l()?;
            let fact = |env: &mut Env<'_>, name: &JNIStr| {
                env.call_method(&facts, name, jni_sig!("()Z"), &[])?.z()
            };
            let can_bypass_vpn = fact(env, jni_str!("getCanBypassVpn"))?;
            let blocks = NetworkBlocks {
                lockdown_vpn: fact(env, jni_str!("getBlockedByLockdownVpn"))?,
                other_restriction: fact(env, jni_str!("getBlockedByOtherReason"))?,
            };
            let vpn_applies = fact(env, jni_str!("getVpnApplies"))?;
            let routes = env
                .call_method(
                    &facts,
                    jni_str!("getVpnRoutes"),
                    jni_sig!("()[Lorg/halogenos/librehup/VpnRouteFact;"),
                    &[],
                )?
                .l()?;
            let routes = env.cast_local::<JObjectArray>(routes)?;
            let routes = (0..routes.len(env)?)
                .map(|index| {
                    let route = routes.get_element(env, index)?;
                    let number = |env: &mut Env<'_>, name: &JNIStr| {
                        env.call_method(&route, name, jni_sig!("()I"), &[])?.i()
                    };
                    Ok(JavaRoute {
                        prefix_length: number(env, jni_str!("getPrefixLength"))?,
                        kind: number(env, jni_str!("getType"))?,
                    })
                })
                .collect::<jni::errors::Result<Vec<_>>>()?;
            let interface = env
                .call_method(
                    &facts,
                    jni_str!("getInterfaceName"),
                    jni_sig!("()Ljava/lang/String;"),
                    &[],
                )?
                .l()?;
            let interface = env.cast_local::<JString>(interface)?;
            let interface = if interface.is_null() {
                None
            } else {
                InterfaceName::new(interface.try_to_string(env)?)
            };
            Ok((
                blocks,
                can_bypass_vpn,
                vpn_applies.then_some(routes),
                interface,
            ))
        })
        .map_err(|cause| AospError::Jni {
            operation: JavaOperation::ReadVehicleNetwork,
            cause,
        })
        .and_then(|(blocks, can_bypass_vpn, vpn_routes, interface)| {
            let vpn = match vpn_routes {
                Some(routes) => Vpn::Applies {
                    routes_to_vehicle: routes
                        .into_iter()
                        .map(JavaRoute::read)
                        .collect::<Result<_, _>>()?,
                },
                None => Vpn::Absent,
            };
            Ok(VehicleNetworkState {
                blocks,
                can_bypass_vpn,
                vpn,
                interface,
            })
        })
    }

    fn connect_projection(
        &mut self,
        endpoint: ProjectionAddress,
        network: &Self::NetworkLease,
        binding: &SocketBinding,
    ) -> Result<TcpStream, Self::Error> {
        self.cancellation.ensure_running()?;
        let socket = ProjectionSocket::new(endpoint).map_err(AospError::Projection)?;
        socket
            .bind(network.handle, binding)
            .map_err(AospError::Projection)?;
        let abort = ConnectAbort::new().map_err(connect_failure)?;
        let trigger = abort.trigger().map_err(connect_failure)?;
        self.cancellation
            .keep(ResourceKind::Socket, ActiveResource::Connect(trigger))?;
        let stream = socket.connect(&abort).map_err(|error| match error {
            ProjectionError::Connect(ConnectFailure::Aborted) => {
                AospError::Stopped { unreleased: None }
            }
            error => AospError::Projection(error),
        })?;
        let shutdown = stream
            .try_clone()
            .map_err(|error| AospError::Projection(ProjectionError::Duplicate(error)))?;
        self.cancellation
            .keep(ResourceKind::Socket, ActiveResource::Socket(shutdown))?;
        Ok(stream)
    }
}

struct JavaRoute {
    prefix_length: i32,
    kind: i32,
}

impl JavaRoute {
    fn read(self) -> Result<VpnRoute, AospError> {
        let kind = match self.kind {
            constants::RTN_UNICAST => RouteKind::Unicast,
            constants::RTN_THROW => RouteKind::Throw,
            constants::RTN_UNREACHABLE => RouteKind::Unreachable,
            _ => RouteKind::Unknown,
        };
        let prefix_length = u8::try_from(self.prefix_length).map_err(AospError::RoutePrefix)?;
        Ok(VpnRoute {
            prefix_length,
            kind,
        })
    }
}

const fn unsigned_java(value: u64) -> i64 {
    i64::from_ne_bytes(value.to_ne_bytes())
}

const fn unsigned_java_inverse(value: i64) -> u64 {
    u64::from_ne_bytes(value.to_ne_bytes())
}

fn connect_failure(failure: ConnectFailure) -> AospError {
    AospError::Projection(ProjectionError::Connect(failure))
}

fn wifi_failure(
    operation: JavaOperation,
    cause: jni::errors::Error,
) -> NetworkRequestError<AospError> {
    NetworkRequestError::Platform(AospError::Jni { operation, cause })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JavaOperation {
    ReadBond,
    DialBluetooth,
    ListenBluetooth,
    RequestWifi,
    AwaitWifi,
    ReadVehicleNetwork,
    CloseBluetooth,
    CloseListenServers,
    CloseWifi,
}

#[derive(Debug)]
pub enum AospError {
    Bridge(io::Error),
    BufferSize(TryFromIntError),
    Jni {
        operation: JavaOperation,
        cause: jni::errors::Error,
    },
    Projection(ProjectionError),
    AbortConnect(io::Error),
    Shutdown(io::Error),
    RoutePrefix(TryFromIntError),
    Stopped {
        unreleased: Option<Box<AospError>>,
    },
    Cancellation(Vec<AospError>),
}

impl AospError {
    #[must_use]
    pub fn is_projection_refused(&self) -> bool {
        matches!(self, Self::Projection(error) if error.is_connection_refused())
    }
}

impl From<PathStopped<Self>> for AospError {
    fn from(stopped: PathStopped<Self>) -> Self {
        Self::Stopped {
            unreleased: stopped.unreleased.map(Box::new),
        }
    }
}

impl Display for AospError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bridge(_) => {
                formatter.write_str("cannot duplicate the Bluetooth bridge descriptor")
            }
            Self::Stopped { unreleased: None } => {
                formatter.write_str("the wireless path was told to stop")
            }
            Self::Stopped {
                unreleased: Some(_),
            } => formatter.write_str(
                "the wireless path was told to stop and cannot release what it opened afterwards",
            ),
            Self::Cancellation(failures) => {
                formatter.write_str("cannot release the resources of the wireless path")?;
                failures
                    .iter()
                    .skip(1)
                    .try_for_each(|other| write!(formatter, "; also ({})", CauseChain(other)))
            }
            Self::BufferSize(_) => {
                formatter.write_str("the Kotlin copy buffer size is unrepresentable")
            }
            Self::Jni { operation, .. } => write!(formatter, "Java call {operation:?} failed"),
            Self::Projection(_) => formatter
                .write_str("cannot open the projection socket on the vehicle Wi-Fi network"),
            Self::AbortConnect(_) => {
                formatter.write_str("cannot stop the connect of the projection socket")
            }
            Self::Shutdown(_) => formatter.write_str("cannot shut down the projection socket"),
            Self::RoutePrefix(_) => {
                formatter.write_str("a VPN route has an unrepresentable prefix length")
            }
        }
    }
}

impl StdError for AospError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Bridge(error) | Self::AbortConnect(error) | Self::Shutdown(error) => Some(error),
            Self::BufferSize(error) | Self::RoutePrefix(error) => Some(error),
            Self::Jni { cause, .. } => Some(cause),
            Self::Projection(error) => Some(error),
            Self::Stopped { unreleased } => unreleased
                .as_deref()
                .map(|error| -> &(dyn StdError + 'static) { error }),
            Self::Cancellation(failures) => failures
                .first()
                .map(|error| -> &(dyn StdError + 'static) { error }),
        }
    }
}
