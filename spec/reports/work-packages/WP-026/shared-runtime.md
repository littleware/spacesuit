# WP-026 T002: shared runtime extraction

T002 step 3 is complete. The Controller, private administration, preparation,
lifecycle decisions and inventory use the shared runtime implementation. Kubernetes effects and G12
qualification remain for T003–T008.

## Candidate and footprint

Candidate: `65ed5cec6c2a2bfb6ea125d3ce6761af499a7afd` plus the accompanying changes.
Validation used Rust/Cargo 1.94.1, native Windows and Linux amd64, and Docker
Desktop's `desktop-linux` context. The live checks used the existing project image
`sha256:b04cf4336482f3936f9c18c9af1071d5f69e18f960083eee990dc3bea9ec7600`.
The disposable Controller ran the newly built Linux executable.

One new Rust crate, `spacesuit-runtime`, receives the existing Controller
executable, administration/preparation types, launch/Fresh, setup/recreation,
updates, collaboration coordination and client tunnel code. Core owns the neutral
physical-effect contracts and the single provider envelope. Docker implements
those effects and retains its image build rule. No service, executor, external
dependency or second journal is introduced by this extraction.

The project `runtime` field is retained in the expanded configuration. Shared
registration resolves the named machine-local connection and records the project
binding in the existing operations store. Saved selection survives reopening and
changes to the active Docker context. Registration checks the image before
Controller provisioning. Both inventory consumers use the shared
`spacesuit.list/v3` report and optional typed provider observation.

The changed areas are:

- `crates/spacesuit-runtime/`: moved implementation and shared preparation,
  registration, administration and inventory.
- `crates/spacesuit-core/`: neutral backend/Codex types, provider envelope,
  configuration expansion and operations-store bindings.
- `crates/spacesuit-provider-docker/`: physical-effect implementation and image
  preparation; removed the moved orchestration.
- `crates/spacesuit-cli/`: shared API consumers and registration selection.
- Workspace manifests, `images/runtime-controller/Dockerfile`, the expanded
  configuration schema/fixture, and the project-image documentation.

## Verification

| Command | Result |
|---|---|
| `cargo test --workspace --quiet` | PASS: 1,157 tests; 22 explicitly ignored live/platform cases; before the final preflight correction |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS |
| `cargo check --locked -p spacesuit-runtime --all-targets` on Linux | PASS |
| `cargo test --locked -p spacesuit-runtime --lib --quiet` on Linux | PASS: 95 tests, two explicitly ignored network-source cases |
| `cargo test --locked -p spacesuit-runtime --bin spacesuit-runtime-controller --quiet` on Linux | PASS: nine Unix Controller tests |
| `cargo test -p spacesuit-provider-docker --test docker_foundation_smoke native_docker_foundation_preserves_the_local_workspace -- --ignored --exact --nocapture` | PASS: 25.15 s; local workspace and owned cleanup |
| `cargo test -p spacesuit-cli runtime_controller_owns_launch_stop_start_and_full_removal -- --ignored --nocapture` | PASS: 49.84 s; Controller-owned completion, replay, restart, retained stop/start, mount access and full removal |
| `cargo test -p spacesuit-provider-docker --test docker_foundation_smoke native_storage_scopes_preserve_reconfiguration_and_control_deletion -- --ignored --exact --nocapture` | PASS: 200.16 s; all four workspace/Codex-home container/volume combinations |
| Same smoke command with `native_docker_realizes_and_inspects_exact_runtime_security` | PASS: 6.57 s; supported explicit runtime-security settings match observation |
| Same smoke command with `native_docker_exposes_only_explicit_selected_backend_raw_engine` | PASS: 9.28 s |
| Same smoke command with `native_docker_publishes_codex_authentication_one_way_and_atomically` | PASS: 14.04 s |
| Same smoke command with `native_docker_runs_one_verified_app_server_through_authenticated_loopback` | PASS: 17.81 s; authenticated first connection and reconnect to one verified app-server |
| `cargo test -p spacesuit-provider-docker --lib runtime_security -- --nocapture` | PASS: three tests after the preflight correction described below |
| `cargo test -p spacesuit-provider-docker --lib --quiet` | PASS after that correction: 141 tests; one explicitly ignored native-file case |
| `cargo test -p spacesuit-core backend::facade -- --nocapture` | PASS: four correlated-envelope/journal cases |
| `cargo fmt --all --check` and `git diff --cached --check` | PASS |

The final workspace clippy run also passed after the preflight correction.

The Controller test used one disposable registration and synthetic authentication.
The submitting client exited before launch completed. A subsequent query observed
the same compute, real file I/O succeeded, and the workspace marker survived
Controller restart and environment stop/start. Live authentication writes were
visible in both directions; a selected read-only file rejected writes. Delete
removed the environment and unregister left no project. The disposable Controller
container and state volume were then removed after verifying their ownership and
empty inventory.

The first live invocation supplied a non-normalized Windows fixture path and was
rejected before registration. The fixture now canonicalizes its existing project
directory, matching ordinary CLI project selection; the complete rerun passed.

The security smoke also exposed an existing incompatible combination: Docker
rejects setting the required project/session hostname together with a host UTS
namespace. The provider now returns `DKR_CAPABILITY_UNSUPPORTED` with that exact
reason before any Docker call. The current contract already requires exact
preflight refusal for unsupported combinations. The supported security fixture
keeps the other host namespaces, privilege, capability, seccomp, user-namespace
and SYS_PTRACE assertions; the incompatible UTS request has an independent
no-effects assertion. The complete live rerun passed, with exact owned cleanup.

Shared tests cover correlated envelope/plan validation, observation uncertainty,
intent-before-effect ordering, immutable resources, interrupted lifecycle recovery,
quotas, update activation and schema-valid inventory. The registration test reopens
the real operations store and refuses changed target identity. The preparation
test proves an unavailable image never reaches the provisioning callback.

Trusted full specification validation passed with `GITHUB_BASE_REF=main`:

```powershell
& $Python -I -B $TrustedBootstrap --repo-root $RepoRoot --git-executable $Git `
  --base-commit 8a3c2d4b3e65b11e3e9fbe28eb96f16a655bfb24 `
  --head-commit 65ed5cec6c2a2bfb6ea125d3ce6761af499a7afd
```

Final receipt after the preflight correction and report/task updates: `passed`,
validator exit 0, 366,742 ms, enforcement root
`sha256:1b58649d258d9f77040c2b83203ec696811494e451a7ebc9874b9c54c5187e38`.
An obsolete interface identifier in one test fixture was corrected before this
successful run; the preceding full run also passed in 375,134 ms. Trace generation
passed before the final run. No validation tool or policy was changed.

Ordinary build caches remain disposable. Automatic approval review rejected
removing the task's ignored `target/wp026-stage3` fixture directory with
`blocked by policy`; it remains local and untracked. It contains synthetic fixture
files and the copied Controller test executable, not qualification evidence.
