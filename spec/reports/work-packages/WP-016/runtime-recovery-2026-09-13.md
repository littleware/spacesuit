# WP-016 runtime interruption recovery — 2026-09-13

The owner-authorized T012 correction passes its bounded Windows / Docker Desktop
acceptance at `7acc2596942447491f26d6f4b9f4d0426f85f5a9`. PR #89 merged that
tree as `6c66c34dc8a6c6ab6cd8366a458f6953663c1f01`. The directly related
Remote-only stop/removal correction passed at
`b92a096a15ad6d9bfa42619f7bab3f82be0aa868`; PR #90 merged its identical tree
as `47c11371e0a3f6e91d8a1f723a290c3b034ee419`. This report does not accept a
new platform or release gate.

## Changed behavior and files

Ordinary owned primary containers use Docker `unless-stopped`; native launch
adopts the policy in place after fresh ownership and immutable-ID checks.
The existing optional Runtime Controller repairs missing app-server and SSH
services in registered running ordinary containers through its durable restart
journal. Its private recovery mode never starts, stops, replaces, or removes
compute, including after a crash or concurrent stop. Restricted compute remains
outside automatic recovery. Existing enrollment, host keys, workspace, and
Codex home are retained.

Remote-only launch uses the existing Controller import and native fences without
enabling or contacting Radio. An optional realization digest in the native fence
preserves exact repeated imports and permits successor compiled plans; older
records remain readable. The Radio relaunch guard distinguishes Radio state
from Remote-only Controller registration. No dependency, daemon, store, remote
control operation, or arbitrary-command interface is added.

Tracked changes are limited to:

- `crates/spacesuit-cli/src/commands/foundation/launch.rs`
- `crates/spacesuit-cli/src/commands/extensions/operations/mod.rs`
- `crates/spacesuit-cli/src/commands/extensions/operations/project.rs`
- `crates/spacesuit-cli/src/commands/radio.rs`
- `crates/spacesuit-cli/src/commands/runtime.rs`
- `crates/spacesuit-provider-docker/src/bin/spacesuit-runtime-controller.rs`
- `crates/spacesuit-provider-docker/src/provider.rs`
- `crates/spacesuit-provider-docker/src/runtime_control.rs`
- `docs/operations/recovery.md`

Canonical amendments and this concise report remain ignored according to
`spec/README.md`.

## Validation

- `cargo fmt --all -- --check`: pass.
- `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`:
  pass.
- `cargo test --locked --workspace --all-features`: pass, including 143 CLI
  tests and 162 Docker-provider tests; existing opt-in platform/network fixtures
  remain excluded. One earlier rerun hit the existing concurrent Desktop
  registration test's file-read failure; the complete CLI suite and subsequent
  complete workspace run passed without a change to that code.
- Focused recovery tests cover missing, foreign, stopped and restricted compute,
  unchanged healthy services, optional Radio keys, immutable policy adoption,
  uncertain readiness, private recovery-key rejection, and a crash after the
  core journal intent but before the backend intent. Native tests cover
  Remote-only relaunch and fingerprint retention across observation/import replay.
