// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
use std::io;

use librehup_wireless_transport::{
    ConnectError, ConnectionStage, FailureReason, InterfaceName, NetworkBlocks, RouteKind,
    SocketBinding, VehicleNetworkBlock, VehicleNetworkState, Vpn, VpnRoute,
};

const LOCKDOWN_VPN: NetworkBlocks = NetworkBlocks {
    lockdown_vpn: true,
    other_restriction: false,
};

const APP_RESTRICTION: NetworkBlocks = NetworkBlocks {
    lockdown_vpn: false,
    other_restriction: true,
};

const fn route(prefix_length: u8, kind: RouteKind) -> VpnRoute {
    VpnRoute {
        prefix_length,
        kind,
    }
}

fn vehicle_interface() -> InterfaceName {
    InterfaceName::new("wlan1".to_owned())
        .unwrap_or_else(|| panic!("the test interface name is invalid"))
}

fn state(blocks: NetworkBlocks, vpn: Vpn) -> VehicleNetworkState {
    VehicleNetworkState {
        blocks,
        can_bypass_vpn: false,
        vpn,
        interface: Some(vehicle_interface()),
    }
}

fn through_vpn(routes_to_vehicle: &[VpnRoute]) -> VehicleNetworkState {
    state(
        NetworkBlocks::default(),
        Vpn::Applies {
            routes_to_vehicle: routes_to_vehicle.to_vec(),
        },
    )
}

const COVERED_BY_VPN: Result<SocketBinding, VehicleNetworkBlock> =
    Err(VehicleNetworkBlock::VpnCoversVehicle);

fn vehicle_interface_binding() -> SocketBinding {
    SocketBinding::InterfaceThenNetwork(vehicle_interface())
}

#[test]
fn a_full_tunnel_vpn_covers_the_vehicle() {
    let full_tunnel = through_vpn(&[route(0, RouteKind::Unicast)]);

    assert_eq!(full_tunnel.binding(), COVERED_BY_VPN);
}

#[test]
fn a_split_tunnel_whose_throw_route_excludes_the_vehicle_network_leaves_the_vehicle_alone() {
    let split_tunnel = through_vpn(&[route(0, RouteKind::Unicast), route(24, RouteKind::Throw)]);

    assert_eq!(split_tunnel.binding(), Ok(vehicle_interface_binding()));
}

#[test]
fn an_unreachable_route_for_the_vehicle_network_drops_the_vehicle_traffic_in_the_vpn() {
    let blackholed = through_vpn(&[
        route(0, RouteKind::Unicast),
        route(16, RouteKind::Unreachable),
    ]);

    assert_eq!(blackholed.binding(), COVERED_BY_VPN);
}

#[test]
fn an_unreachable_default_route_of_a_vpn_without_the_vehicle_address_family_covers_the_vehicle() {
    let other_family_only = through_vpn(&[route(0, RouteKind::Unreachable)]);

    assert_eq!(other_family_only.binding(), COVERED_BY_VPN);
}

#[test]
fn the_most_specific_route_decides_whatever_order_the_routes_come_in() {
    let back_into_the_vpn = [
        route(0, RouteKind::Unicast),
        route(16, RouteKind::Throw),
        route(24, RouteKind::Unicast),
    ];
    let mut reversed = back_into_the_vpn;
    reversed.reverse();

    for routes in [back_into_the_vpn, reversed] {
        assert_eq!(through_vpn(&routes).binding(), COVERED_BY_VPN);
    }
}

#[test]
fn the_earliest_of_equally_specific_routes_decides() {
    let into_the_vpn_first =
        through_vpn(&[route(24, RouteKind::Unicast), route(24, RouteKind::Throw)]);
    let excluded_first = through_vpn(&[route(24, RouteKind::Throw), route(24, RouteKind::Unicast)]);

    assert_eq!(into_the_vpn_first.binding(), COVERED_BY_VPN);
    assert_eq!(excluded_first.binding(), Ok(vehicle_interface_binding()));
}

#[test]
fn a_vpn_without_a_route_to_the_vehicle_leaves_it_alone() {
    assert_eq!(through_vpn(&[]).binding(), Ok(vehicle_interface_binding()));
}

