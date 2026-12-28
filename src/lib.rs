// SPDX-License-Identifier: MIT

//! This crate provides methods to manage FOU (foo over UDP) listeners via
//! the generic netlink protocol, as the `ip fou` command of
//! [iproute2](https://git.kernel.org/pub/scm/network/iproute2/iproute2.git)
//! does.
//!
//! To apply a FOU listener which encapsulates UDP to port 5555:
//!
//! ```no_run
//! # #[cfg(feature = "tokio_socket")]
//! # fn apply_example() {
//! use nl_fou::{FouConfig, IpProtocol};
//!
//! async fn apply_fou_listener() -> Result<(), Box<dyn std::error::Error>> {
//!     let session = nl_fou::FouSession::new()?;
//!
//!     let config = FouConfig::direct(5555, IpProtocol::Udp);
//!     session.handle().apply(&config).await?;
//!     Ok(())
//! }
//! # }
//! ```
//!
//! To list all FOU listeners, [FouHandle::show] takes no filter and turns
//! every listener of the kernel reply into a [FouConfig]:
//!
//! ```no_run
//! # #[cfg(feature = "tokio_socket")]
//! # fn show_example() {
//! async fn show_fou_listeners() -> Result<(), Box<dyn std::error::Error>> {
//!     let session = nl_fou::FouSession::new()?;
//!
//!     for listener in session.handle().show().await? {
//!         println!("{listener:?}");
//!     }
//!     Ok(())
//! }
//! # }
//! ```
//!
//! To delete a FOU listener, its local port, address family, addresses, peer
//! port and interface index identify it; [FouConfig::new] sets the defaults
//! of `ip fou del`:
//!
//! ```no_run
//! # #[cfg(feature = "tokio_socket")]
//! # fn delete_example() {
//! use nl_fou::FouConfig;
//!
//! async fn delete_fou_listener() -> Result<(), Box<dyn std::error::Error>> {
//!     let session = nl_fou::FouSession::new()?;
//!
//!     session.handle().delete(&FouConfig::new(5555)).await?;
//!     Ok(())
//! }
//! # }
//! ```
//!
//! `FouSession` is the convenience for Tokio: it spawns the connection and
//! hides the unsolicited message stream. Use `new_connection()` or
//! [`new_connection_with_socket`] to control the runtime, socket, or
//! unsolicited stream yourself.
//!
//! A [FouConfig] which [FouHandle::show] returned describes a modeled
//! listener of the kernel, [FouHandle::apply] accepts it again. Use
//! [FouHandle::request] when unmodeled attributes must be retained.

mod config;
mod connection;
mod error;
mod handle;

// Re-export crates whose types are part of this crate's public API.
pub use genetlink as genl;
pub use netlink_packet_core as packet_core;
pub use netlink_packet_fou as packet_fou;
#[doc(no_inline)]
pub use netlink_packet_fou::{
    FouAddressFamily, FouAttribute, FouCmd, FouEncapType, FouIpProtocol,
    FouMessage, IpProtocol,
};
pub use netlink_packet_generic as packet_generic;
pub use netlink_proto as proto;
pub use netlink_proto::sys;

#[cfg(feature = "tokio_socket")]
pub use self::connection::FouSession;
#[cfg(any(feature = "tokio_socket", feature = "async_io_socket"))]
pub use self::connection::new_connection;
pub use self::{
    config::FouConfig,
    connection::new_connection_with_socket,
    error::{ErrorKind, FouError},
    handle::FouHandle,
};

// Compile the examples of the README as doc tests.
#[cfg(all(doctest, feature = "tokio_socket"))]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
