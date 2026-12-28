// SPDX-License-Identifier: MIT

use std::{any::type_name, fmt::Debug};

use nl_fou::{
    ErrorKind, FouAddressFamily, FouAttribute, FouCmd, FouConfig, FouEncapType,
    FouError, FouHandle, FouIpProtocol, FouMessage, IpProtocol, genl,
    packet_core, packet_fou, packet_generic, proto, sys,
};

async fn shared_handle_operations_compile(
    handle: &FouHandle,
    config: &FouConfig,
) {
    let _ = handle.apply(config).await;
    let _ = handle.delete(config).await;
    let _ = handle.show().await;
    handle.clear_family_cache().await;
    let _: bool = handle.invalidate_family_cache().await;

    let message = packet_core::NetlinkMessage::from(
        packet_generic::GenlMessage::from_payload(packet_fou::FouMessage::new(
            FouCmd::Get,
        )),
    );
    let _ = handle.request(message).await;
}

#[test]
fn handles_are_clone_and_debug() {
    fn assert_traits<T: Clone + Debug>() {}

    assert_traits::<FouHandle>();
}

#[test]
fn fou_handle_wraps_existing_connections() {
    let _: fn(genl::GenetlinkHandle) -> FouHandle = FouHandle::from;
    let _: fn(proto::ConnectionHandle<genl::RawGenlMessage>) -> FouHandle =
        FouHandle::from;
}

#[test]
fn shared_handle_signatures_are_usable() {
    let _ = shared_handle_operations_compile;
}

#[test]
fn public_dependency_paths_are_reexported() {
    let _ = type_name::<genl::RawGenlMessage>();
    let _ = type_name::<packet_core::NetlinkMessage<packet_fou::FouMessage>>();
    let _ = type_name::<packet_generic::GenlMessage<packet_fou::FouMessage>>();
    let _ = type_name::<proto::Connection<genl::RawGenlMessage>>();
    let _ = type_name::<sys::SocketAddr>();
}

#[test]
fn reachable_public_types_are_nameable() {
    let _ = type_name::<Option<FouAddressFamily>>();
    let _ = type_name::<Option<FouAttribute>>();
    let _ = type_name::<Option<FouCmd>>();
    let _ = type_name::<Option<FouConfig>>();
    let _ = type_name::<Option<FouEncapType>>();
    let _ = type_name::<Option<FouError>>();
    let _ = type_name::<Option<FouHandle>>();
    let _ = type_name::<Option<FouIpProtocol>>();
    let _ = type_name::<Option<FouMessage>>();
    let _ = type_name::<Option<IpProtocol>>();
    let _ = type_name::<Option<ErrorKind>>();
}

#[test]
fn fou_config_parses_with_try_from() {
    let message = FouMessage::new(FouCmd::Get);
    let _: Result<FouConfig, FouError> = FouConfig::try_from(message);
}

#[test]
fn fou_config_properties_are_public() {
    let mut config = FouConfig::direct(5555, IpProtocol::Udp);

    config.port = Some(5556);
    config.family = Some(FouAddressFamily::Ipv6);
    config.encap = Some(FouEncapType::Gue);
    config.ipproto = None;
    config.local = None;
    config.peer = None;
    config.peer_port = None;
    config.remcsum_nopartial = true;
    config.ifindex = None;

    assert_eq!(config.port, Some(5556));
    assert_eq!(config.family, Some(FouAddressFamily::Ipv6));
    assert_eq!(config.encap, Some(FouEncapType::Gue));
    assert_eq!(config.ipproto, None);
    assert_eq!(config.local, None);
    assert_eq!(config.peer, None);
    assert_eq!(config.peer_port, None);
    assert!(config.remcsum_nopartial);
    assert_eq!(config.ifindex, None);
}

#[test]
fn complete_config_builders_are_public() {
    let direct = FouConfig::direct(5555, IpProtocol::Udp);
    let gue = FouConfig::gue(5555);

    assert!(direct.build(FouCmd::Add).is_ok());
    assert!(gue.build(FouCmd::Add).is_ok());
}

#[test]
fn fou_error_exposes_kind_and_message() {
    let err = FouError::new(ErrorKind::InvalidInput, "bad input");

    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert_eq!(err.kind(), ErrorKind::InvalidInput);
    assert_eq!(err.msg, "bad input");
    assert_eq!(err.message(), "bad input");
    assert_eq!(err.to_string(), "invalid_input: bad input");
}

#[cfg(any(feature = "tokio_socket", feature = "async_io_socket"))]
#[test]
fn connection_constructor_uses_fou_error() {
    let _: fn() -> Result<_, FouError> = nl_fou::new_connection;
}

#[cfg(feature = "tokio_socket")]
#[test]
fn tokio_session_is_public() {
    fn session_operations(session: &nl_fou::FouSession) {
        let _: &FouHandle = session.handle();
        let _: FouHandle = session.handle().clone();
    }

    let _ = session_operations;
    let _: fn() -> Result<nl_fou::FouSession, FouError> =
        nl_fou::FouSession::new;
    let _ = type_name::<Option<nl_fou::FouSession>>();
}

#[cfg(feature = "tokio_socket")]
#[tokio::test]
async fn tokio_session_spawns_connection() {
    let session =
        nl_fou::FouSession::new().expect("failed to create Tokio FOU session");
    let handle = session.handle().clone();
    drop(session);
    drop(handle);
}

#[cfg(feature = "tokio_socket")]
#[tokio::test]
async fn family_cache_can_be_invalidated_before_resolution() {
    let session =
        nl_fou::FouSession::new().expect("failed to create Tokio FOU session");
    let handle = session.handle();

    handle.clear_family_cache().await;
    assert!(!handle.invalidate_family_cache().await);
}

#[cfg(feature = "tokio_socket")]
#[test]
fn tokio_session_is_debug() {
    fn assert_traits<T: Debug>() {}

    assert_traits::<nl_fou::FouSession>();
}
