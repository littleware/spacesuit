# WP-016 finite SSH preparation — 2026-09-25

The bounded T009 correction passes its Windows implementation and live checks
at `7390105bfefaa0bc8fafcc3fed5945efc2011666`, based on merged main
`d0fdfa189a095377cb5bab961dfb84128d723860`. Final committed specification
validation and hosted macOS checks must pass before merging; their results are
recorded with the pull request. This report does not accept a new release gate.

## Change

The generated alias runs finite native preparation before OpenSSH reads an
owned endpoint include and connects directly. Preparation may run during
selected settings inspection. Ordinary SSH sessions no longer retain the native
executable as a byte relay. Windows repeats finite preparation only on a failed
actual connection, after configuration parsing releases the alias file, so
external-deletion cleanup can finish. That failure path carries no SSH traffic.

The retained-session check reuses normal launch's process discovery. A stale
native process-generation observation no longer rejects a healthy successor
started by the Runtime Controller. Ownership, admission, strict host identity,
stopped/deleted compute behavior, and foreign-file preservation remain enforced.

Changed implementation surfaces are the renamed foundation SSH helper, existing
SSH registration and cleanup, command/module/launch wiring, adjacent tests, and
the recovery guide. Six directly affected canonical artifacts describe the
approved behavior. No service, listener, dependency, or persistent native process
is added. Existing aliases are refreshed through ordinary native launch.

## Validation

- `cargo fmt --all -- --check`: passed.
- `cargo clippy --offline --locked --workspace --all-targets --all-features -j 2
  -- -D warnings`: passed.
- `cargo test --offline --locked --workspace --all-features -j 2`: 1,028 passed,
  19 existing opt-in tests excluded. The parser regression invokes real OpenSSH
  and its native shell with spaces, punctuation, percent signs, and Unicode in
  the helper path; it checks selected/unrelated aliases and failed/missing helpers.
- `cargo test --offline --locked -p spacesuit-cli
  native_removal_retires_registrations_after_stop_component_and_external_deletion
  -- --ignored --nocapture`, with the two documented fixture environment
  variables pointing to one disposable local-image project and the tested CLI:
  passed all three removal paths, including Windows deletion during reconnect.
- `git diff --check`: passed.
- Full trusted preimplementation validation passed at
  `6517108bb2803b59072a4785ef118f0fdd1c86a8`, anchor generation 1, enforcement root
  `sha256:b8f99eee3cdc5a7946970e169558d2802c15a5519f1c8851121d0f24cac69e0e`,
  exit 0 in 394,990 ms.

## Live Windows checks

Windows OpenSSH 9.5p1 and Docker Desktop exercised one owned default-allow
environment using the qualified local Wolfi development image and Codex 0.157.0.
The test copied its native executable into a path containing spaces, punctuation,
percent signs, and Unicode. No user environment was stopped or restarted.

- `ssh -G -T <alias>` prepared the selected connection and returned its current
  loopback endpoint. An unrelated alias did not run preparation.
- A real `ssh -T <alias> <fixed-command>` remained open while the tested native
  executable was renamed, deleted, and replaced, then accepted input and
  completed successfully. A missing helper could not select the saved endpoint.
- `docker restart --time 3 <owned-container-id>` followed by two concurrent SSH
  commands passed with one successor app-server, the same immutable container,
  and intact workspace and Codex-home sentinels. A deliberately stale endpoint
  port was repaired; a different client host-key pin was rejected.
- Independent Controller recovery restored SSH and the app-server in 11.82
  seconds before any native preparation or client connection. Direct SSH then
  exercised `codex app-server proxy` and checked both sentinels. The existing
  T012 evidence supplies actual acknowledged-task persistence; this check does
  not relabel a file sentinel as a conversation-history test.
- Stopped compute remained stopped. Externally deleted compute was not recreated.
  The live removal regression verified retirement of owned registrations after
  external deletion, retained volume ownership, and preservation of manual entries.

The first live runs exposed Windows Match quoting, strict stale-generation
inspection, and a Windows configuration-file deletion lock. The corresponding
parser, restart, and removal checks passed after their corrections.

## Limits and cleanup

Codex Desktop remains optional. Existing server-side Controller recovery is
unchanged; the container entrypoint itself has not gained service supervision.
The generated alias is local to the Docker host. Cross-computer SSH setup is
tracked separately in issue #148; Kubernetes hosting remains deferred.

The owned Docker container/volume/network inventory is empty and the temporary
alias and endpoint registrations are removed. No test project appears in the
Desktop project inventory. Automatic approval review rejected filesystem cleanup
with `blocked by policy`; the disposable project, copied authentication snapshot,
test executable, and three dedicated SSH identity files remain local for owner
cleanup. They are ignored and are not included in this report or commit.

Normal Windows installation still requires release of the previously installed
executable by the pre-existing SSH connection. That connection was not terminated.

## Concurrent runtime-settings reads on macOS, 2026-11-19

The installed CLI was built at `08132179417b54f370342970417975947c50a103` from
base `20c656f63ef1e7b55e1c38d9697e29b85e3aae97`. Lookup and enumeration share
the settings lock on committed records. Publication, removal and recovery take
exclusive access. A reader that encounters replacement files releases its lock
and checks the records again after acquiring exclusive access.

- `cargo test --offline --locked -p spacesuit-core --lib runtime_readers`
  passed both overlap and interrupted-replacement tests.
- Workspace formatting and Clippy passed. The full workspace test run passed
  1,700 tests with 32 existing opt-in tests ignored. Trusted specification tooling validation
  passed on the implementation commit.
- Built with `cargo build --offline --locked --release -p spacesuit-cli` and
  switched the host CLI to that build with Desktop and the remote compute
  running. All 72 `ssh -G` probes in 12 batches of six resolved the selected
  alias to its verified live endpoint and identity. An authenticated
  `git -C /workspace rev-parse --show-toplevel` over SSH returned `/workspace`.
- **Native Desktop fork failed.** Retry on the pending operation and a fresh
  **Fork chat from here → Create a new worktree** from an earlier message in a
  second window both reported `Codex app-server is not available` during
  workspace preparation. The Desktop process and remote container retained
  their original start times. Remote chat history had no new child, and
  `git -C /workspace worktree list --porcelain` still listed only the original
  checkout. Child history and execution in a separate checkout remain unverified.

Desktop build 27194 caches the worktree service by SSH host ID. Its settings
lookup retains the app-server connection present when the service was created.
The client continued to use the disposed connection after the installed CLI
passed concurrent discovery. Recovery of this open client requires Desktop
to bind its worktree operations to the current connection.

Review at `8f70247d2d61cc7de90f855a6656da3abc44c1b9` covered two additional
crash-recovery cases. Before correction, a listing deleted an unrelated
staging file, and a subsequent read restored a project binding after removal
had reported success. Regression tests now verify that recovery recognizes
generated filenames, removal finds backup-only bindings, and another
runtime's binding survives.

- `cargo fmt --all -- --check` and
  `cargo clippy --offline --locked --workspace --all-targets --all-features -- -D warnings` passed.
- `cargo test --offline --locked --workspace --all-features` passed 1,701
  tests with 32 existing opt-in tests ignored. Trusted specification tooling validation
  passed at the reviewed implementation revision.
