// SPDX-License-Identifier: MIT

use std::net::IpAddr;

use netlink_packet_core::Nla;
use netlink_packet_fou::{
    FouAddressFamily, FouAttribute, FouCmd, FouEncapType, FouIpProtocol,
    FouMessage,
};

use crate::FouError;

/// The configuration of a FOU listener, as accepted by `ip fou add` and
/// `ip fou del` of iproute2, and as `ip fou show` reports it.
///
/// This is the shared type of [FouHandle::apply](crate::FouHandle::apply),
/// [FouHandle::show](crate::FouHandle::show) and
/// [FouHandle::delete](crate::FouHandle::delete). `apply()` uses every
/// property. `show()` returns every listener without filtering, and
/// `delete()` uses only the listener key properties: port, family, local and
/// peer addresses, peer port and interface index.
///
/// Properties the kernel reports as unused are `None`, except that address
/// presence is retained when it is required to identify a listener. Use
/// [`FouConfig::build`] to turn the configuration back into a
/// [`FouMessage`].
///
/// The properties are public. The struct is `#[non_exhaustive]`, so it can
/// not be built with a struct literal outside of this crate.
///
/// [`TryFrom<FouMessage>`] discards attributes which are not modeled here and
/// validates that the parsed configuration can be added again.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct FouConfig {
    /// The local UDP port, a non-zero `u16`.
    pub port: Option<u16>,
    /// The address family, IPv4 by default.
    pub family: Option<FouAddressFamily>,
    /// The encapsulation type, [FouEncapType::Direct] by default.
    pub encap: Option<FouEncapType>,
    /// The L4 protocol to receive, for example
    /// [`IpProtocol::Udp`](netlink_packet_fou::IpProtocol::Udp).
    pub ipproto: Option<FouIpProtocol>,
    /// The local address the listener binds to.
    ///
    /// An unspecified local address is retained when an interface index is
    /// present so the listener can be replayed.
    pub local: Option<IpAddr>,
    /// The peer address.
    ///
    /// An unspecified peer address is retained when a peer port is present
    /// so the listener can be replayed.
    pub peer: Option<IpAddr>,
    /// The peer port, must be set together with [FouConfig::peer].
    pub peer_port: Option<u16>,
    /// Receive checksum not partial.
    pub remcsum_nopartial: bool,
    /// The positive interface index the listener is bound to.
    ///
    /// It requires a local address. An unspecified local address is retained
    /// when an interface index is present so the listener can be replayed.
    pub ifindex: Option<i32>,
}

impl FouConfig {
    /// Create an IPv4 FOU config with [`FouEncapType::Direct`] encapsulation.
    ///
    /// Applying a direct listener also requires [`FouConfig::ipproto`]. Use
    /// [`FouConfig::direct`] or [`FouConfig::gue`] to construct a complete
    /// listener directly.
    pub fn new(port: u16) -> Self {
        Self {
            port: Some(port),
            family: Some(FouAddressFamily::Ipv4),
            encap: Some(FouEncapType::Direct),
            ..Default::default()
        }
    }

    /// Create a complete IPv4 direct-FOU listener configuration.
    pub fn direct(port: u16, protocol: impl Into<FouIpProtocol>) -> Self {
        Self {
            ipproto: Some(protocol.into()),
            ..Self::new(port)
        }
    }

    /// Create a complete IPv4 GUE listener configuration.
    pub fn gue(port: u16) -> Self {
        Self {
            encap: Some(FouEncapType::Gue),
            ..Self::new(port)
        }
    }

    /// Set the address family.
    pub fn family(mut self, family: FouAddressFamily) -> Self {
        self.family = Some(family);
        self
    }

    /// Set the local address.
    pub fn local(mut self, local: impl Into<IpAddr>) -> Self {
        self.local = Some(local.into());
        self
    }

    /// Set the peer address and peer port.
    pub fn peer(mut self, peer: impl Into<IpAddr>, peer_port: u16) -> Self {
        self.peer = Some(peer.into());
        self.peer_port = Some(peer_port);
        self
    }

    /// Bind the listener to an interface.
    pub fn ifindex(mut self, ifindex: i32) -> Self {
        self.ifindex = Some(ifindex);
        self
    }

