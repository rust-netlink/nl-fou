// SPDX-License-Identifier: MIT

#![cfg(feature = "tokio_socket")]

//! Integration tests exercising the kernel FOU generic netlink API.
//!
//! These tests need `CAP_NET_ADMIN` and the `fou` kernel module, they apply
//! and remove FOU listeners in the current network namespace. Therefore
//! they are `#[ignore]`d by default. Build the test binary as an
//! unprivileged user and run it as root, for example:
//!
//! ```bash
//! cargo test --test fou_kernel --no-run
//! sudo ./target/debug/deps/fou_kernel-* --ignored --nocapture
//! ```

use std::{
    net::{IpAddr, Ipv4Addr},
    process::Command,
};

use nl_fou::{
    ErrorKind, FouAddressFamily, FouConfig, FouEncapType, FouHandle,
    FouIpProtocol, IpProtocol,
};

/// Ports unlikely to be used by another listener. Every test uses its own
/// port so that they can run in parallel.
const DIRECT_PORT: u16 = 15631;
const GUE_PORT: u16 = 15632;
const REPLAY_PORT: u16 = 15633;
const DUPLICATE_PORT: u16 = 15634;
const BOUND_PORT: u16 = 15635;
const REPLACE_PORT: u16 = 15636;

/// Direct FOU which encapsulates UDP, the listener of `ip fou add port PORT
/// ipproto 17`.
fn direct_config(port: u16) -> FouConfig {
    let mut config = FouConfig::new(port);
    config.ipproto = Some(FouIpProtocol::Protocol(IpProtocol::Udp));
    config
}

/// GUE listener of `ip fou add port PORT gue`, GUE carries the protocol of
/// the payload.
fn gue_config(port: u16) -> FouConfig {
    let mut config = FouConfig::new(port);
    config.encap = Some(FouEncapType::Gue);
    config
}

/// The `fou` generic netlink family does not auto-load when the family is
/// resolved, load the module explicitly.
fn load_fou_module() {
    let status = Command::new("modprobe")
        .arg("fou")
        .status()
        .expect("failed to run modprobe");
    assert!(status.success(), "modprobe fou failed");
}

async fn connect() -> FouHandle {
    let (connection, handle, _) =
        nl_fou::new_connection().expect("failed to open netlink socket");
    tokio::spawn(connection);
    handle
}

fn find_port(listeners: &[FouConfig], port: u16) -> Option<&FouConfig> {
    listeners
        .iter()
        .find(|listener| listener.port == Some(port))
}

#[tokio::test]
#[ignore = "needs root and the fou kernel module"]
async fn apply_show_delete() {
    load_fou_module();
    let handle = connect().await;

    // Remove listeners left over by an interrupted test run.
    let _ = handle.delete(&direct_config(DIRECT_PORT)).await;
    let _ = handle.delete(&gue_config(GUE_PORT)).await;

    handle
        .apply(&direct_config(DIRECT_PORT))
        .await
        .expect("failed to apply direct listener");
    handle
        .apply(&gue_config(GUE_PORT))
        .await
        .expect("failed to apply GUE listener");

    let listeners = handle.show().await.expect("failed to show listeners");
    let direct =
        find_port(&listeners, DIRECT_PORT).expect("direct listener not shown");
    assert_eq!(direct.family, Some(FouAddressFamily::Ipv4));
    assert_eq!(direct.encap, Some(FouEncapType::Direct));
    assert_eq!(
        direct.ipproto,
        Some(FouIpProtocol::Protocol(IpProtocol::Udp))
    );
    assert_eq!(direct.local, None);
    assert_eq!(direct.peer, None);

    let gue = find_port(&listeners, GUE_PORT).expect("GUE listener not shown");
    assert_eq!(gue.family, Some(FouAddressFamily::Ipv4));
    assert_eq!(gue.encap, Some(FouEncapType::Gue));
    // The kernel reports an ipproto of zero for GUE, the parser hides it.
    assert_eq!(gue.ipproto, None);

    handle
        .delete(&direct_config(DIRECT_PORT))
        .await
        .expect("failed to delete direct listener");
    handle
        .delete(&gue_config(GUE_PORT))
        .await
        .expect("failed to delete GUE listener");

    let listeners = handle.show().await.expect("failed to show listeners");
    assert!(find_port(&listeners, DIRECT_PORT).is_none());
    assert!(find_port(&listeners, GUE_PORT).is_none());

    let err = handle
        .delete(&direct_config(DIRECT_PORT))
        .await
        .expect_err("deleting a missing listener should fail");
    assert_eq!(err.kind(), ErrorKind::NotFound);
    assert_eq!(err.raw_os_error(), Some(3)); // ESRCH
    assert!(err.netlink_message().is_some());
}

