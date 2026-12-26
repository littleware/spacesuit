# WP-016 deletion and current-configuration reconnect — 2026-09-10

The owner-approved T007 implementation, native Windows / Docker Desktop
checks, committed-revision validation, pull-request integration, native package
verification, and local executable installation pass.

The public defaults are `storage.workspace: container` and
`storage.codex_home: container`. Either directory can independently use
`volume`. Managed replacement preserves the complete directories through a
bounded archive stream and retains the exact stopped source until the
successor is durably recorded. Configuration and acquisition settings do not
change the selected project/session identity. Reconnect applies current
projections and portable native Codex settings.

## Validation

- `cargo fmt --all -- --check`: pass.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`: pass.
- `cargo test --workspace --all-features --quiet`: 930 passed; 15 opt-in
  live/platform tests excluded from this invocation. The two storage tests
  below were separately executed against Docker Desktop.
- `git diff --check`: pass.
- Trusted specification tooling validation passed before implementation and again after
  the bounded Compose discovery clarification, using immutable base
  `88ae9678d6ac8c46912d451ffcf74b2b7d5cde55`, unchanged enforcement root,
  trust-anchor generation 1, and isolated Python. Final validation at
  `c01665ee2fd45f0c9cae71361d0e1f4288aedc34` passed in 289453 ms, exit 0, with
  enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`.

Native tools: Rust 1.94.1, Docker client/server 29.7.2, Compose 5.4.0,
`desktop-linux`; the test image contained official Codex 0.153.2 and the native
interactive client was Codex 0.153.4. Runtime image:
`sha256:5cdf58f04e66e2fcdaab1817589b876c8ed4ac5db104b8f8d4b2fd6214f78d10`.

## Real storage and recovery checks

With `SPACESUIT_WP005_DOCKER_CONTEXT=desktop-linux` and
`SPACESUIT_WP005_DOCKER_IMAGE` set to that image, execute:

```text
cargo test -p spacesuit-provider-docker --test docker_foundation_smoke native_storage_ -- --ignored --nocapture
```

Both tests passed in 234.53 seconds. They cover all four storage selections,
opposite-mode migration and another immutable replacement, retained Git
commits, dirty/untracked/ignored files, a nested Git worktree, and Codex history.
Exact container deletion preserves only selected volumes. Deleting a
volume-backed primary before selecting container storage starts fresh and
retires the obsolete owned volumes only after the fresh record is durable.

Injected transfer failure preserves the stopped source and allows repair and
retry. Repeated completion from the same pending record succeeds after source
retirement. Restricted replacement interrupted after namespace creation and
transfer recovers through fresh admission; an old receipt and pre-admission
exec remain denied. Data ownership stays writable by the runtime user.

## Native CLI and Docker Desktop

- `spacesuit launch --session regression` with model/effort, environment,
  mount and copied-file changes: same environment name; immutable changes
  replace compute while Git commits, edits, untracked/ignored files and
  history survive. A real `launch --connect` renders the configured model
  with maximum reasoning effort. Explicit native overrides retain priority.
- Launch after changing only a copied source refreshes its target without
  replacing compute. An unavailable source fails and preserves the previous
  target. Removing a declaration retires only the unchanged owned target.
  The same source-only refresh and missing-source checks pass with a healthy
  restricted controller and unchanged YAML.
- Export from stopped container-local storage produces an archive containing
  the Git checkout and correct HEAD metadata. Inseparable compute-only and
  workspace-only removal selections are rejected; full `remove --yes` passes
  for ordinary and restricted container storage and retained volumes.
- Docker Desktop group deletion initially failed for a direct-created
  replacement. Compose's container selector requires its standard service
  hash. The provider now obtains it from `compose config --hash spacesuit`
  using the existing project and provider overlay. It does not fabricate the
  hash or implement a second hash algorithm.
- After an actual direct replacement, `compose ps --all` lists the primary.
  The owner retried the ordinary group-delete action and confirmed that the
  group and container were removed without separately deleting the container.
  Exact Docker observation confirms the old primary is absent.
- Relaunching that session with a current remote acquisition overlay fetches
  the selected repository commit into a fresh checkout. Both workspace and
  Codex-history deletion markers are absent; the same container name is used;
  no workspace/Codex or staging volume remains.
- The owner also deleted the volume-backed group through Docker Desktop.
  Relaunch reattached both volumes and retained the exact Git commit, edits,
  and history marker.
- A restricted legacy primary missing the service hash was replaced with its
  data preserved. Compose discovery passes, and `StdinOnce=true` remains.

Test resources contain synthetic data only. CLI fixture containers, networks,
volumes and environment registrations have been removed through exact owned
cleanup. An earlier failed disposable fixture required ownership-checked
removal of its recorded partial objects, followed by normal launch and full
removal. No owner workspace or history was used for destructive checks.

## Limits

This is native Windows / Docker Desktop evidence. OrbStack and other platform
replays are unrun; no renewed cross-platform qualification is claimed.
Private-engine storage-format changes remain refused before mutation and
are outside this amendment's storage migration claim. Three earlier test
volumes remain because automatic approval review denied their deletion with
`blocked by policy`; those cleanup actions were not retried.

## Package

`packaging/windows/package.ps1 -OutputDirectory target/wp016-storage-package-c01665e`
passed from the clean committed revision. All four declared artifact hashes
and the ZIP digest were independently verified. Archive SHA-256:
`e0af5c5d3cb7f42aa46aa7fd925083f1e5d93bce48d1f91f86d5990ad45681d5`.

[PR #85](https://github.com/spacesuitdev/spacesuit/pull/85) merged as
`ced29c8d23d9adccfc35e9fae2c8dac3e9d49acd`. Its complete source tree matches
the tested and packaged commit. The existing local executable was atomically
replaced with the verified payload; the previous executable was retained and
its digest rechecked for rollback. Installed payload SHA-256:
`583fd7977a0ea205e7141fc93c56898cfd76ff32ad7fca2bd782d69715a93066`.
Unqualified `spacesuit --version` reports the packaged commit, and
`spacesuit launch --help` succeeds.

The owner's existing environment was not relaunched by this installation.
Its next `spacesuit launch -c` applies the current configuration, migrates any
surviving legacy storage while preserving its contents, and replaces missing
Compose discovery metadata before reporting readiness. That owner's actual
environment migration remains unrun; the native fixture migrations above pass.
