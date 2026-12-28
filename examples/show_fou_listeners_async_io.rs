// SPDX-License-Identifier: MIT

use std::error::Error;

use futures_util::future::join;
use nl_fou::{FouError, proto::NetlinkProtoError, sys::AsyncIoSocket};

async fn run() -> Result<(), Box<dyn Error>> {
    // Select the async-io socket explicitly instead of relying on the
    // default socket type.
    let (conn, handle, messages) =
        nl_fou::new_connection_with_socket::<AsyncIoSocket>()?;
    // FOU does not send unsolicited notifications.
    drop(messages);

    let connection = async move {
        conn.await?;
        Ok::<(), NetlinkProtoError>(())
    };
    let show = async move {
        for listener in handle.show().await? {
            println!("{listener:?}");
        }
        Ok::<(), FouError>(())
    };

    // Drive the connection and the request on the same future. Dropping the
    // handle when `show` finishes lets the connection shut down cleanly.
    let (connection_result, show_result) = join(connection, show).await;
    show_result?;
    connection_result?;
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("debug"),
    )
    .init();

    async_io::block_on(run())
}
