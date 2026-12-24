# Rust crate for linux FOU netlink management

## Features

- The default `tokio_socket` feature provides `new_connection()` using Tokio.
- Disable default features and enable `async_io_socket` to provide
  `new_connection()` using the `async-io` socket. Use
  `new_connection_with_socket()` for a custom socket or runtime.

## To add a FOU listener

```rust
use nl_fou::{FouConfig, IpProtocol};

async fn add_fou_listener() -> Result<(), Box<dyn std::error::Error>> {
    let (conn, handle, _) = nl_fou::new_connection()?;
    tokio::spawn(conn);

    let config = FouConfig::direct(5555, IpProtocol::Udp);
    handle.add(&config).await?;
    Ok(())
}
```

## To list all FOU listeners

`FouHandle::get_all()` returns one `FouConfig` per listener:

```rust
async fn show_fou_listeners() -> Result<(), Box<dyn std::error::Error>> {
    let (conn, handle, _) = nl_fou::new_connection()?;
    tokio::spawn(conn);

    for listener in handle.get_all().await? {
        println!("{listener:?}");
    }
    Ok(())
}
```

## To delete a FOU listener

The local port, address family, local and peer addresses, peer port and
interface index identify a listener. `FouConfig::new()` sets the defaults of
`ip fou del`:

```rust
use nl_fou::FouConfig;

async fn delete_fou_listener() -> Result<(), Box<dyn std::error::Error>> {
    let (conn, handle, _) = nl_fou::new_connection()?;
    tokio::spawn(conn);

    handle.delete(&FouConfig::new(5555)).await?;
    Ok(())
}
```

## Notes

- `FouConfig::direct(port, protocol)` and `FouConfig::gue(port)` create
  complete IPv4 listener configurations. `FouConfig::new(port)` creates the
  base configuration with direct FOU encapsulation.
- `FouHandle::add()` validates the configuration as `ip fou` does: a
  direct listener needs `ipproto`, a GUE listener must not set it, and a
  peer address and a peer port come in pairs. `FouConfig::build()` also
  rejects unsupported commands, address families, encapsulation types and
  protocols, as well as invalid interface indexes.
- `FouHandle::add()` fails when a listener which holds the same local
  port, address family, addresses, peer port and interface index exists,
  delete it first to replace it.
- `FouConfig` is `#[non_exhaustive]`, it can not be built with a struct
  literal outside of this crate. Use `FouConfig::direct()`,
  `FouConfig::gue()`, or `FouConfig::new()` with the fluent setters instead.
- `FouConfig::build()` validates the configuration and turns it into a
  `FouMessage`. Use `FouHandle::request()` with a complete
  `NetlinkMessage<GenlMessage<FouMessage>>` for low-level control.
- `FouHandle::get()` gets one listener selected by the full listener key.
  A missing listener reports `ErrorKind::NotFound` with the kernel `ESRCH`
  details. `FouHandle::get_all()` parses every modeled attribute the kernel
  reports; the returned configuration can be applied again with
  `FouHandle::add()`. Parsing uses `TryFrom<FouMessage>`: unmodeled attributes
  are discarded and messages which are not valid add configurations are
  rejected. Use `FouHandle::request()` for a lossless low-level reply.
- The `fou` kernel module does not auto-load when the generic netlink
  family is resolved, load it with `modprobe fou` before adding a
  listener.
- The generic-netlink, netlink packet, protocol, and socket types used in
  public signatures are re-exported as `genl`, `packet_core`, `packet_fou`,
  `packet_generic`, `proto`, and `sys`.
