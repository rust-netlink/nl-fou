# TODO

## API design decisions

- [ ] Split request, selector, and listener models. Replace `FouConfig`'s
  optional fields at API boundaries with typed add, lookup/delete selector,
  and parsed listener types, and encode mode as
  `Direct(FouIpProtocol) | Gue`. This requires choosing type names and a
  breaking-change release.
- [ ] Decide parsed-dump fidelity. Standard fields round-trip, including
  zero-address presence needed by `ifindex` or peer port, but
  `FouConfig::from()` still drops unmodeled `FouAttribute::Other`. Choose
  between retaining raw attributes, fallible parsing, or keeping the raw
  request API as the only lossless interface.
- [ ] Decide missing-listener semantics for `FouHandle::get()`. It currently
  returns structured `NetlinkError` for kernel `ESRCH`. Evaluate normalizing
  misses to `Ok(None)` or `ErrorKind::NotFound`.
- [ ] Evaluate operation-specific request objects. Compare add, get, and
  delete request structs with `.execute()` against the current direct async
  methods; adopt them only if synchronous validation and wire parity justify
  the extra API surface.
- [ ] Evaluate an owned Tokio session convenience that spawns the connection
  and hides the unused unsolicited stream. Preserve tuple constructors for
  custom runtimes.
- [ ] Evaluate generic-netlink family cache invalidation. Reloading the
  `fou` module can stale the cached family ID; consider exposing clear and
  invalidate methods as other netlink crates do.
- [ ] Decide the `async_io_socket` compatibility window. The standard
  feature is now `async_io`; keep the alias until a documented breaking
  release or deprecate it explicitly.

## Validation and release

- [ ] Add a runnable async-io example or test. The feature matrix compiles,
  but there is no example that selects a runtime and socket type for
  `new_connection_with_socket()`.
- [ ] Add a CI matrix covering default features, no default features,
  `async_io`, `async_io_socket`, `--all-targets`, Clippy, and documentation
  tests, plus a privileged Linux job for the ignored kernel tests.
- [ ] Prepare the next breaking release. Choose the version, likely `0.2.0`,
  and update `CHANGELOG` for structured errors, shared handles, targeted
  get, the raw request signature, stricter config validation, dependency
  re-exports, and the feature rename.
