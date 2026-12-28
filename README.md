# Rust crate for linux FOU netlink management

## Features

- The default `tokio_socket` feature provides `FouSession`, which spawns the
  connection on the current Tokio runtime and hides the unsolicited message
  stream, as well as `new_connection()` for the connection, handle, and
  stream tuple.
- Disable default features and enable `async_io_socket` to provide
  `new_connection()` using the `async-io` socket. Use
  `new_connection_with_socket()` for a custom socket or runtime, see
  `examples/show_fou_listeners_async_io.rs` for selecting `async-io` and
  `AsyncIoSocket` explicitly.

## To apply a FOU listener

`FouHandle::apply()` creates the listener or reconciles an existing listener
with the same key. Applying the same configuration twice is a no-op.

```rust
use nl_fou::{FouConfig, IpProtocol};

async fn apply_fou_listener() -> Result<(), Box<dyn std::error::Error>> {
    let session = nl_fou::FouSession::new()?;

    let config = FouConfig::direct(5555, IpProtocol::Udp);
    session.handle().apply(&config).await?;
    Ok(())
}
```

## To show all FOU listeners

`FouHandle::show()` takes no filter and returns one `FouConfig` per listener:

```rust
async fn show_fou_listeners() -> Result<(), Box<dyn std::error::Error>> {
    let session = nl_fou::FouSession::new()?;

    for listener in session.handle().show().await? {
        println!("{listener:?}");
    }
    Ok(())
}
```

## To delete a FOU listener

The local port, address family, local and peer addresses, peer port and
interface index identify a listener. The encapsulation type, IP protocol and
`remcsum_nopartial` are ignored when deleting. `FouConfig::new()` sets the
defaults of `ip fou del`:

```rust
use nl_fou::FouConfig;

async fn delete_fou_listener() -> Result<(), Box<dyn std::error::Error>> {
    let session = nl_fou::FouSession::new()?;

    session.handle().delete(&FouConfig::new(5555)).await?;
    Ok(())
}
```

## Notes

- `FouConfig::direct(port, protocol)` and `FouConfig::gue(port)` create
  complete IPv4 listener configurations. `FouConfig::new(port)` creates the
  base configuration with direct FOU encapsulation.
- `FouConfig` properties are public, and the struct is `#[non_exhaustive]`,
  so it can not be built with a struct literal outside of this crate. Use
  `FouConfig::direct()`, `FouConfig::gue()`, or `FouConfig::new()` with the
  fluent setters instead, or mutate a configuration returned by
  `FouHandle::show()`.
- `FouHandle::apply()` validates the configuration as `ip fou add` does: a
  direct listener needs `ipproto`, a GUE listener must not set it, and a
  peer address and a peer port come in pairs. `FouConfig::build()` also
  rejects unsupported commands, address families, encapsulation types and
  protocols, as well as invalid interface indexes.
- `FouHandle::apply()` is declarative: a missing listener is added, an
  identical listener is left untouched, and a listener with the same key but
  a different modeled configuration is deleted and added again. Replacement
  is not atomic and `apply()` is not cancellation-safe, the listener is
  briefly absent and a failure or cancellation between the delete and add
  leaves it absent.
- `FouHandle::delete()` uses only the listener key fields. Deleting a
  listener which does not exist reports `ErrorKind::NotFound` with the
  kernel `ESRCH` details.
- `FouHandle::show()` returns every listener of the current network
  namespace. Parsing uses `TryFrom<FouMessage>`: unmodeled attributes are
  discarded and messages which are not valid add configurations are
  rejected. Use `FouHandle::request()` for a lossless low-level reply.
- `FouConfig::build()` validates the configuration and turns it into a
  `FouMessage`. Use `FouHandle::request()` with a complete
  `NetlinkMessage<GenlMessage<FouMessage>>` for low-level control.
- `FouSession::new()` requires a Tokio runtime. Dropping the session drops
  its handle and connection task; cloned handles keep the connection running
  until the last clone is dropped. Use `new_connection()` or
  `new_connection_with_socket()` when you need a custom runtime or socket, or
  access to the unsolicited message stream.
- The `fou` kernel module does not auto-load when the generic netlink
  family is resolved, load it with `modprobe fou` before adding a
  listener.
- The generic-netlink family ID is cached per connection. After the `fou`
  module may have been reloaded, call
  `FouHandle::invalidate_family_cache()` or `FouHandle::clear_family_cache()`
  so the next request resolves the family ID again.
- The generic-netlink, netlink packet, protocol, and socket types used in
  public signatures are re-exported as `genl`, `packet_core`, `packet_fou`,
  `packet_generic`, `proto`, and `sys`.