    /// Enable or disable receiving checksums which are not partial.
    pub fn remcsum_nopartial(mut self, enabled: bool) -> Self {
        self.remcsum_nopartial = enabled;
        self
    }

    /// Build the [`FouMessage`] of the `cmd` request for this configuration.
    ///
    /// The address family defaults to
    /// [FouAddressFamily::Ipv4] and the encapsulation to
    /// [FouEncapType::Direct] when they are not set, as `ip fou` does.
    ///
    /// The configuration is validated as `ip fou` does: [FouCmd::Add]
    /// requires either a non-zero `ipproto` or [FouEncapType::Gue], the two
    /// can not be combined, and a peer address and a peer port come in pairs.
    pub fn build(&self, cmd: FouCmd) -> Result<FouMessage, FouError> {
        match cmd {
            FouCmd::Add | FouCmd::Del | FouCmd::Get => (),
            _ => {
                return Err(invalid_input(format!(
                    "unsupported FOU command `{cmd:?}`"
                )));
            }
        }

        let port = self
            .port
            .ok_or_else(|| invalid_input("`port` is required"))?;
        if port == 0 {
            return Err(invalid_input("port must not be zero"));
        }

        let family = self.family.unwrap_or(FouAddressFamily::Ipv4);
        match family {
            FouAddressFamily::Ipv4 | FouAddressFamily::Ipv6 => (),
            _ => {
                return Err(invalid_input(format!(
                    "unsupported address family `{family:?}`"
                )));
            }
        }

        let encap = self.encap.unwrap_or(FouEncapType::Direct);
        match encap {
            FouEncapType::Direct | FouEncapType::Gue => (),
            _ => {
                return Err(invalid_input(format!(
                    "unsupported encapsulation type `{encap:?}`"
                )));
            }
        }

        if let Some(protocol) = self.ipproto {
            if protocol == FouIpProtocol::NoProtocol {
                return Err(invalid_input("ipproto must not be zero"));
            }
            u8::try_from(protocol).map_err(|_| {
                invalid_input(format!(
                    "ipproto `{protocol:?}` does not fit in a netlink byte"
                ))
            })?;
        }

        if cmd == FouCmd::Add {
            match (self.ipproto, encap) {
                (None, FouEncapType::Direct) => {
                    return Err(invalid_input(
                        "either ipproto or gue is required to add a listener",
                    ));
                }
                (Some(_), FouEncapType::Gue) => {
                    return Err(invalid_input(
                        "ipproto and gue can not be set together",
                    ));
                }
                _ => (),
            }
        }

        if self.peer_port == Some(0) {
            return Err(invalid_input("peer port must not be zero"));
        }
        if self.peer.is_some() != self.peer_port.is_some() {
            return Err(invalid_input("both peer and peer port must be set"));
        }
        if let Some(ifindex) = self.ifindex {
            if ifindex <= 0 {
                return Err(invalid_input("ifindex must be positive"));
            }
            if self.local.is_none() {
                return Err(invalid_input("ifindex requires a local address"));
            }
        }

        let mut attributes = vec![
            FouAttribute::Port(port),
            FouAttribute::Family(family),
            FouAttribute::EncapType(encap),
        ];

        if self.remcsum_nopartial {
            attributes.push(FouAttribute::RemCsumNoPartial);
        }

        if let Some(ipproto) = self.ipproto {
            attributes.push(FouAttribute::IpProtocol(ipproto));
        }

        if let Some(local) = self.local {
            match (family, local) {
                (FouAddressFamily::Ipv4, IpAddr::V4(addr)) => {
                    attributes.push(FouAttribute::LocalV4(addr));
                }
                (FouAddressFamily::Ipv6, IpAddr::V6(addr)) => {
                    attributes.push(FouAttribute::LocalV6(addr));
                }
                (_, _) => {
                    return Err(invalid_input(
                        "local address does not match the address family",
                    ));
                }
            }
        }

        if let Some(peer) = self.peer {
            match (family, peer) {
                (FouAddressFamily::Ipv4, IpAddr::V4(addr)) => {
                    attributes.push(FouAttribute::PeerV4(addr));
                }
                (FouAddressFamily::Ipv6, IpAddr::V6(addr)) => {
                    attributes.push(FouAttribute::PeerV6(addr));
                }
                (_, _) => {
                    return Err(invalid_input(
                        "peer address does not match the address family",
                    ));
                }
            }
        }

        if let Some(peer_port) = self.peer_port {
            attributes.push(FouAttribute::PeerPort(peer_port));
        }

        if let Some(ifindex) = self.ifindex {
            attributes.push(FouAttribute::IfIndex(ifindex));
        }

        for attr in &attributes {
            let mut buf = Vec::new();
            attr.emit(&mut buf).map_err(|e| {
                invalid_input(format!(
                    "FOU attribute `{attr:?}` can not be encoded: {e}"
                ))
            })?;
        }

        Ok(FouMessage::from_parts(cmd, attributes))
    }
}

