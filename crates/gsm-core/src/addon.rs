//! The data of the network add-ons, and their comparison with a game (ADR 0007).
//!
//! One add-on can have more than one access method. The facts come from `docs/research/network-add-ons.md`.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{config::AddOn, game::Port};

/// The protocol of the traffic between the players and a game server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Protocol {
    /// Connections.
    Tcp,
    /// Single packets.
    Udp,
    /// Web traffic. It is a special use of TCP.
    Http,
}

/// One method to make a game server available to players in other networks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AccessMethod {
    /// Cloudflare Tunnel with a permanent hostname.
    CloudflaredHostname,
    /// A temporary Cloudflare Tunnel.
    CloudflaredQuickTunnel,
    /// The private network of Tailscale.
    Tailscale,
    /// A port forwarding rule that the software adds to the router.
    Upnp,
    /// A port forwarding rule that the user adds to the router.
    PortForwarding,
    /// The router sends all traffic to this computer.
    Dmz,
}

/// The facts about one access method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MethodData {
    /// The add-on that supplies the method.
    pub add_on: AddOn,
    /// The protocols that the method carries, with the software that each player needs.
    pub carries: &'static [(Protocol, PlayerSoftware)],
    /// The items that the user needs before the setup.
    pub account: Account,
    /// The persons who can reach the server.
    pub exposure: Exposure,
    /// The vendor supplies the method only for tests.
    pub for_tests_only: bool,
}

/// The software that each player must install to connect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PlayerSoftware {
    /// Only the game.
    Nothing,
    /// The program `cloudflared`. It must operate during the game.
    Cloudflared,
    /// Tailscale, with an account.
    Tailscale,
}

/// The items that the user needs before the setup of an access method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Account {
    /// No account.
    None,
    /// A Cloudflare account and a domain.
    CloudflareWithDomain,
    /// A Tailscale account.
    Tailscale,
}

/// The persons who can reach a server through an access method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exposure {
    /// Only the members of the private network.
    PrivateNetwork,
    /// All persons on the internet, through the servers of the provider.
    ThroughProvider,
    /// All persons on the internet, directly.
    Direct,
    /// All persons on the internet, and they can reach each port of this computer.
    AllPorts,
}

impl AccessMethod {
    /// All access methods.
    pub const ALL: [Self; 6] = [
        Self::CloudflaredHostname,
        Self::CloudflaredQuickTunnel,
        Self::Tailscale,
        Self::Upnp,
        Self::PortForwarding,
        Self::Dmz,
    ];

    /// The facts about this method.
    #[must_use]
    pub const fn data(self) -> MethodData {
        use PlayerSoftware::{Cloudflared, Nothing, Tailscale};
        use Protocol::{Http, Tcp, Udp};
        match self {
            Self::CloudflaredHostname => MethodData {
                add_on: AddOn::Cloudflared,
                carries: &[(Tcp, Cloudflared), (Http, Nothing)],
                account: Account::CloudflareWithDomain,
                exposure: Exposure::ThroughProvider,
                for_tests_only: false,
            },
            // The documentation of Cloudflare does not describe TCP for a Quick Tunnel.
            // ADR 0007: add TCP only after a test shows that it operates.
            Self::CloudflaredQuickTunnel => MethodData {
                add_on: AddOn::Cloudflared,
                carries: &[(Http, Nothing)],
                account: Account::None,
                exposure: Exposure::ThroughProvider,
                for_tests_only: true,
            },
            Self::Tailscale => MethodData {
                add_on: AddOn::Tailscale,
                carries: &[(Tcp, Tailscale), (Udp, Tailscale), (Http, Tailscale)],
                account: Account::Tailscale,
                exposure: Exposure::PrivateNetwork,
                for_tests_only: false,
            },
            Self::Upnp => MethodData {
                add_on: AddOn::Upnp,
                carries: &[(Tcp, Nothing), (Udp, Nothing), (Http, Nothing)],
                account: Account::None,
                exposure: Exposure::Direct,
                for_tests_only: false,
            },
            Self::PortForwarding => MethodData {
                add_on: AddOn::PortForwarding,
                carries: &[(Tcp, Nothing), (Udp, Nothing), (Http, Nothing)],
                account: Account::None,
                exposure: Exposure::Direct,
                for_tests_only: false,
            },
            Self::Dmz => MethodData {
                add_on: AddOn::Dmz,
                carries: &[(Tcp, Nothing), (Udp, Nothing), (Http, Nothing)],
                account: Account::None,
                exposure: Exposure::AllPorts,
                for_tests_only: false,
            },
        }
    }

