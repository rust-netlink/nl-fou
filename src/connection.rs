// SPDX-License-Identifier: MIT

use genetlink::RawGenlMessage;
use netlink_proto::{Connection, NetlinkUnsolicitedStream};
use netlink_sys::AsyncSocket;

use crate::{FouError, FouHandle};

/// Create a new FOU connection using the default Tokio socket.
///
/// Returns the connection future, a [`FouHandle`] for sending requests, and
/// the stream of unsolicited messages. Spawn or await the connection future
/// for requests to be processed.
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
