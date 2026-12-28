// SPDX-License-Identifier: MIT

use genetlink::RawGenlMessage;
use netlink_proto::{Connection, NetlinkUnsolicitedStream};
use netlink_sys::AsyncSocket;

use crate::{FouError, FouHandle};

/// Create a new FOU connection using the default socket.
///
/// With the default `tokio_socket` feature this uses Tokio; with
/// `async_io_socket` enabled and `tokio_socket` disabled it uses async-io.
///
/// Returns the connection future, a [`FouHandle`] for sending requests, and
/// the stream of unsolicited messages. Spawn or await the connection future
/// for requests to be processed. For the common Tokio case, `FouSession`
/// spawns the connection and hides the unused unsolicited stream.
#[cfg(any(feature = "tokio_socket", feature = "async_io_socket"))]
#[allow(clippy::type_complexity)]
pub fn new_connection() -> Result<
    (
        Connection<RawGenlMessage>,
        FouHandle,
        NetlinkUnsolicitedStream<RawGenlMessage>,
    ),
    FouError,
> {
    new_connection_with_socket()
}

/// Create a new FOU connection using the specified async socket type.
#[allow(clippy::type_complexity)]
pub fn new_connection_with_socket<S>() -> Result<
    (
        Connection<RawGenlMessage, S>,
        FouHandle,
        NetlinkUnsolicitedStream<RawGenlMessage>,
    ),
    FouError,
>
where
    S: AsyncSocket,
{
    let (mut conn, handle, messages) = genetlink::new_connection_with_socket()?;
    // The kernel reports the result of a dump in the message which ends the
    // dump, forward it so that a failed dump is not silently truncated.
    conn.set_forward_done(true);
    Ok((conn, FouHandle::new(handle), messages))
}

/// An owned FOU connection running on the Tokio runtime.
///
/// [`FouSession::new`] opens a connection, spawns its event loop on the
/// current Tokio runtime, and keeps the handle. The unsolicited message
/// stream is dropped because FOU does not send unsolicited notifications;
/// use [`new_connection`] when the stream, a custom socket, or another runtime
/// is needed.
///
/// Dropping the session drops its handle. The connection keeps running while
/// cloned handles exist and shuts down after the last one is dropped.
#[cfg(feature = "tokio_socket")]
#[derive(Debug)]
#[must_use = "dropping the session closes its connection"]
pub struct FouSession {
    handle: FouHandle,
    _task: tokio::task::JoinHandle<()>,
}

#[cfg(feature = "tokio_socket")]
impl FouSession {
    /// Open a FOU connection and spawn it on the current Tokio runtime.
    ///
    /// The session owns the connection task and its [`FouHandle`].
    ///
    /// # Errors
    ///
    /// Returns an error when opening the netlink socket fails.
    ///
    /// # Panics
    ///
    /// Panics when called outside a Tokio runtime, like [`tokio::spawn`].
    pub fn new() -> Result<Self, FouError> {
        let (conn, handle, messages) = new_connection()?;
        drop(messages);
        let task = tokio::spawn(async move {
            if let Err(err) = conn.await {
                log::debug!("FOU netlink connection stopped: {err}");
            }
        });
        Ok(Self {
            handle,
            _task: task,
        })
    }

    /// Return the handle used to send FOU requests.
    pub fn handle(&self) -> &FouHandle {
        &self.handle
    }
}