impl TryFrom<FouMessage> for FouConfig {
    type Error = FouError;

    fn try_from(msg: FouMessage) -> Result<Self, Self::Error> {
        let mut ret = Self::default();
        let mut local = None;
        let mut peer = None;
        for attr in msg.attributes {
            match attr {
                FouAttribute::Port(v) => ret.port = Some(v),
                FouAttribute::Family(v) => ret.family = Some(v),
                FouAttribute::EncapType(v) => ret.encap = Some(v),
                FouAttribute::IpProtocol(FouIpProtocol::NoProtocol) => {}
                FouAttribute::IpProtocol(v) => ret.ipproto = Some(v),
                FouAttribute::RemCsumNoPartial => ret.remcsum_nopartial = true,
                // The kernel reports an unspecified address, a zero peer
                // port and a zero interface index for a listener which does
                // not use them, `ip fou show` hides them as well. Address
                // presence needed by ifindex or peer port is restored below.
                FouAttribute::LocalV4(v) => local = Some(IpAddr::V4(v)),
                FouAttribute::LocalV6(v) => local = Some(IpAddr::V6(v)),
                FouAttribute::PeerV4(v) => peer = Some(IpAddr::V4(v)),
                FouAttribute::PeerV6(v) => peer = Some(IpAddr::V6(v)),
                FouAttribute::PeerPort(v) if v != 0 => ret.peer_port = Some(v),
                FouAttribute::IfIndex(v) if v != 0 => ret.ifindex = Some(v),
                FouAttribute::PeerPort(_) | FouAttribute::IfIndex(_) => (),
                // Unmodeled attributes are intentionally discarded. Use
                // `FouHandle::request()` for a lossless low-level reply.
                _ => {
                    log::debug!("Unsupported FouAttribute {attr:?}");
                }
            }
        }
        ret.local = local
            .filter(|addr| !addr.is_unspecified() || ret.ifindex.is_some());
        ret.peer = peer
            .filter(|addr| !addr.is_unspecified() || ret.peer_port.is_some());
        // The kernel reports an ipproto of zero for a GUE listener, the
        // encapsulation carries the protocol of the payload.
        if ret.encap == Some(FouEncapType::Gue) {
            ret.ipproto = None;
        }
        // A modeled listener must be valid as an add request so that a
        // configuration returned by a dump can be applied again.
        ret.build(FouCmd::Add)?;
        Ok(ret)
    }
}