- `git diff --check`: pass. `bin/spec-tools traces generate`: pass.
- Full trusted specification tooling validation passed before implementation and at the
  committed revision above: immutable base
  `91bc9ce7b5a85a7ae88fea2d7918c1455c441723`, anchor generation 1, enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`,
  validator exit 0 in 251857 ms. Earlier committed validation correctly rejected
  the branch/package-name mismatch and incomplete owned-path metadata; those
  were corrected without weakening enforcement.
- `docker build -f images/runtime-controller/Dockerfile -t
  spacesuit-runtime-controller:wp016-recovery-test-20260913 .`: pass. The Linux
  Controller implementation in that candidate matches the tested revision;
  subsequent corrections affect only the native client.
- The four-file CLI follow-up repeated formatting, full workspace Clippy and
  tests successfully. Full trusted validation at its committed revision used
  base `6c66c34dc8a6c6ab6cd8366a458f6953663c1f01`, the same anchor and
  enforcement root, and exited 0 in 254204 ms. Trace generation passed. Both
  merged Git trees were verified identical to their tested PR heads. GitHub
  reported no additional status checks for the follow-up.

## Disposable live acceptance

All interruption injections used one newly created owned test container with
container-local workspace and Codex home, Codex 0.153.2, Radio disabled, and
Remote lifecycle registration ready. The two original work containers were
never removed, replaced, or used for failure injection.

1. `spacesuit init --local-only --project <fixture>` and `spacesuit launch
   --project <fixture> --format json`: pass. The first relaunch exposed the
   Radio-state guard error; adding authentication exposed missing Remote-only
   profile succession. Both were corrected and repeated launches returned ready
   with the same compute and app-server generation; native workspace project
   registration returned ready.
2. Direct authenticated SSH with `ProxyCommand=none` and strict host-key checking,
   official `codex app-server proxy`, `thread/start`, `turn/start`, and
   `thread/read` with `includeTurns: true`: pass. The server acknowledged the
   test turn, and a separate workspace sentinel was retained. Test metadata
   contains no credentials or raw conversation transcript.
3. Disable the test alias's local repair helper, then `docker restart --time 3
   <test-container-id>` with Controller running: pass. Independent process and
   Controller-state observations proved automatic app-server and SSH recovery
   in 9.76 seconds, before the explicit SSH/history verification. Environment
   and app-server generations each advanced once; compute ID, profile generation,
   and pinned host key stayed unchanged. Direct SSH history and sentinel reads
   passed afterward.
4. `docker stop --time 3 <controller-id>`, `docker restart --time 3
   <test-container-id>`, then `docker start <controller-id>`: pass. Neither client
   service existed before the Controller started; both returned automatically in
   9.32 seconds afterward. Generations advanced once and the same acknowledged
   history plus workspace sentinel remained accessible through direct SSH.
5. `docker stop --time 3 <test-container-id>`, then `docker restart --time 3
   <controller-id>`: pass. Repeated observations over 12 seconds proved the
   intentionally stopped test compute remained stopped.

## Remote-only cleanup follow-up

Removing the disposable fixture exposed two remaining Radio-only assumptions:
final cleanup required a Radio credential for a Controller registration, and
native stop/removal skipped Controller generation reconciliation when Radio
was disabled. The follow-up uses the existing independent Controller
reconciliation and deregistration paths, while retaining the Radio credential
checks for actual Radio state. It adds no protocol, dependency, store, or
runtime process.

The first fixture's compute had already been removed by the earlier version,
leaving native generation 2 behind Controller generation 4. A one-time exact
administration request retired only that disposable registration after fresh
container/network/volume absence checks; native removal then finalized its
inert state. This is not evidence of automatic migration for previously
partially removed records with stale generations.

A freshly created disposable environment then passed the complete native path:
launch with Radio disabled, container interruption and Controller recovery,
native stop at the advanced generation, relaunch using the same immutable
container, and full removal from running state. One initial optional import
reported unavailable; repeated launch completed registration. Final checks
proved no fixture compute, network, volume, Controller registration, or native
lifecycle record remained, and every other Controller registration remained.
The generated fixture SSH files were retired recoverably, its declaration was
removed from Desktop's supported project configuration, and all unrelated
configuration values were verified unchanged.

## Limits and deployment

No host-wide Docker/WSL restart, native macOS replay, or phone UI interaction was
performed. Retained app-server/enrollment recovery is proven locally; actual
iPhone pairing and UI reconnection require verification on the phone. Service
health alone is not treated as per-environment readiness.

Before replacing the installation Controller, its bounded nonsecret state was
backed up consistently and verified unchanged after the candidate upgrade. Both
original containers retain their immutable IDs, original images, and
container-local storage. Read-only preflight confirmed their current
configuration digests equal their saved digests and no storage transfer is
pending. Both original containers were started in place and then launched
through the merged native client. Spacesuit returned Radio and Remote lifecycle
ready; the unrelated project returned Radio disabled and Remote lifecycle ready. Both retained
their original images and immutable container IDs and now use `unless-stopped`.

Authenticated SSH through each normal generated alias passed. Direct strict SSH
plus the official app-server proxy could list and read the retained tasks with
full turns: one Spacesuit task with ten turns, and one unrelated-project task with eight
turns. Read-only checks before and after restoration matched Git HEAD, the
tracked work-diff hash, the untracked path-catalog hash, and the history file
count and total byte count. No original work container was removed, replaced,
or used for interruption testing.

The installed Controller image is
`spacesuit-runtime-controller:wp016-6c66c34`, image ID
`sha256:c4172eb0379a3c422d22434d349fecfae5b310eafbd7bf396f36ce3a165f7469`
(the Docker Desktop OCI image index).
It is healthy and retains the existing state volumes. The CLI-only follow-up
does not change that image's implementation.

`packaging/windows/package.ps1 -OutputDirectory <new-owned-output>` passed from
the clean merged revision `47c11371e0a3f6e91d8a1f723a290c3b034ee419`.
All manifest artifact digests were checked. The package archive SHA-256 is
`edd7805366ad165222f956c106e3359b588a859cc1ec2b5bf2e6e14e9f534844`.
The known local executable was atomically replaced, with its previous build
retained for rollback and existing client processes left running.
`spacesuit --version --format json` reports build
`release-0.1.0-47c11371e0a3`; installed executable SHA-256 is
`be7e3339da1f920a2a54d6c951e7e56f8b23dcc71c9784f5a93bff7be3865684`.
Both normal generated SSH aliases passed again after the final executable
replacement. The original immutable container IDs and running state were
rechecked, and the selected command resolves to the updated executable.

Publication: [PR #89](https://github.com/spacesuitdev/spacesuit/pull/89),
[PR #90](https://github.com/spacesuitdev/spacesuit/pull/90).