    /// Compares this method with the ports of a game.
    #[must_use]
    pub fn compare(self, ports: &[Port]) -> Comparison {
        let carries = self.data().carries;
        let mut comparison = Comparison {
            method: self,
            player_software: BTreeSet::new(),
            not_carried: Vec::new(),
        };
        for port in ports {
            match carries
                .iter()
                .find(|(protocol, _)| *protocol == port.protocol)
            {
                Some((_, PlayerSoftware::Nothing)) => {}
                Some((_, software)) => {
                    comparison.player_software.insert(*software);
                }
                None => comparison.not_carried.push(port.clone()),
            }
        }
        comparison
    }
}

/// The result of the comparison of one access method with one game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Comparison {
    /// The access method.
    pub method: AccessMethod,
    /// The software that each player must install. The set is empty if the game is sufficient.
    pub player_software: BTreeSet<PlayerSoftware>,
    /// The ports of the game that the method cannot carry.
    pub not_carried: Vec<Port>,
}

impl Comparison {
    /// Tells if the method carries all the traffic of the game.
    ///
    /// If it does not, the software must tell the user before the setup and refuse the start.
    #[must_use]
    pub fn is_sufficient(&self) -> bool {
        self.not_carried.is_empty()
    }
}

/// Compares a game with each method of the add-ons that the user selected.
///
/// The result contains no method of a different add-on, because the software must not show it.
/// Without a selected add-on, the result is empty ("Server Manager only" mode).
#[must_use]
pub fn compare(selected: &BTreeSet<AddOn>, ports: &[Port]) -> Vec<Comparison> {
    AccessMethod::ALL
        .into_iter()
        .filter(|method| selected.contains(&method.data().add_on))
        .map(|method| method.compare(ports))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn port(id: &str, protocol: Protocol) -> Port {
        Port {
            id: id.to_owned(),
            protocol,
            default: 7777.try_into().unwrap(),
        }
    }

    fn sufficient(protocol: Protocol) -> Vec<AccessMethod> {
        AccessMethod::ALL
            .into_iter()
            .filter(|method| method.compare(&[port("game", protocol)]).is_sufficient())
            .collect()
    }

    #[test]
    fn the_table_agrees_with_adr_0007() {
        use AccessMethod::{
            CloudflaredHostname, CloudflaredQuickTunnel, Dmz, PortForwarding, Tailscale, Upnp,
        };
        assert_eq!(
            sufficient(Protocol::Tcp),
            [CloudflaredHostname, Tailscale, Upnp, PortForwarding, Dmz]
        );
        assert_eq!(
            sufficient(Protocol::Udp),
            [Tailscale, Upnp, PortForwarding, Dmz]
        );
        assert_eq!(sufficient(Protocol::Http), AccessMethod::ALL);
        for method in AccessMethod::ALL {
            let data = method.data();
            assert_eq!(data.for_tests_only, method == CloudflaredQuickTunnel);
            assert_eq!(data.exposure == Exposure::AllPorts, method == Dmz);
        }
    }

    #[test]
    fn shows_the_software_for_each_player() {
        let tcp = [port("game", Protocol::Tcp)];
        for (method, software) in [
            (
                AccessMethod::CloudflaredHostname,
                Some(PlayerSoftware::Cloudflared),
            ),
            (AccessMethod::Tailscale, Some(PlayerSoftware::Tailscale)),
            (AccessMethod::Upnp, None),
        ] {
            assert_eq!(
                method.compare(&tcp).player_software,
                software.into_iter().collect(),
                "{method:?}"
            );
        }
        let web = [port("map", Protocol::Http)];
        let comparison = AccessMethod::CloudflaredHostname.compare(&web);
        assert!(comparison.player_software.is_empty());
    }

    #[test]
    fn one_port_that_is_not_carried_is_a_problem() {
        let ports = [port("game", Protocol::Tcp), port("voice", Protocol::Udp)];
        let comparison = AccessMethod::CloudflaredHostname.compare(&ports);
        assert!(!comparison.is_sufficient());
        assert_eq!(comparison.not_carried, [port("voice", Protocol::Udp)]);
        assert!(AccessMethod::Upnp.compare(&ports).is_sufficient());
    }

    #[test]
    fn shows_only_the_selected_add_ons() {
        let ports = [port("game", Protocol::Tcp)];
        assert_eq!(compare(&BTreeSet::new(), &ports), []);
        let methods: Vec<_> = compare(&[AddOn::Cloudflared, AddOn::Dmz].into(), &ports)
            .into_iter()
            .map(|comparison| comparison.method)
            .collect();
        assert_eq!(
            methods,
            [
                AccessMethod::CloudflaredHostname,
                AccessMethod::CloudflaredQuickTunnel,
                AccessMethod::Dmz
            ]
        );
    }
}