fn invalid_input(msg: impl Into<String>) -> FouError {
    FouError::invalid_input(msg)
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, Ipv6Addr};

    use netlink_packet_core::DefaultNla;
    use netlink_packet_fou::IpProtocol;
    use pretty_assertions::assert_eq;

    use super::*;

    fn udp_protocol() -> FouIpProtocol {
        FouIpProtocol::Protocol(IpProtocol::Udp)
    }

    #[test]
    fn complete_constructors_and_builders() {
        let direct = FouConfig::direct(5555, IpProtocol::Udp)
            .local(Ipv4Addr::new(10, 0, 0, 1))
            .peer(Ipv4Addr::new(10, 0, 0, 2), 6666)
            .ifindex(3)
            .remcsum_nopartial(true);

        assert_eq!(direct.port, Some(5555));
        assert_eq!(direct.family, Some(FouAddressFamily::Ipv4));
        assert_eq!(direct.encap, Some(FouEncapType::Direct));
        assert_eq!(direct.ipproto, Some(udp_protocol()));
        assert_eq!(direct.local, Some(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1))));
        assert_eq!(direct.peer, Some(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2))));
        assert_eq!(direct.peer_port, Some(6666));
        assert_eq!(direct.ifindex, Some(3));
        assert!(direct.remcsum_nopartial);
        assert!(direct.build(FouCmd::Add).is_ok());

        let gue = FouConfig::gue(5556)
            .family(FouAddressFamily::Ipv6)
            .local(Ipv6Addr::LOCALHOST);
        assert_eq!(gue.encap, Some(FouEncapType::Gue));
        assert_eq!(gue.ipproto, None);
        assert_eq!(gue.family, Some(FouAddressFamily::Ipv6));
        assert!(gue.build(FouCmd::Add).is_ok());
    }

    #[test]
    fn build_ipv4_config() {
        let config = FouConfig {
            port: Some(5555),
            ipproto: Some(udp_protocol()),
            local: Some(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1))),
            peer: Some(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2))),
            peer_port: Some(6666),
            ifindex: Some(3),
            ..FouConfig::new(5555)
        };

        assert_eq!(
            config.build(FouCmd::Add).unwrap(),
            FouMessage::from_parts(
                FouCmd::Add,
                vec![
                    FouAttribute::Port(5555),
                    FouAttribute::Family(FouAddressFamily::Ipv4),
                    FouAttribute::EncapType(FouEncapType::Direct),
                    FouAttribute::IpProtocol(udp_protocol()),
                    FouAttribute::LocalV4(Ipv4Addr::new(10, 0, 0, 1)),
                    FouAttribute::PeerV4(Ipv4Addr::new(10, 0, 0, 2)),
                    FouAttribute::PeerPort(6666),
                    FouAttribute::IfIndex(3),
                ],
            )
        );
    }

    #[test]
    fn build_ipv6_gue_config() {
        let config = FouConfig {
            port: Some(5555),
            family: Some(FouAddressFamily::Ipv6),
            encap: Some(FouEncapType::Gue),
            local: Some(IpAddr::V6(Ipv6Addr::LOCALHOST)),
            remcsum_nopartial: true,
            ..FouConfig::new(5555)
        };

        assert_eq!(
            config.build(FouCmd::Add).unwrap(),
            FouMessage::from_parts(
                FouCmd::Add,
                vec![
                    FouAttribute::Port(5555),
                    FouAttribute::Family(FouAddressFamily::Ipv6),
                    FouAttribute::EncapType(FouEncapType::Gue),
                    FouAttribute::RemCsumNoPartial,
                    FouAttribute::LocalV6(Ipv6Addr::LOCALHOST),
                ],
            )
        );
    }

    #[test]
    fn reject_mismatched_address_family() {
        let config = FouConfig {
            ipproto: Some(udp_protocol()),
            local: Some(IpAddr::V6(Ipv6Addr::LOCALHOST)),
            ..FouConfig::new(5555)
        };
        assert!(config.build(FouCmd::Add).is_err());
    }

    #[test]
    fn reject_peer_without_peer_port() {
        let config = FouConfig {
            ipproto: Some(udp_protocol()),
            peer: Some(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2))),
            ..FouConfig::new(5555)
        };
        assert!(config.build(FouCmd::Add).is_err());
    }

    #[test]
    fn reject_peer_port_without_peer() {
        let config = FouConfig {
            ipproto: Some(udp_protocol()),
            peer_port: Some(6666),
            ..FouConfig::new(5555)
        };
        assert!(config.build(FouCmd::Add).is_err());
    }

    #[test]
    fn reject_direct_without_ipproto() {
        assert!(FouConfig::new(5555).build(FouCmd::Add).is_err());
        // Deleting a listener does not need the protocol.
        assert!(FouConfig::new(5555).build(FouCmd::Del).is_ok());
    }

    #[test]
    fn reject_ipproto_with_gue() {
        let config = FouConfig {
            encap: Some(FouEncapType::Gue),
            ipproto: Some(udp_protocol()),
            ..FouConfig::new(5555)
        };
        assert!(config.build(FouCmd::Add).is_err());
        // The kernel ignores the protocol of a GUE listener on delete.
        assert!(config.build(FouCmd::Del).is_ok());
    }

    #[test]
    fn reject_zero_ipproto() {
        for protocol in [
            FouIpProtocol::NoProtocol,
            FouIpProtocol::Protocol(IpProtocol::Hopopts),
        ] {
            let config = FouConfig {
                ipproto: Some(protocol),
                ..FouConfig::new(5555)
            };
            assert!(config.build(FouCmd::Add).is_err());
        }
    }

    #[test]
    fn reject_zero_peer_port() {
        let config = FouConfig {
            ipproto: Some(udp_protocol()),
            peer: Some(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2))),
            peer_port: Some(0),
            ..FouConfig::new(5555)
        };
        assert!(config.build(FouCmd::Add).is_err());
    }

    #[test]
    fn reject_zero_port() {
        assert!(FouConfig::new(0).build(FouCmd::Add).is_err());
    }

    #[test]
    fn reject_missing_port() {
        assert!(FouConfig::default().build(FouCmd::Add).is_err());
    }

    #[test]
    fn reject_unsupported_commands() {
        for cmd in [FouCmd::Unspec, FouCmd::Other(99)] {
            let err = FouConfig::direct(5555, IpProtocol::Udp)
                .build(cmd)
                .expect_err("unsupported command should fail");
            assert_eq!(err.kind(), crate::ErrorKind::InvalidInput);
        }

        assert!(
            FouConfig::direct(5555, IpProtocol::Udp)
                .build(FouCmd::Get)
                .is_ok()
        );
    }

    #[test]
    fn reject_unsupported_family_and_encapsulation() {
        for family in [FouAddressFamily::Unspec, FouAddressFamily::Other(99)] {
            let err = FouConfig::direct(5555, IpProtocol::Udp)
                .family(family)
                .build(FouCmd::Add)
                .expect_err("unsupported family should fail");
            assert_eq!(err.kind(), crate::ErrorKind::InvalidInput);
        }

        for encap in [FouEncapType::Unspec, FouEncapType::Other(99)] {
            let config = FouConfig {
                encap: Some(encap),
                ..FouConfig::direct(5555, IpProtocol::Udp)
            };
            let err = config
                .build(FouCmd::Add)
                .expect_err("unsupported encapsulation should fail");
            assert_eq!(err.kind(), crate::ErrorKind::InvalidInput);
        }
    }

    #[test]
    fn reject_protocol_that_does_not_fit_one_byte() {
        for protocol in [
            FouIpProtocol::Protocol(IpProtocol::Other(-1)),
            FouIpProtocol::Protocol(IpProtocol::Other(256)),
            FouIpProtocol::Protocol(IpProtocol::Mptcp),
        ] {
            let config = FouConfig {
                ipproto: Some(protocol),
                ..FouConfig::new(5555)
            };
            let err = config
                .build(FouCmd::Add)
                .expect_err("out-of-range protocol should fail");
            assert_eq!(err.kind(), crate::ErrorKind::InvalidInput);
        }
    }

    #[test]
    fn reject_invalid_ifindex_combinations() {
        let without_local = FouConfig::direct(5555, IpProtocol::Udp).ifindex(3);
        assert_eq!(
            without_local
                .build(FouCmd::Add)
                .expect_err("ifindex without local should fail")
                .kind(),
            crate::ErrorKind::InvalidInput
        );

        for ifindex in [0, -1] {
            let config = FouConfig::direct(5555, IpProtocol::Udp)
                .local(Ipv4Addr::UNSPECIFIED)
                .ifindex(ifindex);
            assert_eq!(
                config
                    .build(FouCmd::Add)
                    .expect_err("non-positive ifindex should fail")
                    .kind(),
                crate::ErrorKind::InvalidInput
            );
        }
    }

    #[test]
    fn try_from_rejects_incomplete_message() {
        let err = FouConfig::try_from(FouMessage::new(FouCmd::Get))
            .expect_err("a message without attributes is not a listener");

        assert_eq!(err.kind(), crate::ErrorKind::InvalidInput);
    }

    #[test]
    fn try_from_rejects_unknown_encapsulation() {
        let message = FouMessage::from_parts(
            FouCmd::Get,
            vec![
                FouAttribute::Port(5555),
                FouAttribute::Family(FouAddressFamily::Ipv4),
                FouAttribute::EncapType(FouEncapType::Other(99)),
                FouAttribute::IpProtocol(udp_protocol()),
            ],
        );
        let err = FouConfig::try_from(message)
            .expect_err("unknown encapsulation is not replayable");

        assert_eq!(err.kind(), crate::ErrorKind::InvalidInput);
    }

    #[test]
    fn try_from_rejects_direct_without_protocol() {
        let message = FouMessage::from_parts(
            FouCmd::Get,
            vec![
                FouAttribute::Port(5555),
                FouAttribute::Family(FouAddressFamily::Ipv4),
                FouAttribute::EncapType(FouEncapType::Direct),
            ],
        );
        let err = FouConfig::try_from(message)
            .expect_err("direct FOU requires a protocol");

        assert_eq!(err.kind(), crate::ErrorKind::InvalidInput);
    }

    #[test]
    fn try_from_discards_unknown_attributes() {
        let config = FouConfig::try_from(FouMessage::from_parts(
            FouCmd::Get,
            vec![
                FouAttribute::Port(5555),
                FouAttribute::Family(FouAddressFamily::Ipv4),
                FouAttribute::EncapType(FouEncapType::Direct),
                FouAttribute::IpProtocol(udp_protocol()),
                FouAttribute::Other(DefaultNla::new(99, vec![1, 2, 3])),
            ],
        ))
        .expect("unknown attributes should be discarded");

        let rebuilt = config.build(FouCmd::Add).unwrap();
        assert!(
            !rebuilt
                .attributes
                .iter()
                .any(|attr| matches!(attr, FouAttribute::Other(_)))
        );
    }

    #[test]
    fn parse_message() {
        let config = FouConfig::try_from(FouMessage::from_parts(
            FouCmd::Get,
            vec![
                FouAttribute::Port(5555),
                FouAttribute::Family(FouAddressFamily::Ipv6),
                FouAttribute::EncapType(FouEncapType::Direct),
                FouAttribute::RemCsumNoPartial,
                FouAttribute::IpProtocol(udp_protocol()),
                FouAttribute::LocalV6(Ipv6Addr::LOCALHOST),
                FouAttribute::PeerV6(Ipv6Addr::LOCALHOST),
                FouAttribute::PeerPort(6666),
                FouAttribute::IfIndex(3),
            ],
        ))
        .expect("message should parse");

        assert_eq!(
            config,
            FouConfig {
                port: Some(5555),
                family: Some(FouAddressFamily::Ipv6),
                encap: Some(FouEncapType::Direct),
                ipproto: Some(udp_protocol()),
                local: Some(IpAddr::V6(Ipv6Addr::LOCALHOST)),
                peer: Some(IpAddr::V6(Ipv6Addr::LOCALHOST)),
                peer_port: Some(6666),
                remcsum_nopartial: true,
                ifindex: Some(3),
            }
        );
    }

    #[test]
    fn parse_gue_dump_hides_unset_properties() {
        // The kernel reports these attributes for every listener of a dump,
        // for a GUE listener they hold an unset value.
        let config = FouConfig::try_from(FouMessage::from_parts(
            FouCmd::Get,
            vec![
                FouAttribute::Family(FouAddressFamily::Ipv4),
                FouAttribute::Port(5555),
                FouAttribute::PeerPort(0),
                FouAttribute::IpProtocol(FouIpProtocol::NoProtocol),
                FouAttribute::EncapType(FouEncapType::Gue),
                FouAttribute::IfIndex(0),
                FouAttribute::LocalV4(Ipv4Addr::UNSPECIFIED),
                FouAttribute::PeerV4(Ipv4Addr::UNSPECIFIED),
            ],
        ))
        .expect("message should parse");

        assert_eq!(
            config,
            FouConfig {
                port: Some(5555),
                family: Some(FouAddressFamily::Ipv4),
                encap: Some(FouEncapType::Gue),
                ..Default::default()
            }
        );
    }

    #[test]
    fn parse_preserves_unspecified_local_with_ifindex() {
        let config = FouConfig::try_from(FouMessage::from_parts(
            FouCmd::Get,
            vec![
                FouAttribute::Port(5555),
                FouAttribute::Family(FouAddressFamily::Ipv4),
                FouAttribute::EncapType(FouEncapType::Direct),
                FouAttribute::IpProtocol(udp_protocol()),
                FouAttribute::LocalV4(Ipv4Addr::UNSPECIFIED),
                FouAttribute::PeerV4(Ipv4Addr::UNSPECIFIED),
                FouAttribute::PeerPort(0),
                FouAttribute::IfIndex(3),
            ],
        ))
        .expect("message should parse");

        assert_eq!(
            config,
            FouConfig {
                port: Some(5555),
                family: Some(FouAddressFamily::Ipv4),
                encap: Some(FouEncapType::Direct),
                ipproto: Some(udp_protocol()),
                local: Some(IpAddr::V4(Ipv4Addr::UNSPECIFIED)),
                ifindex: Some(3),
                ..Default::default()
            }
        );

        let rebuilt = config.build(FouCmd::Add).unwrap();
        assert!(
            rebuilt
                .attributes
                .contains(&FouAttribute::LocalV4(Ipv4Addr::UNSPECIFIED))
        );
        assert!(rebuilt.attributes.contains(&FouAttribute::IfIndex(3)));
        assert!(!rebuilt.attributes.contains(&FouAttribute::PeerPort(0)));
    }

    #[test]
    fn parse_preserves_unspecified_peer_with_port() {
        let config = FouConfig::try_from(FouMessage::from_parts(
            FouCmd::Get,
            vec![
                FouAttribute::Port(5555),
                FouAttribute::Family(FouAddressFamily::Ipv4),
                FouAttribute::EncapType(FouEncapType::Direct),
                FouAttribute::IpProtocol(udp_protocol()),
                FouAttribute::LocalV4(Ipv4Addr::UNSPECIFIED),
                FouAttribute::PeerV4(Ipv4Addr::UNSPECIFIED),
                FouAttribute::PeerPort(6666),
                FouAttribute::IfIndex(0),
            ],
        ))
        .expect("message should parse");

        assert_eq!(config.local, None);
        assert_eq!(config.peer, Some(IpAddr::V4(Ipv4Addr::UNSPECIFIED)));
        assert_eq!(config.peer_port, Some(6666));

        let rebuilt = config.build(FouCmd::Add).unwrap();
        assert!(
            rebuilt
                .attributes
                .contains(&FouAttribute::PeerV4(Ipv4Addr::UNSPECIFIED))
        );
        assert!(rebuilt.attributes.contains(&FouAttribute::PeerPort(6666)));
    }

    #[test]
    fn parse_and_rebuild_unknown_protocol() {
        let protocol = FouIpProtocol::Protocol(IpProtocol::Other(253));
        let message = FouMessage::from_parts(
            FouCmd::Get,
            vec![
                FouAttribute::Port(5555),
                FouAttribute::Family(FouAddressFamily::Ipv4),
                FouAttribute::EncapType(FouEncapType::Direct),
                FouAttribute::IpProtocol(protocol),
            ],
        );
        let config =
            FouConfig::try_from(message.clone()).expect("message should parse");
        assert_eq!(config.ipproto, Some(protocol));
        let rebuilt = config.build(FouCmd::Add).unwrap();
        assert_eq!(rebuilt.cmd, FouCmd::Add);
        assert_eq!(rebuilt.attributes, message.attributes);
    }

    #[test]
    fn message_can_be_applied_again() {
        let message = FouConfig {
            port: Some(5555),
            ipproto: Some(udp_protocol()),
            local: Some(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1))),
            peer: Some(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2))),
            peer_port: Some(6666),
            ifindex: Some(3),
            ..FouConfig::new(5555)
        }
        .build(FouCmd::Add)
        .unwrap();

        assert_eq!(
            FouConfig::try_from(message.clone())
                .expect("message should parse")
                .build(FouCmd::Add)
                .unwrap(),
            message
        );
    }
}
