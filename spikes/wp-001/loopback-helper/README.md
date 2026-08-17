# WP-001 loopback helper

This package is a disposable feasibility connector for WP-001. A trusted host
controller invokes the binary inside the primary Spacesuit environment through
the selected backend's authenticated exec/attach channel. The helper connects
that channel to the already-running Codex app-server on a literal in-environment
loopback address.

It is not a Spacesuit driver, daemon, sidecar, proxy service, or production
component. It creates no listener and publishes no port. It performs no DNS
lookup and accepts exactly one endpoint argument containing a literal loopback
IP address and nonzero port:

```text
loopback-helper 127.0.0.1:4500
loopback-helper [::1]:4500
```

Names such as `localhost`, non-loopback addresses, port zero, missing ports,
and extra arguments are rejected before any connection attempt.

After connecting, the helper copies stdin to TCP and TCP to stdout concurrently.
It does not interpret WebSocket framing, authentication data, app-server
messages, or any other payload bytes. It does not log or persist payloads. EOF
on stdin half-closes the TCP write direction so the peer can finish cleanly;
peer closure terminates the connector without waiting indefinitely for terminal
stdin.

Build and verify this independent, zero-dependency package with:

```text
cargo fmt --manifest-path spikes/wp-001/loopback-helper/Cargo.toml --check
cargo test --manifest-path spikes/wp-001/loopback-helper/Cargo.toml
cargo clippy --manifest-path spikes/wp-001/loopback-helper/Cargo.toml --all-targets -- -D warnings
```

