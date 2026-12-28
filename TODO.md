# TODO

## API design decisions

- [x] Use one shared `FouConfig` manifest with public, non-exhaustive
  properties. `apply()` uses the full configuration, `show()` lists every
  listener without a filter, and `delete()` uses the listener key properties.
- [x] Parsed-dump fidelity: `TryFrom<FouMessage>` validates the modeled
  configuration as an add request and discards unmodeled attributes. The raw
  request API remains the lossless interface.
- [x] Missing-listener semantics: kernel `ESRCH` is classified as
  `ErrorKind::NotFound` while retaining the errno and netlink request.
- [x] Keep direct async `apply()`, `show()` and `delete()` methods rather
  than operation-specific request objects. None of the operations has
  per-request options, synchronous validation is already available through
  `FouConfig::build()`, and request structs would only wrap the same
  messages behind `.execute()` while adding three public types and
  breaking call sites. Wire parity is possible by sharing the existing
  helper paths, but does not justify the extra API surface on its own.
- [x] Add an owned Tokio session convenience, `FouSession`, which spawns the
  connection on the current Tokio runtime and hides the unused unsolicited
  message stream. Tuple constructors `new_connection()` and
  `new_connection_with_socket()` remain for custom runtimes and socket types.
- [x] Expose generic-netlink family cache invalidation on `FouHandle`:
  `clear_family_cache()` and `invalidate_family_cache()` delegate to
  `GenetlinkHandle`, matching the sibling netlink crates. Invalidation stays
  caller-driven because this crate does not subscribe to `nlctrl`
  notifications; callers can refresh the cached `fou` family ID after the
  module is reloaded.

## Validation and release

- [x] Add a runnable async-io example and test. The example and integration
  test select `async-io` plus `AsyncIoSocket` explicitly through
  `new_connection_with_socket()`, and drive the connection on
  `async-io::block_on()` under the `async_io_socket` feature.
- [ ] Add a CI matrix covering default features, no default features,
  `async_io_socket`, `--all-targets`, Clippy, and documentation tests, plus a
  privileged Linux job for the ignored kernel tests.
- [ ] Prepare the next breaking release. Choose the version, likely `0.2.0`,
  and update `CHANGELOG` for structured errors, shared handles, the
  `show()`/`apply()` API, the raw request signature, stricter config
  validation, dependency re-exports, and the feature rename.