#[tokio::test]
#[ignore = "needs root and the fou kernel module"]
async fn apply_is_idempotent() {
    load_fou_module();
    let handle = connect().await;

    let _ = handle.delete(&direct_config(DUPLICATE_PORT)).await;
    handle
        .apply(&direct_config(DUPLICATE_PORT))
        .await
        .expect("failed to apply listener");
    handle
        .apply(&direct_config(DUPLICATE_PORT))
        .await
        .expect("applying the same listener again should be a no-op");

    let listeners = handle.show().await.expect("failed to show listeners");
    assert_eq!(
        listeners
            .iter()
            .filter(|listener| listener.port == Some(DUPLICATE_PORT))
            .count(),
        1
    );

    handle
        .delete(&direct_config(DUPLICATE_PORT))
        .await
        .expect("failed to delete listener");
}

#[tokio::test]
#[ignore = "needs root and the fou kernel module"]
async fn parsed_config_can_be_applied_again() {
    load_fou_module();
    let handle = connect().await;

    let _ = handle.delete(&direct_config(REPLAY_PORT)).await;
    handle
        .apply(&direct_config(REPLAY_PORT))
        .await
        .expect("failed to apply listener");

    let listeners = handle.show().await.expect("failed to show listeners");
    let config = find_port(&listeners, REPLAY_PORT)
        .expect("listener not shown")
        .clone();

    // Applying the parsed configuration is a no-op.
    handle
        .apply(&config)
        .await
        .expect("failed to reapply parsed configuration");

    let listeners = handle.show().await.expect("failed to show listeners");
    assert_eq!(find_port(&listeners, REPLAY_PORT), Some(&config));

    handle
        .delete(&config)
        .await
        .expect("failed to delete listener");
}

#[tokio::test]
#[ignore = "needs root and the fou kernel module"]
async fn apply_replaces_different_config() {
    load_fou_module();
    let handle = connect().await;

    let _ = handle.delete(&direct_config(REPLACE_PORT)).await;
    handle
        .apply(&direct_config(REPLACE_PORT))
        .await
        .expect("failed to apply direct listener");
    handle
        .apply(&gue_config(REPLACE_PORT))
        .await
        .expect("failed to replace direct listener with GUE");

    let listeners = handle.show().await.expect("failed to show listeners");
    let listener = find_port(&listeners, REPLACE_PORT)
        .expect("replacement listener not shown");
    assert_eq!(listener.encap, Some(FouEncapType::Gue));
    assert_eq!(listener.ipproto, None);

    handle
        .delete(&gue_config(REPLACE_PORT))
        .await
        .expect("failed to delete listener");
}

#[tokio::test]
#[ignore = "needs root and the fou kernel module"]
async fn bound_ifindex_with_unspecified_local_round_trips() {
    load_fou_module();
    let handle = connect().await;
    let ifindex: i32 = std::fs::read_to_string("/sys/class/net/lo/ifindex")
        .expect("failed to read loopback interface index")
        .trim()
        .parse()
        .expect("invalid loopback interface index");
    let selector = FouConfig::direct(BOUND_PORT, IpProtocol::Udp)
        .local(Ipv4Addr::UNSPECIFIED)
        .ifindex(ifindex);

    let _ = handle.delete(&selector).await;
    handle
        .apply(&selector)
        .await
        .expect("failed to apply interface-bound listener");

    let listeners = handle.show().await.expect("failed to show listeners");
    let listener = find_port(&listeners, BOUND_PORT)
        .expect("interface-bound listener not shown")
        .clone();
    assert_eq!(listener.local, Some(IpAddr::V4(Ipv4Addr::UNSPECIFIED)));
    assert_eq!(listener.ifindex, Some(ifindex));
    assert_eq!(listener, selector);

    // Applying the parsed listener is a no-op.
    handle
        .apply(&listener)
        .await
        .expect("failed to reapply interface-bound listener");

    handle
        .delete(&selector)
        .await
        .expect("failed to delete interface-bound listener");
    handle
        .apply(&listener)
        .await
        .expect("failed to replay interface-bound listener");
    handle
        .delete(&listener)
        .await
        .expect("failed to delete replayed listener");
}

#[tokio::test]
#[ignore = "needs root and the fou kernel module"]
async fn family_cache_can_be_invalidated() {
    load_fou_module();
    let handle = connect().await;

    handle.show().await.expect("failed to show listeners");
    assert!(handle.invalidate_family_cache().await);
    assert!(!handle.invalidate_family_cache().await);

    handle
        .show()
        .await
        .expect("failed to show listeners after invalidation");
    assert!(handle.invalidate_family_cache().await);

    handle.clear_family_cache().await;
    assert!(!handle.invalidate_family_cache().await);
    handle
        .show()
        .await
        .expect("failed to show listeners after clearing the cache");
}
