// SPDX-License-Identifier: MIT

#![cfg(feature = "async_io_socket")]

use futures_util::future::join;
use nl_fou::{FouError, proto::NetlinkProtoError, sys::AsyncIoSocket};

async fn connection_round_trip() -> Result<(), Box<dyn std::error::Error>> {
    let (conn, handle, messages) =
        nl_fou::new_connection_with_socket::<AsyncIoSocket>()?;
    drop(messages);

    let connection = async move {
        conn.await?;
        Ok::<(), NetlinkProtoError>(())
    };
    let operation = async move {
        handle.clear_family_cache().await;
        assert!(!handle.invalidate_family_cache().await);
        Ok::<(), FouError>(())
    };

    let (connection_result, operation_result) =
        join(connection, operation).await;
    operation_result?;
    connection_result?;
    Ok(())
}

#[test]
fn async_io_runtime_drives_connection() {
    async_io::block_on(connection_round_trip())
        .expect("async-io FOU connection failed");
}
