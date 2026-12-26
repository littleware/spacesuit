# WP-006 result: interactive Codex foundation

Result: complete

WP-006 delivered the bounded production Codex transport in
`6f9aaeeb0bbf14a057139e4b93662f6798c27de0` through
[PR 11](https://github.com/spacesuitdev/spacesuit/pull/11), then closed the reopened
VS Code Dev Containers gap in `0906dfc045c6d9fed4b92a0534a74ac70fa0b085`
through [PR 45](https://github.com/spacesuitdev/spacesuit/pull/45).

## Implemented

- strict Rust release-pair, session, transport, argument, and stable-error
  values bound to the frozen Codex interface fingerprint;
- behavior-compatible use of the official native Codex already installed on
  the host, plus inspection of the image-owned Linux Codex release before use;
- exactly one supervised official app-server inside that container, with an
  authenticated ephemeral host-loopback transport for official native Remote;
- protected endpoint, token-source, and `/workspace` fields while unrelated
  client arguments remain literal; and
- exact reuse of the same primary container by the installed VS Code Dev
  Containers workflow from both stopped and running states.

The reopened change adds the two exact upstream discovery labels only to the
existing primary container and binds their values to the existing ownership
proof with one redacted digest. It preserves the host path supplied by VS Code
for upstream identity while continuing to mount no host checkout. A label
mismatch fails closed instead of launching a fallback container.

That correction changed five tracked Rust files with 317 insertions and 39
deletions. It added no dependency, service, protocol, listener, sidecar,
runtime, runner, verifier, store, generated corpus, or alternate environment.

## 2026-08-29 image-owned runtime correction

Codex is baked into the maintained Spacesuit image and is never downloaded or
installed during ordinary launch. The native client remains a host
prerequisite discovered from `PATH`; Spacesuit checks behavior compatibility
rather than hashing, caching, or replacing it. `launch` makes the container,
app-server, durable thread, and SSH endpoint ready, while `connect` optionally
starts that installed native CLI against the same app-server. The product
Desktop reconnect and relaunch journeys passed against Codex 0.150.1.

## Native Windows result

On native Windows 10 Pro 22H2 build 19045, Docker Engine 29.3.1, VS Code Dev
Containers 0.466.0, and its bundled Dev Containers CLI 0.88.0:

- `cargo fmt --all -- --check`: passed;
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`:
  passed;
- `cargo test --workspace --all-features`: passed, 333 tests with 11 explicit
  external or manual cells ignored;
- the source-built `spacesuit launch` created one disposable primary container
  with runtime user `developer` and workspace `/workspace`;
- after that container was stopped, the actual installed Dev Containers engine
  discovered it by the exact workspace/config labels, invoked the common start
  path, restarted it, and returned its unchanged container ID;
- two additional opens while running returned that same ID and the primary
  container count remained exactly one; and
- a copied-path mismatch failed with exit 1, left the original ID unchanged,
  and created no fallback container.

The source trace used the exact installed extension behavior and the matching
official source commit `f683c29f64a20109b4453e5149807e390ff65133`.
Focused contract tests cover exact absolute attach identity, primary-container
label binding, and mismatch rejection. Every test-owned container, volume,
state directory, project copy, and bootstrap directory was removed; no WP-006
Docker resource remains.

Full trusted specification tooling agent validation passed against immutable base
`667f5d28efd4cb914d1e265c46d2e1411c6caa63` and enforcement digest
`sha256:6d9a782c5c5e9ad13d706fa1e53b6b57b56cd5878677e42f0f5a324c408269bb`.
Repository, ownership, secret, content, history, and zero-reference scans
passed.

## Quick macOS result and budget

[Workflow run 32804521713]([historical workflow run])
tested the immutable merge commit with only the bounded Cargo commands:

- `macos-15` Apple Silicon: passed in 133 seconds;
- `macos-15-intel` Intel: passed in 381 seconds; and
- GitHub's timing API reported 0 billable milliseconds and USD 0.00 actual
  cost.

Conservative accounting rounds each cell up independently to ten total runner
minutes, USD 0.80. Cumulative conservative use under the owner's current USD
20 remaining-work cap is USD 1.67, leaving at least USD 18.33.

## 2026-08-25 reconnect correction

The WP-017 native-Windows replay exposed two narrow WP-006 defects. An abrupt
official Remote client disconnect was incorrectly escalated from one
connection to the shared tunnel, and app-server stop attempted to signal the
runtime-user process as capability-restricted root. The correction classifies
only closed/reset client WebSocket outcomes as connection-local, preserves all
other transport failures as fatal, signals the app-server as its exact runtime
user, and re-observes the exact process after bounded TERM/KILL waits so a
natural-exit race is idempotent while a changed or additional process still
fails closed.

The cached official 0.149.0 Windows/Linux Docker smoke passed initialize,
abrupt disconnect, second initialize, tunnel health, exact app-server
inspection, clean stop, and ownership-proven cleanup in 41.5 seconds. The
focused provider suite passed 48 tests with its external cells ignored; full
workspace formatting, Clippy with warnings denied, and 362 ordinary Rust tests
passed with only the declared external/manual cells ignored. Focused specification tooling
schema, trace, coverage, and interface validation passed. The correction adds
no dependency, process, service, listener, store, protocol surface, or
retained evidence artifact.

The correction was squash-merged as
`3aeefaf027c1e727f9589bbee091ed1f18fae450` through
[PR 55](https://github.com/spacesuitdev/spacesuit/pull/55).

## 2026-09-09 native connection correction

The owner's native `launch -c` hang was reproduced with official Windows CLI
0.153.4 and the existing Linux app-server 0.153.2. The native TUI expected an
enabled host-only MCP server, while only the environment's servers reported
startup. The actual environment MCP server was healthy. A bounded official
CLI inspection now identifies config-backed host names, excluding plugin
contributions only during inspection. An invocation-only table removes those
native expectations without changing saved configuration or forwarding MCP
overrides to environment start/resume/fork. Source qualification used the
official `rust-v0.153.4` TUI startup and Remote configuration code; the same
Remote override filter was also confirmed in `rust-v0.150.1`.

Native version detection and MCP inspection preserve the same explicit native
bootstrap environment as the TUI, including configuration home, application
data, and temporary directories. Detection honors PATH order and distinguishes
absence from access, spawn, nonzero exit, timeout, excessive output, and invalid
release observations. The original one-time lookup failure was not reproduced;
no claim is made that its exact cause has been established.

Changed files:

- `crates/spacesuit-cli/src/commands/foundation/native_client.rs`
- `crates/spacesuit-provider-docker/src/tunnel.rs`
- `docs/concepts/codex-boundary.md`

Validation:

- `cargo fmt --all -- --check`: passed.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`: passed.
- `cargo test --workspace --all-features`: 922 passed, 13 existing
  external/manual cells ignored.
- `cargo test -p spacesuit-cli native_client`: all eight focused tests passed,
  covering PATH ordering, probe failures, release format, literal MCP names,
  limits, and private-field exclusion.
- Full trusted specification tooling validation passed before implementation and again for
  committed source `61d0bc4dd79a533bce24b112eb5aa20b4166ad33`, with immutable
  base `5f617524ec3a1144aece9bc2c5a40345e1b59784`, anchor generation 1,
  enforcement root
  `sha256:37473fc43e7c4281601bb5f6c94c2a95a550413d70d8e1eb9277c01df5526394`,
  and final validator exit 0 in 284263 ms.
- The source-built `spacesuit launch -c`, using the invoking owner's native
  terminal environment, reached the official prompt. `/mcp` reported 139
  connected environment tools, and one short diagnostic model exchange
  completed without tools or workspace edits.
- `packaging/windows/package.ps1 -OutputDirectory
  target/wp006-native-connect-package-61d0bc4`: passed. All four manifest
  artifact hashes, the source revision, and archive hash were independently
  verified. The packaged `spacesuit launch -c -- resume <owned-thread>`
  restored the same saved exchange, reached the prompt, retained 139 connected
  MCP tools, and exited 0 with the same thread ID. The primary container,
  start time, and single app-server process remained unchanged.
- An empty diagnostic session had no resumable rollout and failed resume;
  the passing reconnect verdict uses the real saved diagnostic thread.

The correction was squash-merged through
[PR 83](https://github.com/spacesuitdev/spacesuit/pull/83) as
`370955eaf2c6c6d9f468443c2d50677c6fe9e867`. Its tree matches the verified
package source. The native executable was installed with SHA-256
`cfdc37da774f7702d0b017f8062cade3cec80d578eec2cf16062fda71d9fb4df`; the
prior executable is retained as an ownership-verified backup. Archive SHA-256
is `4c26f226bfbaf52ede5616dc459e777680234bafb32eb93cc25fe976af1cb1a4`.

All task-owned native clients and temporary proxy processes exited. The exact
completed diagnostic conversation was archived through the official app-server;
its ordinary Codex history is not package evidence. No additional Docker
resource, fixture tree, auth snapshot, SSH key, diagnostic instrumentation,
raw-frame file, or configuration copy is retained. The owner's original
stalled client was preserved and must be exited before retrying from that
terminal. This correction does not extend the qualified native/platform or
client/runtime matrix and does not repeat deferred physical-macOS qualification.

## Retained-container reconnect correction (2026-09-21)

The image-package and managed-update paths now inspect the active Codex package
directly. Reconnect no longer enumerates changes throughout the container. A
retained development container had 18,277,723 bytes of change-list output,
exceeding the native capture limit despite having no changes under the managed
runtime directory. That unrelated workspace growth caused a backend failure.

The direct runtime test accepts the original package and two independently
updated releases, and rejects inconsistent reported package metadata. The
existing managed update path retains verified acquisition and quiescent atomic
activation. Documentation now describes updates independently of image rebuilds.

Validation of the correction in `af58562a560e7606dcff0dde1135a15690c5588f`:

- `cargo fmt --all -- --check`: passed.
- `cargo clippy --workspace --all-targets --all-features --locked -j 2 -- -D warnings`:
  passed.
- `cargo test --workspace --all-features --locked -j 2 --quiet`: passed; existing
  opt-in tests remain ignored by this command.
- `cargo build --locked --release -p spacesuit-cli --bins -j 2`: passed for the
  corrected working source before that commit.
- The locally built Controller became healthy and observed the retained
  environment. Source-built `spacesuit launch --format json` returned ready;
  managed SSH returned the Codex version and a working directory. The existing
  container identity and start time stayed unchanged. An initial SSH probe with
  a ten-second deadline timed out; the subsequent probes passed.

This evidence does not prove physical Mac recovery, a Desktop agent turn, or
resolution of the separate Controller/native generation disagreement. The
normal installed Windows executable still needs replacement: packaging was
blocked because a managed SSH connection held the source-built executable open.

## Managed Remote resume correction (2026-09-23)

Implementation: `e4bb9a609046010f48e31156b0006b65c08af2eb`, based on
`baa6242248535768eec9fb6e90a3d3fe6185c06e`. The production change removes one
unconditionally injected permission argument from the native Remote invocation.
Official Codex 0.155.1's `tui/src/app/startup.rs` and
`tui/src/app/config_persistence.rs` reject such overrides on remote resume and
fork; interactive `/resume` checks the same retained client options. No
permission policy, argument parser, transport, or persistent state was added.

On native Windows with Docker Desktop, the official native client 0.155.1
(release archive and executable SHA-256 verified against upstream assets) used
the existing local development image's Codex 0.153.2. Before the correction,
`/new` followed by `/resume <existing-task>` reproduced the exact reported
permission-override error. Through the corrected public
`spacesuit --project <fixture> --connect -- ...` path:

- Explicit `resume <task> --no-alt-screen` restored the saved task and history.
- `/new` followed by interactive `/resume <task>` restored the same task.
- A new task ran a 90-second shell command; `/quit` detached while it ran.
  Managed explicit resume rejoined the active task and visibly delivered
  `MANAGED-RESUME-PASS`. Start and finish files each contained exactly one line.
- A subsequent prompt on that task visibly delivered `MANAGED-FOLLOWUP-PASS`;
  its marker also contained one line. Both turns recorded the same saved
  `workspace-write` sandbox and `never` approval policy.
- Managed `fork <task> --no-alt-screen` opened a distinct task with the saved
  history; all three marker counts stayed one. Container ID/start time and
  app-server PID 332 stayed unchanged throughout.

`cargo fmt --all -- --check`, warnings-denied workspace Clippy, and
`cargo test --offline --locked --workspace --all-features -j2` passed: 1,028
passed, zero failed, 19 opt-in ignored. The live replay was performed separately.
Trusted preimplementation validation passed at
`24e9478c30ae58dd992972dfce23124ce2c06849`; final validation is recorded with
the pull request. This Windows replay does not claim the physical Mac cell or
a same-release native/server pair. The official client displayed its older
server warning and recovered-connection notice during the initial new task;
the restored task completed once without Spacesuit rerunning it.

Public `spacesuit remove --project <fixture> --yes --format json` returned
`remainingResources: []`; the exact test container, network, volumes and SSH
declaration were independently absent. The unrelated project and installation services stayed
running. Automatic approval review rejected temporary local fixture/client-file
and generated-key cleanup as `blocked by policy`; those ignored local files
remain, and deletion was not retried through another mechanism. No credentials
or raw protocol traffic are committed.

## Complete-package updater and retained-runtime correction (2026-09-24)

Checkpoint E exposed an updater that still accepted only the old 11-member
Codex archive, although the maintained image already accepted the complete
54-member package. WP-006 T008 updates that existing inventory, helper modes
and inactive-package cleanup. Proven rejection before publication retains the
valid runtime; unknown outcomes remain visible. An older interrupted attempt
is settled only by the matching full intent, unchanged/quiescent runtime and
a subsequent exact owned-container stop receipt. No journal is reset.

Implementation is `9e793ac59da263b7b6fc530d48d05782d72e38f5`, based on merged
`a5cbd96dc4f146464f08e03ae03738491e11823f`. Only the existing provider and native
runtime Rust files change; there is no new component, dependency or interface.
Trusted preimplementation validation passed at
`a4df8f665439b6e55161a6d1f74ede28390392ab` against that base.

- `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets --all-features -- -D warnings` and
  `cargo test --workspace --all-features` pass on Windows: 1,035 tests, zero
  failures and 19 existing opt-in ignores.
- Linux `cargo test --locked --release -j 2 --package spacesuit-provider-docker`
  passes 195 tests with zero failures and 14 existing opt-in ignores.
  `cargo build --locked --release -j 2 --package spacesuit-provider-docker
  --bin spacesuit-runtime-controller` and the native Windows
  `cargo build --release -p spacesuit-cli --bin spacesuit` pass.
- The exact updater shell script passes 13 disposable-container cases under
  dropped capabilities and no-new-privileges: core and core-plus-voice layouts,
  read-only inactive-target replacement, extra/missing/duplicate members,
  symlink/hardlink/FIFO members, wrong digest/metadata/reported version, and
  publication failure. Rejections retain the old active package; temporary
  archives/stages are removed. Every script-test container was removed.
- Public `spacesuit launch --format json`, using native candidate `c2b4f1892722`,
  updates the existing Windows/Docker Desktop fixture from Codex 0.153.2 to
  official 0.156.1 without replacing its container. Package SHA-256 is
  `8b711520beddf385467b8da4d2c93736637c6ba1e46811cf0d8606b7c490b6f6`.
  The workspace marker and native conversation remain; the prior active-turn
  marker still has exactly one line. Codex and the voice helper are mode 555,
  notices are mode 444, and no updater archive or stage remains.
- `spacesuit recover inspect --format json` reports `actions: []` after that
  retry. A normal Stop before the update had succeeded: the earlier lock
  observation was transient and is not a permanently wedged environment.
- Terminating only the disposable environment's owned app-server let the
  Controller recover process 6 as process 7. A normal configuration change
  then launched process 8 on the same compute and returned Ready, proving the
  native refresh uses the observed owned process rather than a stale record.

The subsequent Stop exposed a second current-version defect: official Codex
0.156.1 makes the managed socket an alias. Executable, UID, PID lifetime and
reciprocal socket-inode checks all passed, but the kernel reports the resolved
path, so the final text comparison rejected the correct peer. The correction
resolves the managed alias and verifies it again around the same kernel
snapshot; all process and peer checks remain. The exact corrected observation
script passes against the live official proxy. After installing the corrected
local Controller, public `spacesuit stop --project release-checkpoint-live
--format json` succeeds. Candidate `9e793ac59da2` then relaunches that same
container with Codex 0.156.1, Ready Radio/Controller and `actions: []` from
recovery inspection. The installed owner workspace and connection were preserved.

Local Controller image SHA-256 is
`d304beb8d2902d27c921635ff7452b5e84270e683fdda4f45f6fae89ddc1ca3d`;
the candidate Windows executable is
`d7b9b2c05fc3c2e734ad61d1ad8e395dd83572ccdd7b6f7723b52444da439e43`.
The disposable Linux build container was removed. The Controller remains
installed; the normal Windows command is still the separately tracked
checkpoint-I installation task. Final committed-source validation is recorded
with the pull request; one hosted two-architecture Mac Cargo run follows merge.

The fixture remains intentionally retained for checkpoint E's file-recovery
test. Physical Mac, final installation/distribution and checkpoint E itself
are not accepted by these updater observations.

## Live-process updater protection (2026-09-24)

Checkpoint G exposed a real update defect: with all capabilities dropped, root
cannot read a developer-owned process's `/proc/<pid>/exe`. The old guard
suppressed those failures and could remove the package used by a running Codex.
The corrected guard reads the existing process table and treats live Codex and
native helper names only as a conservative update veto. Exited zombies do not
block; failed observations are errors. The same guard runs immediately before
publication. The provider preserves its busy result as an ordinary deferral.
Ownership checks and the accepted container security policy are unchanged.

Implementation: `71e4199119b73a8d4ebaadefa8139b0591130afc`, based on merged
`3aac7abbdd18e3041fc28df26cb57cf1e06ee94b`, reviewed in
[PR 143](https://github.com/spacesuitdev/spacesuit/pull/143). One existing provider
Rust file and its adjacent tests change; no new dependency, service, store or
public interface is introduced.

- Trusted preimplementation validation passed at
  `1a989deeb46b7c596e1f5c750d6e3773b3f85bfe`: exit 0 in 398,429 ms with the
  unchanged enforcement root. The exact final review validation receipt is
  recorded with PR 143.
- `cargo fmt --all -- --check`,
  `cargo test --workspace --all-targets --all-features --locked --offline -j 2 --quiet`,
  and `cargo clippy --workspace --all-targets --all-features --locked --offline -j 2 -- -D warnings`
  pass on Windows: 1,026 tests, zero failures and 19 existing opt-in ignores.
  The focused busy-result regression failed before the result-handling fix
  and passed afterwards; the final provider suite passes 187 tests with one ignore.
- [Hosted Mac run 36098113968]([historical workflow run])
  checks out that exact implementation and passes formatting, strict Clippy
  and 1,129 tests on each architecture, with zero failures and 19 existing
  opt-in ignores per job. This is not a physical Mac runtime claim.
- The actual updater scripts run in a disposable Linux container with dropped
  capabilities, no-new-privileges and the accepted development seccomp profile.
  A developer-owned Codex reproduces the old false-idle result; the corrected
  guard detects it as both root and developer. Initial activity rejects before
  reading the archive. A process started after preparation begins causes the
  final guard to defer in 19.33 seconds, preserving the old package and removing
  the temporary stage/archive. After stopping Codex, the same official package
  installs in 21.38 seconds and its app-server starts. Both probe containers
  and the temporary official archive were removed.
- `cargo build --release --locked --offline -j 2 -p spacesuit-cli --bin spacesuit`
  passes. The native executable SHA-256 is
  `450858ccba734764f7253c178c2c05d68446b74d593c06872d1ec334134ac271`.
  With auto-update disabled, public `spacesuit launch --project <fixture>
  --format json` reuses the retained container and starts Codex 0.153.2.
  `spacesuit codex --project <fixture> update` then returns exit 0 and
  `disposition: deferred` in 13.14 seconds. The package link, helper digest,
  running server and workspace marker remain unchanged. An immediate earlier
  attempt encountered the transient environment-state lock; the ordinary retry
  above succeeded without changing state or a journal.
- Public Stop succeeds in 9.66 seconds. Restoring the fixture's auto-update
  setting and launching again updates to official Codex 0.157.0 in 87.39
  seconds, with the same container ID and workspace marker. Its verified
  package SHA-256 is
  `042f851ea3fc1083c45157520520944fc790632b53ebc580fc98eaca55862a25`.
  No updater archive or stage remains. Public `spacesuit codex --project
  <fixture> --prompt <synthetic-file-read> --format json --timeout-seconds 180
  -- --skip-git-repo-check` completes in 20.54 seconds: the shell command exits
  0, returns the retained marker and produces the matching final answer.
- Public `spacesuit remove --project <fixture> --yes --format json` succeeds
  in 14.37 seconds with `remainingResources: []`. The exact container, network,
  native active record, Hub environment/attachments, Controller environment/
  profile and owned SSH alias are independently absent. Shared installation
  services and owner workloads are preserved. Automatic approval review
  rejected deletion of the remaining ignored local fixture files as
  `blocked by policy`; those small files remain and were not committed.

This closes the updater defect found during G. Normal Windows installation
remains checkpoint I; this evidence does not claim final release publication,
new physical-platform coverage or a fresh full Linux Cargo run.

## Deliberately deferred

- Authentication projection and an online model turn remain WP-008/WP-010.
- Headless execution and machine output remain WP-007.
- Desktop production SSH integration and full native platform qualification
  remain WP-014/WP-015; accepted WP-001 feasibility is not restated as
  production evidence here.
- Network enforcement, Radio, Slack, packaging, broad performance work, and
  release qualification remain in their named later packages.
