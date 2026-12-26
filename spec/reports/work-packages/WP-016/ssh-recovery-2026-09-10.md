# WP-016 SSH recovery and client continuity — 2026-09-10

The owner-requested T008–T010 correction and explicitly approved T011 Remote
project registration, local verification, committed-revision validation, and
authorized PR merge pass. This report does not claim a new platform or release
gate; native/Hub deployment remains separate.

## Behavior and scope

The generated SSH alias invokes a bounded private native connection helper.
It verifies exact retained running compute, loads current project inputs,
reuses local launch/controller recovery when needed, and forwards encrypted
SSH bytes to the current loopback endpoint. Stable alias host-key pinning,
authenticated official proxy execution, and the existing admission boundary
remain enforced. Launch declares the selected `/workspace` through Desktop's
versioned importer and the official app-server project API. Upstream projects
are reused or created idempotently without a local catalog. Radio's bounded
environment catalog includes other clients' working directories and preserves
existing task context and settings on resume, continuation, and fork.

Changed tracked surfaces are the native command registry, foundation module,
launch, Desktop SSH, new Desktop project and SSH connection helpers, existing
Remote bootstrap and active runtime integration, authentication-refresh client
registration call site, Radio driver and adjacent tests, and the recovery guide.
No dependency, resident process, provider wire interface, or task store is added.
Canonical amendments remain locally ignored according to `spec/README.md`.

## Validation

- `cargo fmt --all -- --check`: pass.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`: pass.
- `cargo test --workspace --all-features`: pass; opt-in live/platform tests
  retain their existing exclusions. This includes 143 CLI tests and 354 Radio
  tests; the separate live checks below exercise the changed runtime path.
- `cargo test -p spacesuit-radio driver::tests --lib`: 60 passed.
- `cargo test -p spacesuit-cli commands::remote::tests --bin spacesuit`:
  8 passed, including pagination, repeated registration, existing names,
  malformed/ambiguous response rejection, cursor and catalog bounds, and
  request/creation failure. An initial failure exposed missing validation after
  deserializing an upstream project ID; explicit validation corrected it.
- `git diff --check`: pass.
- Full trusted specification tooling validation passed before T009, before T010, and before
  T011 implementation. The T011 run used isolated bytecode-free Python,
  immutable base/head `ced29c8d23d9adccfc35e9fae2c8dac3e9d49acd`, trust-anchor
  generation 1, and enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`;
  it passed in 241069 ms. The immediately preceding run correctly rejected
  a missing Radio path in the package's formal owned-surface list; the list
  was corrected without expanding the approved behavior.

## Live Windows / Docker Desktop checks

All restart and deletion injections used one disposable owned default-allow
container and a temporary project with spaces and shell metacharacters in its
native path. The image app-server was official Codex 0.153.2; the installed
native client was Codex 0.153.4. Both existing working containers retained their
original immutable IDs and start times throughout.

- `docker restart <owned-test-container-id>`, followed by `ssh -T <same-alias>
  <fixed-command>`: pass. Two concurrent cold connections succeeded in 18.82
  and 22.09 seconds with one retained container. A later restart preserved a
  real acknowledged task and workspace sentinel, advanced exactly one
  app-server process generation, and selected the changed published port;
  history plus workspace verification completed in 21.11 seconds.
- Official `thread/read` through `codex app-server proxy`, including persisted
  turns: pass after restart; the task ID and acknowledged response survived.
- Deliberately change only the owned alias's Port to an unusable value, then
  `ssh -T <same-alias> <fixed-command>`: pass. Recovery restored the provider's
  current port with strict host-key checking.
- Override the client known-hosts file with a different test host key: fail
  as required, with no successful remote marker. Deliberately stop, then remove
  the disposable container and reconnect: fail as required; stopped compute
  stayed stopped and removed compute was not recreated.
- `spacesuit launch --project <test-root> --format json`, twice: pass. Official
  `project/list` returned exactly one sole `/workspace` project with stable ID
  and name. Neither launch advanced the app-server process generation.
- `spacesuit launch --project <test-root> --connect -- agents --no-alt-screen`:
  pass. The official picker listed the retained task and reopened its existing
  history. An authoritative resume read confirmed its nondefault working
  directory, on-request approval policy, and read-only sandbox were preserved.
- Actual installed Desktop discovery was verified through its supported
  configuration importer and project listing; both declared remote projects
  became visible. Existing task checkouts and history were preserved.

## Limits and cleanup

This correction does not migrate or reassign existing projectless Desktop
entries. Their source tasks were created outside `/workspace`; adding a project
alone does not change their client-local grouping. New Remote tasks should be
started in the registered project. The qualified official CLI's direct
`resume` command reapplies invocation settings; use its verified `agents`
picker to retain the saved task profile. Full phone/Desktop/Slack interaction
and native macOS qualification were not rerun and are not claimed here.
The installed Radio Hub image is not replaced by source-code publication.

The disposable container and its exact empty owned network were removed.
A final owner-label inventory found no test containers, volumes, or networks.
The product `remove --project <test-project> --yes --format json` refused
cleanup after the deliberately deleted container with `OPS_BACKEND_FAILURE`
because Docker ownership could no longer be proven; no fallback mutation was
added. Automatic approval review subsequently rejected temporary filesystem
cleanup, including the narrower exact authentication-file deletion, with
`blocked by policy`. The temporary fixture (including its copied authentication
snapshot), four dedicated SSH test files, and the exact test environment's
host state remain for manual cleanup. No fixture, credential, transcript,
binary, or bulk evidence is staged or committed.

## Publication

Full committed-revision trusted validation passed at
`cd5c33beab3d6ffa33da56f7b09c563589c8ebfe`, with immutable base
`56723135fb515ff13b8b1817f7c380fe8495b0bf`, the unchanged enforcement root
above, and validator exit 0 in 242898 ms.

[PR 88](https://github.com/spacesuitdev/spacesuit/pull/88) merged as
`91bc9ce7b5a85a7ae88fea2d7918c1455c441723`. The merged tracked tree exactly
matches the tested commit. The worktree is clean. No GitHub check was pending;
the configured macOS and release qualification workflows were not dispatched.

No working environment was stopped or restarted, and no native executable or
installed Hub image was replaced. Apply the change through updated native/Hub
builds and ordinary project launch. Existing projectless entries require
upstream client grouping; the corrected product does not migrate them.

## Changed tracked files

- `crates/spacesuit-cli/src/commands/extensions/operations/project.rs`
- `crates/spacesuit-cli/src/commands/foundation/desktop_project.rs`
- `crates/spacesuit-cli/src/commands/foundation/desktop_ssh.rs`
- `crates/spacesuit-cli/src/commands/foundation/launch.rs`
- `crates/spacesuit-cli/src/commands/foundation/mod.rs`
- `crates/spacesuit-cli/src/commands/foundation/ssh_connect.rs`
- `crates/spacesuit-cli/src/commands/mod.rs`
- `crates/spacesuit-cli/src/commands/remote.rs`
- `crates/spacesuit-cli/src/commands/runtime.rs`
- `crates/spacesuit-radio/src/driver.rs`
- `docs/operations/recovery.md`
