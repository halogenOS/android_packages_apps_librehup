// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InterfaceName(String);

impl InterfaceName {
    #[must_use]
    pub fn new(name: String) -> Option<Self> {
        (!name.is_empty() && !name.contains('\0')).then_some(Self(name))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RouteKind {
    Unicast,
    Throw,
    Unreachable,
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VpnRoute {
    pub prefix_length: u8,
    pub kind: RouteKind,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Vpn {
    Absent,
    Applies { routes_to_vehicle: Vec<VpnRoute> },
}

impl Vpn {
    #[must_use]
    pub fn routes_vehicle(&self) -> bool {
        match self {
            Self::Absent => false,
            Self::Applies { routes_to_vehicle } => {
                chosen_route(routes_to_vehicle).is_some_and(|route| route.kind.ends_in_vpn())
            }
        }
    }
}

impl RouteKind {
    const fn ends_in_vpn(self) -> bool {
        match self {
            Self::Throw => false,
            Self::Unicast | Self::Unreachable | Self::Unknown => true,
        }
    }
}

fn chosen_route(routes: &[VpnRoute]) -> Option<&VpnRoute> {
    routes.iter().fold(None, |chosen, route| match chosen {
        Some(earlier) if earlier.prefix_length >= route.prefix_length => Some(earlier),
        Some(_) | None => Some(route),
    })
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct NetworkBlocks {
    pub lockdown_vpn: bool,
    pub other_restriction: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VehicleNetworkState {
    pub blocks: NetworkBlocks,
    pub can_bypass_vpn: bool,
    pub vpn: Vpn,
    pub interface: Option<InterfaceName>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SocketBinding {
    Network,
    InterfaceThenNetwork(InterfaceName),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VehicleNetworkBlock {
    VpnCoversVehicle,
    VpnRequired,
    AppNetworkRestricted,
}

impl VehicleNetworkState {
    /// # Errors
    /// Returns the rule of the system that keeps every socket of librehup off the vehicle network.
    pub fn binding(&self) -> Result<SocketBinding, VehicleNetworkBlock> {
        if self.can_bypass_vpn {
            if self.blocks.other_restriction {
                return Err(VehicleNetworkBlock::AppNetworkRestricted);
            }
            return Ok(SocketBinding::Network);
        }
        if self.blocks.lockdown_vpn {
            return Err(VehicleNetworkBlock::VpnRequired);
        }
        if self.blocks.other_restriction {
            return Err(VehicleNetworkBlock::AppNetworkRestricted);
        }
        if self.vpn.routes_vehicle() {
            return Err(VehicleNetworkBlock::VpnCoversVehicle);
        }
        match (&self.vpn, &self.interface) {
            (Vpn::Applies { .. }, Some(interface)) => {
                Ok(SocketBinding::InterfaceThenNetwork(interface.clone()))
            }
            (Vpn::Applies { .. }, None) | (Vpn::Absent, _) => Ok(SocketBinding::Network),
        }
    }
}