#[test]
fn a_lockdown_vpn_needs_the_vpn_settings_while_the_vpn_runs() {
    let lockdown = state(
        LOCKDOWN_VPN,
        Vpn::Applies {
            routes_to_vehicle: Vec::new(),
        },
    );

    assert_eq!(lockdown.binding(), Err(VehicleNetworkBlock::VpnRequired));
}

#[test]
fn a_lockdown_vpn_needs_the_vpn_settings_while_the_vpn_is_down() {
    let lockdown_without_vpn = state(LOCKDOWN_VPN, Vpn::Absent);

    assert_eq!(
        lockdown_without_vpn.binding(),
        Err(VehicleNetworkBlock::VpnRequired)
    );
    let reason = ConnectError::<io::Error>::Stage {
        stage: ConnectionStage::Blocked(VehicleNetworkBlock::VpnRequired),
        status_report: None,
    }
    .reason();
    assert_eq!(reason, FailureReason::VpnRequired);
    assert!(reason.needs_person());
}

#[test]
fn a_block_unrelated_to_a_vpn_is_no_vpn_failure_and_is_retried_whether_a_vpn_runs_or_not() {
    let vpn_running = Vpn::Applies {
        routes_to_vehicle: Vec::new(),
    };

    for vpn in [Vpn::Absent, vpn_running] {
        let restricted = state(APP_RESTRICTION, vpn);

        assert_eq!(
            restricted.binding(),
            Err(VehicleNetworkBlock::AppNetworkRestricted)
        );
    }
    let reason = ConnectError::<io::Error>::Stage {
        stage: ConnectionStage::Blocked(VehicleNetworkBlock::AppNetworkRestricted),
        status_report: None,
    }
    .reason();
    assert_eq!(reason, FailureReason::ConnectionFailed);
    assert!(!reason.needs_person());
}

#[test]
fn a_vpn_that_leaves_a_vehicle_network_without_an_interface_name_alone_uses_the_network_handle() {
    let unnamed = VehicleNetworkState {
        interface: None,
        ..through_vpn(&[])
    };

    assert_eq!(unnamed.binding(), Ok(SocketBinding::Network));
}

#[test]
fn a_vehicle_network_without_a_vpn_uses_the_network_handle() {
    assert_eq!(
        state(NetworkBlocks::default(), Vpn::Absent).binding(),
        Ok(SocketBinding::Network)
    );
}

#[test]
fn vpn_bypass_uses_the_network_handle_for_full_tunnel_split_tunnel_and_lockdown_vpns() {
    let cases = [
        through_vpn(&[route(0, RouteKind::Unicast)]),
        through_vpn(&[route(0, RouteKind::Unicast), route(24, RouteKind::Throw)]),
        through_vpn(&[]),
        state(
            LOCKDOWN_VPN,
            Vpn::Applies {
                routes_to_vehicle: vec![route(0, RouteKind::Unicast)],
            },
        ),
        state(LOCKDOWN_VPN, Vpn::Absent),
    ];

    for network in cases {
        let bypassing = VehicleNetworkState {
            can_bypass_vpn: true,
            ..network
        };
        assert_eq!(bypassing.binding(), Ok(SocketBinding::Network));
    }
}

#[test]
fn vpn_bypass_still_respects_app_network_restrictions() {
    for vpn in [
        Vpn::Absent,
        Vpn::Applies {
            routes_to_vehicle: vec![route(0, RouteKind::Unicast)],
        },
    ] {
        let restricted = VehicleNetworkState {
            can_bypass_vpn: true,
            ..state(APP_RESTRICTION, vpn)
        };
        assert_eq!(
            restricted.binding(),
            Err(VehicleNetworkBlock::AppNetworkRestricted)
        );
    }
}

#[test]
fn combined_lockdown_vpn_and_other_restriction_keeps_app_restriction_when_vpn_can_be_bypassed() {
    let both = NetworkBlocks {
        lockdown_vpn: true,
        other_restriction: true,
    };

    let bypassed = VehicleNetworkState {
        can_bypass_vpn: true,
        ..state(both, Vpn::Absent)
    };
    assert_eq!(
        bypassed.binding(),
        Err(VehicleNetworkBlock::AppNetworkRestricted)
    );

    let unbypassed = VehicleNetworkState {
        can_bypass_vpn: false,
        ..state(both, Vpn::Absent)
    };
    assert_eq!(unbypassed.binding(), Err(VehicleNetworkBlock::VpnRequired));
}
