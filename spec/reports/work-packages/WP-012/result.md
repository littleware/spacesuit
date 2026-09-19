# WP-012 result: agent-driven Kubernetes development

Result: passed; G7 contribution complete

The corrected implementation was tested at
`dc4b5fffd0c4cd646266e0e4bc31887d04a8c3cb` on native Windows 10 x64
build 19045 with Docker Desktop Linux engine 29.3.1.

## Product verification

- `cargo test -p spacesuit-core kubeconfig`: 6 passed, 0 failed.
- `cargo fmt --all -- --check`: passed.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`:
  passed.
- `cargo test --workspace --all-targets --all-features`: passed.

The focused tests cover the single-file and directory seed paths, mode `0600`,
existing-context selection, literal-loopback-only server rewriting, preservation
of remote endpoints and companion files, and fail-closed invalid inputs.

## Live two-phase result

1. Phase A started an ordinary Spacesuit environment from the project image
   with neither `k3d` nor `kubectl` installed. The agent obtained and
   checksum-verified k3d 5.9.0 and kubectl 1.35.5, created exactly cluster
   `spacesuit-wp012-7d3c14e7`, and completed create/read/update/read operations
   against a marker ConfigMap over TLS.
2. The agent exported a mode-`0600` kubeconfig whose current context was
   `k3d-spacesuit-wp012-7d3c14e7`, server was
   `https://127.0.0.1:58443`, and TLS server name was `127.0.0.1`.
3. A separately created fresh Spacesuit environment received that file through
   the production kubeconfig projection. It observed server
   `https://host.docker.internal:58443` with the port, context, credentials,
   certificates, and TLS identity preserved.
4. The fresh agent authenticated, read both exact Phase A marker values, then
   created, read, updated, re-read, deleted, and confirmed absence of a second
   ConfigMap.
5. The agent deleted the exact k3d cluster and verified it absent. Both
   disposable Spacesuit environments and their owned volumes, build image,
   host state, credential-bearing handoff file, and temporary files were then
   removed; no test-owned container, volume, network, or image remains.

No Kubernetes-specific controller, provider, command family, lifecycle state,
SDK, daemon, or retained evidence system was used or added. Physical macOS and
live cloud-cluster conformance remain deferred.
