# WP-016 result: operations, recovery, and cleanup

## 2026-09-23 Automatic registration retirement

Against merged base `e12eb127140a4e00cdb258c355921c5add42ff20`, native activation,
SSH reconnect and the existing optional Fresh/Delete worker retire owned native
registrations after proven external container deletion. Two filtered Docker
presence queries check the recorded immutable ID and name on the selected
recorded target. Stop, rename, same-name replacement, unavailable Docker and a
different target preserve registrations. No new process or dependency is added.

The existing operation record now distinguishes a created setup connection,
an added workspace and a reused declaration, bound to its native configuration
directory. Cleanup preserves manual/legacy declarations and other projects.
Retirement clears only this creation metadata; resource/lifecycle facts, retained
volumes, repository data and history remain available for normal recovery/removal.

Validation in this checkout:

- Trusted pre-implementation validation passed at
  `2bf3d3594c17a40ebaf76b8b2e8b4235f50d5411` against the base above.
- `cargo fmt --all -- --check`: passed.
- `cargo clippy --offline --locked --workspace --all-targets --all-features -j2 -- -D warnings`: passed.
- `cargo test --offline --locked --workspace --all-features -j2`: 1,028 passed,
  zero failed; 19 opt-in tests ignored.
- `cargo test --offline --locked -p spacesuit-cli native_removal_retires_registrations -- --ignored --nocapture`:
  passed on Windows/Docker Desktop in 82.41 seconds. The explicitly supplied
  disposable local-image project uses retained workspace and Codex volumes.
  Full removal after stop/component removal passes. After external deletion,
  changing Docker context preserves registrations; actual native OpenSSH then
  retires them through the generated ProxyCommand without a remove command,
  even with an unavailable project root and a different current Codex home.
  Both retained volumes and the operation record survive. A later manual setup
  declaration with the same alias survives subsequent full removal.
- Focused tests prove creation/reuse/legacy distinctions, preservation of other
  projects, metadata retention across launch and retirement without resource
  mutation, stopped/renamed/replaced containers, failed/malformed observations
  and target mismatch. Existing concurrency, retry and unsafe-file tests pass.
- No fixture containers, volumes or networks remain. The native Desktop config
  and the unrelated project's SSH registration stayed byte-identical across the live checks.
  The fixture never imports a project into Desktop or sends a model request.

Saved Desktop app entries remain an upstream gap: the installed importer is
additive and exposes no supported external forget operation. Native cleanup is
implemented; automatic deletion of the app's saved connection/project is not
claimed. The owner resolved the prior orphaned pin by deleting its saved
connection in Desktop. Committed validation and hosted Mac checks are recorded
with the pull request; they do not substitute for physical runtime evidence.

## 2026-09-23 Desktop registration cleanup

Against merged base `060dc4cc446d85fcbf9ee9b8e7aa54aa1c8abb48`, full removal
now retires the selected generated SSH alias and Desktop setup declaration
before discarding its cleanup record. It checks the saved project, environment,
session and Host entry, serializes configuration updates, and preserves other
aliases and reusable keys. Full removal also uses the existing cleanup
observation when the primary container has already been deleted externally.

Validation in this checkout:

- Full trusted pre-implementation validation passed at
  `5d264d5bb17678213c0de07d0501d5ccc16cc19f` against the base above.
- `cargo fmt --all -- --check`: passed.
- `cargo clippy --offline --locked --workspace --all-targets --all-features -j2 -- -D warnings`: passed.
- `cargo test --offline --locked --workspace --all-features -j2`: 1,025 passed,
  zero failed; 19 opt-in tests ignored.
- `cargo test --offline --locked -p spacesuit-cli native_removal_retires_registrations -- --ignored --nocapture`:
  passed on Windows/Docker Desktop with one explicitly supplied disposable
  local-image project and CLI executable. The three sequential cases cover
  full removal after stop, after explicit component removal, and after external
  primary-container deletion. Stop and dry run retain the exact registration
  bytes; component removal retains them until a subsequent full removal.
  Component selection explicitly includes the workspace and Codex scopes
  contained in the primary. All cases end without their alias, setup connection
  or lifecycle record. The fixture uses generated Compose configuration and
  synthetic owned registrations, with temporary Desktop configuration and no
  Desktop import or model call.
- Focused tests cover repeated/interrupted helper cleanup, default/named
  isolation, concurrent configuration updates, mismatched selectors/Host entries
  and malformed/unsupported/unsafe input. A Unix-only test covers linked files
  and directories; hosted Mac execution is recorded with the pull request.
- No fixture containers, volumes or networks remain. The existing native
  Desktop configuration and unrelated SSH registration remain byte-identical
  across the live regression.

Desktop's importer keeps previously imported connections/projects and has no
supported deletion through this setup file. The removal diagnostic and recovery
guide explain manual app cleanup. The supported app unpin operation still
refuses a task whose host no longer exists; that upstream limitation is not
reported as fixed. Final committed validation and cross-platform checks are
recorded with the pull request.

## 2026-09-22 Issue 113 reconnect correction

The replay against merged base `f02edf21f63bb6e32d13c7dc30347893463c10d4`
found that Codex's runtime `plugins` and `marketplaces` additions changed the
projected configuration hash without changing any authored setting. Every later
command therefore restarted the healthy strong-network controller. Reuse now
checks that file's path, regular-file shape, owner and permissions while allowing
runtime content changes. Other targets and every removal preimage remain exact.

A genuine authored-setting change exposed a second failure: the native host
withheld prior network proof on a changed configuration digest, and retained
network matching compared its creation intent with the new launch intent.
Refresh now supplies the same target/session's proof and retains the proven
network creation labels. Current graph checks, policy compilation and fresh
admission remain mandatory. Native controller 1.9 replaces the old resident
comparison code through the existing launch path. No public schema, dependency,
parser, process or store was added.

Validation in the amended checkout:

- `cargo fmt --all -- --check`: passed.
- `cargo clippy --offline --locked --workspace --all-targets --all-features -j2 -- -D warnings`: passed.
- `cargo test --offline --locked --workspace --all-features -j2`: 1,020 passed,
  zero failed; 18 existing opt-in tests ignored. The earlier all-targets run
  also passed. The retained-network regression changes both container and
  network launch intent, while crossed ownership, peers, changed image,
  running compute and privilege changes remain rejected.
- Linux provider all-targets/all-features tests: 194 passed, zero failed;
  14 opt-in tests ignored. Warnings-denied provider Clippy passed.
- Public native default-deny launch reached complete client readiness. After
  a runtime config edit, two public execs retained the exact container ID,
  start time, controller PID and app-server generation. An active command
  produced exactly one start and completion across those reconnects.
- Changing the authored approval setting from `never` to `on-request` then
  reached ready and applied the new setting, preserving the same container
  and environment generation while advancing the app-server from 8 to 9.
  After fresh admission, the declared registry returned HTTP 200 and an
  undeclared IP remained denied.
- The existing native failed-start test now exposes the first typed error.
  One overlapping test launch correctly encountered the environment-set lock;
  serial replay passed. Its added real-filesystem checks accept runtime config
  edits and reject unsafe mode, symlink substitution and removal of modified
  config. Fault admission, retry, retained workspace/history, crossed ownership,
  second failure, stop and removal passed, with `remainingResources: []`.

Full trusted pre-implementation validation passed against the base above.
Final committed validation is recorded with the pull request. Physical Mac
replay remains separate; this Windows evidence does not claim an OrbStack run.

Result: corrected implementation and direct validation pass in the current
worktree; branch integration remains pending

The reopened WP-016 correction is squash-merged as
`5e39275a2242592f9dd046bbb95e9ef26f614bf2` through
[PR 47](https://github.com/spacesuitdev/spacesuit/pull/47).

## Corrected usable-project operations

- Native `list`, `stop`, `sync`, `auth status`, and `auth refresh` commands are
  registered and use the existing typed state, journal, Docker-provider, and
  projection-materialization paths.
- Commands never accept or prompt for token text. Authentication refresh uses
  only the source selected by `spacesuit.yaml`; status inspects metadata only.
- `sync` refreshes only eligible generated projections. Copied inputs, live
  mounts, Git contexts, instructions, skills, credentials, and runtime
  environment publication are not reread or replaced by that operation.
- One bounded digest-addressed Docker operation record retains the exact
  accepted configuration digest, plan fingerprint, target, and immutable
  ownership data needed by later operations. Replaced records are removed.
- No process, daemon, service, database, parallel state tree, provider proxy,
  third-party dependency, evidence runner, or non-Rust runtime was added.

The 2026-08-26 audit found that the advertised host-controller update command
always returned an error and its 537-line core abstraction had no production
executor. Both were removed. Native package update and rollback remain in the
existing transactional `spacesuit-setup install` path, whose update,
interruption recovery, rollback, ownership, and foreign-file preservation
tests pass. Launch and connect perform no release lookup or installation.

The same audit removed unimplemented `checkpoint`, `follow`, `wait`, `cancel`,
and Kubernetes controller command promises. Foreground headless execution and
Radio's independent queued-job controls remain; no daemon, asynchronous run
registry, checkpoint store, Kubernetes controller, or second updater was
added.

Reset, recreate, garbage-collection apply, and local workspace export are now
wired to the existing ownership-checked Docker provider paths rather than
returning provider-unavailable errors. Export streams to a create-new local tar
archive, rechecks workspace ownership immediately before copying, and returns
the archive digest without loading the workspace into memory.

## Native Windows 10 x64 result

The following passed from the native Windows host:

- `cargo fmt --all -- --check`;
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`;
- `cargo test --workspace --all-features`;
- global and project listing without starting a backend;
- exact stop and restart of the real project environment with the environment
  identity and durable workspace retained;
- idempotent generated projection sync, followed by a changed configured
  source value and exact atomic refresh;
- byte-identical preservation of copied content, root/project instructions,
  and an injected skill across sync;
- project and environment authentication status without source-byte reads;
- available authentication refresh with atomic publication and no value in
  output, arguments, or prompts;
- unavailable authentication refresh retaining the prior in-environment
  target byte-for-byte; and
- fail-closed missing-environment, stopped-sync, and stopped-authentication
  checks.

After repeated start, sync, and authentication refresh, the host retained one
current immutable operation record and one shared lock. Disposable records and
obsolete per-record locks created while developing the bounded store were
removed; they contained no user content and are not recoverable.

The 2026-08-26 lifecycle audit also corrected destructive-scope translation.
An unchanged preview selecting `compute`, `workspace`, `codex-session`,
`credentials`, and `controller-journal` now passes only its three selected
Docker-resource scopes to the Docker provider; absent host-owned scopes no
longer cause a false unsupported error. A real native-Windows start, stop,
preview, and apply journey removed the exact primary container and two durable
volumes, and exact inspection found no retained test resource. A genuinely
selected non-Docker resource still fails before provider mutation.

A second native-Windows disposable journey proved stop, recreate with the same
environment identity, durable workspace preservation, compute-only garbage
collection, relaunch, and final ownership-authorized removal with no retained
container, volume, network, or controller record. A third journey exported a
5,452,288-byte workspace archive whose returned SHA-256 matched the local file,
rejected an existing destination without overwrite, and left no disposable
resource after cleanup.

The final simplicity audit corrected `doctor` selection without adding another
state path. With the default project configuration, `doctor inspect` now uses
the same accepted-configuration digest matching as lifecycle operations, even
when older environment records exist. Explicit project/environment selectors
remain available. Diagnostic preview uses that same selection and includes the
matching environment, ownership receipts, and bounded log summary without
creating its destination. A live read-only Windows run selected
`env-cf9d5ab60947ae8f89d44d80`, reported its compatible backend and image, kept
the unrecorded native-client/Codex pair honestly `unverified`, and left the
running environment unchanged.

## Bounded macOS result

[Quick macOS run 32834812690]([historical workflow run])
passed the same formatting, strict lint, and full workspace tests on macOS 15
Apple Silicon and Intel. The packaging precheck was disabled. GitHub reported
zero billable macOS minutes for this run.

## Repository checks

The corrected worktree passes:

- `cargo fmt --all -- --check`;
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`;
- `cargo test --workspace --all-features`;
- focused specification tooling schema, trace, coverage, and interface validation; and
- JSON parsing for the synchronized configuration-policy and host-control
  schemas.

The staged credential-pattern, unfinished-code, diff-integrity, workspace
content/path, Git ref/message, and complete reachable/unreachable Git-object
scans passed. The ignored canonical `spec/` tree was not staged or committed.

## Issue 113 failed network admission recovery (2026-09-21)

Base: `7a667670eba895d59cfda64c7dd82b7896541595`. Canonical amendment
`886d3fbe381b07c0591aeb0831f8fbc4baf98fa0` passed full trusted validation before
implementation (anchor 1, unchanged enforcement root, exit 0).

The provider now returns its proven resources when subsequent network setup
fails. Native launch saves a failed environment using the existing operation
record, including retained projection and registration metadata. Admission
opening records the same partial outcome. Recovery inspection keeps partial
terminals visible; an exact successful retry or stop settles only the matching
known network attempt. Failed-environment stop/removal uses existing ownership
checks and completes recorded storage-transfer retirement before cleanup.
No public schema, command, service, dependency or store was added.

Validation:

- `cargo fmt --all -- --check`: passed.
- `cargo clippy --workspace --all-targets --all-features --locked -j 2 -- -D warnings`: passed.
- `cargo test --workspace --all-features --locked -j 2`: 1,016 passed, zero failed,
  17 opt-in tests ignored.
- `cargo test -p spacesuit-cli --all-features --locked -j 2 native_failed_network_start_can_retry_stop_and_remove -- --ignored --exact commands::runtime::tests::native_failed_network_start_can_retry_stop_and_remove --nocapture`:
  passed in 78.02 seconds on native Windows / Docker Desktop. Explicit
  `SPACESUIT_WP016_RECOVERY_PROJECT`, `SPACESUIT_WP016_RECOVERY_FAULT_IMAGE`,
  and `SPACESUIT_WP016_RECOVERY_GOOD_IMAGE` selected one disposable initialized
  project and local images. The good image was
  `sha256:3553e3305334b178251eb7f3347704b213583d7d718cca83a72b2c49a0245c97`;
  the fault derivative disabled `ip` to fail network inspection after creation.
  The test proved a visible failed record, visible non-applicable partial
  recovery action, crossed ownership rejection, successful retry with exact
  workspace and Codex-home sentinel bytes, cleared known recovery actions,
  public stop, a second failed replacement, and complete public removal.
- Exact fixture-owner queries returned no remaining container, volume or network.
  Live unrelated-project, Controller and Hub IDs/start times were unchanged.

The isolated test uses a synthetic authentication file and makes no model call
or Desktop registration. Installed-executable qualification is consolidated
with the remaining Workspace policy fix. Physical Mac replay remains unproven
here and must use the final build.

## Desktop saved-entry cleanup follow-up (2026-09-25)

The owner found seven imported test connections still saved in Codex Desktop
26.917.6896.0 after the test containers, generated SSH aliases and setup
declarations were removed. The owner clarified that Delete was disabled while
another deletion was ongoing. The owner turned the connections off and then
deleted all seven. Disabling a connection alone does not delete its entry.

Read-only native inspection found only the active user environment's SSH alias
and setup declaration. The seven saved test entries had auto-connect disabled,
and no test SSH or Spacesuit process was running. The user environment's
existing SSH connection remained active. The diagnostic commands modified no
configuration or private Desktop state.

The existing cleanup implementation removes owned source registrations. The
installed Desktop setup importer is additive and provides no supported
external saved-entry removal operation. These are separate outcomes: native
registration retirement passes, but automatic cleanup of imported Desktop
connections remains unsupported. After the owner's manual Delete, read-only
verification found zero saved test connections, zero enabled test connections,
and the original user connection still saved and active. Its container identity
and start time were unchanged. The immediate test-connection cleanup is complete.

The cleanup guide now states the complete manual sequence. Future live tests
that import a Desktop entry must verify that entry's removal separately or
report it as pending. This documentation correction adds no runtime behavior
and does not claim automatic removal of saved Desktop entries.

### Desktop cleanup known issue and owner deferral (2026-09-25)

The owner accepted automatic saved Desktop connection/project cleanup as a
known issue with a manual workaround until a suitable programmatic operation
is available. It no longer blocks the current release. Automatic registration
and the delivered T015/T016 cleanup of owned native declarations remain in
scope. The seven manually removed test connections and their vanished sidebar
projects prove the workaround, not automatic cleanup.

Read-only investigation of the updated installed Desktop 26.924.20706, build
11431, found internal saved-connection and saved-project Delete handlers, but
no corresponding external operation in its CLI arguments, deep-link routes or
native app-tools channel. A valid `tools/list` request with
`threadStartKind: "all"` to the existing app-tools pipe returned 51 operations;
none deletes saved SSH connections or project registrations. Its configuration
importer still adds/updates declarations without pruning removed entries.
The handlers use Desktop's own window bridge. No app state, registrations,
installed app code or production Spacesuit code was changed by this audit.

The earlier isolated importer probe also showed retention: three add/remove
declaration cycles left 1, 2 and 3 saved connections/projects in a fixture store.
That in-memory probe created no real connections or projects. These results
identify the limitation in the inspected builds, not proof that every future
Desktop integration is impossible.

The [cleanup guide](../../../../docs/operations/cleanup.md#codex-desktop-connections)
documents the workaround: complete native declaration cleanup, delete the stale
SSH connection in Desktop, wait for deletion to finish, and remove any obsolete
project that remains. Preserve active environments and manually managed entries.
Turning a connection off alone does not delete it.

Resume the deferred work when a suitable programmatic operation exists. Prove
exact owned-entry removal and repeated create/remove cycles with Desktop open
and closed/reopened, including externally deleted containers, while preserving
unrelated entries. The owner excludes Desktop modifications, private-state
edits, UI automation and Computer Use/accessibility requirements.

This is a documentation/acceptance amendment based on checkout
`b277879866409b92be7b22b9bad908d30b5d9a23`, including the local amendments from
this investigation. It adds no runtime behavior or new release acceptance.

Validation: `python -B spec-tools/specs/tools/validate_schema.py --repo-root .`,
`python -B spec-tools/specs/tools/validate_traces.py --repo-root .`,
`python -B spec-tools/specs/tools/check_coverage.py --repo-root .` and
`git diff --check` pass. An inline `python -I -B -` static check passes the
public manifest schema, all 51 declared paths and punctuation, and 218 local
links including 15 anchors across public pages and changed Markdown. The
existing content fingerprint is refreshed using its declared algorithm.
Final committed specification validation is recorded with the pull request;
no runtime retest or automatic Desktop cleanup pass is claimed.


## 2026-11-19 live account following on a read-only mount

At WP-016 revision `864495838f70c88e179b8e094db19dec4a4dfc5d`,
the trusted specification tooling bootstrap passed against `51ebc30252798330f9854dff70ac165ea03997ef`. The local build at
`23623135c0d705e352bda4a4a11d7430db5a4585` also included the WP-011 SSH fix.
`cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
and `cargo test --locked --workspace --all-features` passed locally with 1,707 tests passed and 32 ignored.

A disposable Docker project selected an explicit synthetic host file using the
default access. `docker inspect` reported a read-only mount and an in-container
write was refused. The official Codex 0.169.0 app-server sent a real model
request to a loopback-only fixture using the first disposable account.
While that turn was held open, a host-side in-place write selected a second
login and workspace. The mounted file changed first. The process kept serving
the original account while busy and the turn finished. After it became idle,
the official `accountSession/list` returned the second login and workspace
automatically, 37 seconds after release in this run. No owner refresh was issued.

Atomic file replacement is a separate failed acceptance case on this Mac.
Repeated `os.replace` operations against disposable files under both a
temporary source directory and the Mac home directory left an existing
single-file OrbStack bind attached to an unlinked file. The mounted pathname
could become unavailable while a fresh read-only bind saw the new source.
Docker restarting the same disposable container rebound the current file.
T018 remains open for this failure. No user accounts were switched.

### 2026-11-20 Codex-only activation

The owner clarified that activation must consume the file visible inside the
environment. Detection runs in the existing Runtime Controller. SSH and
unrelated workloads must survive the change.

Using the same read-only Docker fixture and installed local build, the next
real Codex model request reached the loopback test endpoint with the second
synthetic login and workspace. A subsequent host write selected a different
workspace under that same login. One authenticated SSH connection stayed open
throughout. Docker reported the same container ID, the open shell returned
the same PID, and the Codex app-server had a new PID. After activation, the
next model request used the third selection. The periodic check took about
seven minutes in this four-environment run. Immediate handover between two
requests is unproven. The disposable environment, companion, registration
and synthetic source were removed after verification.

In the two requested running projects, the two selection fields in the
mounted file and the active session returned by official `accountSession/list`
matched the current Mac selection. Only equality was reported. Both older
mounts were still writable. Fresh SSH connections ran plain `docker ps` and
`docker info` against the selected host daemon in both projects.

The scoped files are the [auth guide](../../../../docs/guides/auth-and-git.md),
[CLI reference](../../../../docs/reference/cli.md), [WP-016 specification](../../../work-packages/016-operations-recovery-update-cleanup/spec.md),
[acceptance case](../../../modules/host-control/testcases/acceptance/TC-ACC-HOST-CONTROL-001.md)
and this result. `cargo fmt --all --check`,
`cargo test --locked -p spacesuit-core --lib live_auth_is_read_only`,
`cargo test --locked -p spacesuit-runtime --lib only_complete_and_unambiguous`
and `git diff --check` passed. This run exercised Docker on macOS. Atomic
replacement of a pinned single-file bind remains the separate limitation above.

### 2026-11-20 automatic activation during unrelated Controller requests

WP-016 revision `663fdfa3c616dbed865c65b092a18273073b0cf1` gives the
existing survey worker a separate deadline for live authentication. The local
installation at `b005487f7f83e47e211f6dcdd2ecf8b2fba9594d` included that
change and WP-011's Docker-over-SSH fix. Installing the Controller preserved
both requested projects' container IDs and serving Codex PIDs.

Four environments were registered. A disposable project mounted a synthetic
auth file read-only. A real Codex 0.169.0 turn reached a loopback model
endpoint using the first login and workspace. An in-place host write changed
both selections while the turn was open. After 52 seconds the mounted file
showed the new selection, the turn was still active, and the original server
was still serving the first selection. The turn completed normally. The
official `accountSession/list` showed the new selection 41 seconds after the
turn was released. The same chat resumed over SSH and the model endpoint
received the new login and workspace on its next request. The original SSH
shell and container kept their identities throughout. The Codex server PID
changed across the activation. A subsequent credential rotation under
the same selection kept that PID across a further 55 seconds. All 101
concurrent `spacesuit project list` requests succeeded. No manual refresh
was issued. The 41 seconds is an observation from this run.

The scoped code changes are in [the runtime controller](../../../../crates/spacesuit-runtime/src/runtime_control.rs),
[its scheduling loop](../../../../crates/spacesuit-runtime/src/bin/runtime_controller/server.rs)
and [its regression test](../../../../crates/spacesuit-runtime/src/bin/runtime_controller/tests.rs).
`cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`,
`cargo test --locked --workspace --all-features` and `git diff --check` passed.
The Rust suite passed 1,708 tests with 32 ignored. Trusted specification tooling passed
against the implementation revision above. Both running projects served the
Mac's current account and workspace, and `docker ps` and `docker info` worked
in fresh ordinary SSH sessions. The account-switch experiment used disposable
credentials on Docker on macOS. The environment, loopback companion, project
registration and private synthetic source were removed after the run.

### 2026-11-20 replacement on Linux storage and Kubernetes

At checkout `bad7c5eb3c18dc6a445330124ff6cd65628e8a3a`, two disposable
tests exercised the same host-file replacement recorded above using Linux
storage throughout. Each started with `auth.json` containing `one`. The
writer created a sibling containing `two` and ran `mv` to replace
`auth.json`. The consumer held both a read-only file mount and a read-only
mount of the directory containing only the selected file.

- Docker Engine 29.8.2 on Linux. The writer used a Docker-managed volume.
  `docker exec` ran `cat /file-view` and `cat /directory-view/auth.json`
  before and after replacement. Both returned `one` initially. Afterwards
  the file mount returned `one` and the directory lookup returned `two`.
  `touch /directory-view/write-check` failed and the reader PID stayed the same.
- Local Kubernetes v1.36.5. A writer and consumer shared an `emptyDir` in
  one Pod. The consumer mounted the selected file and the containing directory
  with separate read-only `subPath` entries. `kubectl exec` ran the same
  reads and write check with the same results. The Pod UID and both container
  IDs stayed the same, with zero restarts.

The tests used synthetic markers and the temporary workloads and volume were
removed. They establish the mount behavior independently of macOS file
sharing. End-to-end account switching after pathname replacement still needs
qualification for each supported provider using its configured credential source.

### 2026-11-20 source acquisition qualification

At checkout `812b13626af36174beac51826db479ac55525ad3`, a disposable
never-started Docker record held one read-only file bind. `docker cp` returned
a regular tar entry for the selected regular file. After replacing its name
with a symbolic link to the very same synthetic file, `docker cp` again
returned a regular entry and `docker inspect` still reported the declared
source path. This checked only the archive entry type using a nonsecret
fixture. The record and temporary directory were removed. Link rejection
before credential reads is unproven for this reader. On Kubernetes the
existing source helper stores `.lock` and completion metadata beside `data`,
so mounting that entire source directory would also expose bookkeeping.
Neither probe changes a running environment or establishes installation
readiness for T019.

At checkout `d5b2bc7dbf913f8a1add5af2a7f7d3fada2db0e2`, two further
experiments used only disposable fixtures on macOS with OrbStack.

- A finite, unprivileged Docker reader mounted just the selected synthetic
  file read-only. After an ordinary replacement, its own
  `/proc/self/mountinfo` reported the selected name as the filesystem root
  of that mount. After substituting a link to the same fixture under a
  different name, the kernel reported the destination name instead. The
  reader inspected mount metadata before opening any credential. This
  distinguishes that redirection on the tested sharing driver. Portable
  source identity still needs qualification on other Docker host filesystems.
- A disposable Docker volume exposed the published `auth.json` to a
  regular-user Codex 0.169.0 through a read-only directory mount. A private
  Codex home linked its auth filename to that directory. An isolated loopback model
  endpoint checked the synthetic account and workspace on actual requests.
  After the publisher ran `os.replace`, the already running app-server
  still reported the first selection over `accountSession/list`. Restarting
  just that idle app-server and resuming the same thread sent the second
  selection on its next model request. A directory write failed and an
  independent shell retained its PID and container. The probe started the
  successor directly to exercise credential delivery and consumption.
  This fixture staged its temporary file on the same mounted directory.
  Isolation of staging during publication and automatic delivery from a
  replaced host source are separate acceptance checks.

The Docker records, test processes, named volume and scratch inputs from
these checks were removed. No installed workload or user login was changed.

### 2026-11-20 private publication directory on both backends

At checkout `f38edf8831ad8920743bf06474a1318dd223189b`, the publisher
held sibling staging and publication directories on one filesystem.
Only the publication directory was mounted read-only in the consumer.

- On Docker, `volume-subpath` exposed an empty directory while a synthetic
  staging file existed. After publication `ls -A` returned only `auth.json`.
  The regular-user Codex and loopback model check above passed again with
  `os.replace` from the sibling staging directory. The next request in the
  same chat carried the second login and workspace after a Codex-only
  restart. Writes were denied and the independent shell retained its PID.
- On local Kubernetes v1.36.5, a disposable Pod used an in-memory volume
  with a read-only directory `subPath` for the consumer. `kubectl exec`
  confirmed the complete first and second files before and after the
  publisher's `mv`. The consumer listed only `auth.json` throughout the
  checks, including while the pending file and two bookkeeping files
  existed. Creating or overwriting a file from the consumer failed.
  The Pod UID and both container IDs stayed the same with zero restarts.

The test Docker records and volume and the UID-checked Kubernetes Pod were
removed. Docker used a test publisher and Kubernetes used synthetic markers.
Automatic ingestion from a replaced source and production PVC migration
still require provider implementation and end-to-end qualification.

### 2026-11-20 installed filename-following read-only authentication

The native ARM64 CLI and Linux ARM64 Runtime Controller were built locally from
integration revision `3cb6ee79855d`, including the existing raw Docker-over-SSH
change. The authored feature revision is `6597765b24fe`. Trusted specification tooling
validation passed before implementation and at that feature revision.

- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`
  and `RUST_TEST_THREADS=1 cargo test --workspace --locked` checked the local
  workspace. The suite passed 1,710 tests with 32 ignored. Serial execution
  avoided a timestamp collision in the diagnostic bundle test fixture.
- `cargo build --release --locked -p spacesuit-cli --bin spacesuit` built the
  native CLI. `docker build --target runtime -f images/runtime-controller/Dockerfile`
  built the Controller. `spacesuit radio remote-lifecycle enable --image <local-image>`
  installed it without replacing project containers.
- Two disposable Docker environments selected the same synthetic source on
  macOS with OrbStack, Docker Engine 29.8.2 and Codex 0.169.0. A loopback
  Responses endpoint observed the official app-server's account and workspace
  on model requests. During a held turn, an atomic host rename reached both
  views. The original turn completed and the same thread resumed with the
  second account and workspace. Retargeting the selected symlink switched
  both environments back, and the same thread made a request under the first
  account again. Removing and restoring the selected filename signed both
  environments out and back in. Both container IDs and start times and an
  independent SSH shell PID survived the entire sequence.
- An intermediate build lost track of the serving process when the source
  changed during activation. The Controller now records a new generation
  after verifying process and SSH readiness, then compares the current login
  on its next survey. The installed build recorded the new generation for
  both environments after the atomic replacement and the symlink retarget.
- Engine inspection of a real survey helper showed one read-only bind of the
  selected host file and one owned publication volume. The project saw only
  its read-only `published` subdirectory with `auth.json`. The adjacent
  synthetic session file stayed outside the grant. A write-open on the host
  bind returned `EROFS`. Directory sources failed the fixed-file mount.
  Provider removal removed both disposable publication volumes.
- On local Kubernetes v1.36.5 ARM64, `kubectl exec` exercised the installed
  Controller binary's cluster seed and inspection operations. A synthetic file
  replaced by rename, sign-out and subsequent sign-in all reached a read-only
  directory subPath, with one Pod UID and zero container restarts. This was a
  single-node volume test. A fully installed multi-node RWX runtime, AKS, EKS
  and native Windows Docker were not exercised.
- The existing development environment had a writable single-file bind.
  Registering the new read-only grant preserved its container ID and start time.
  Its SSH shell still reached Docker Engine 29.8.2. Applying the new mount to
  that running environment requires a separately authorized one-time recreation.

## 2026-12-14 integration of T018 and T019

Base `515b1748d1f8cb34643ca0a9b64f889a789e5d7f` rejected the existing
read-only filename grant. The original WP-016 branch ended at `4d9ee83`.
Trusted validation passed before integration at `ca41ebe` and again at
`4c671973052b29bf2d0434122394ab5e62b08061`.

- On Apple Silicon macOS with Rust 1.94.1, `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets --all-features -- -D warnings`
  and `RUST_TEST_THREADS=1 cargo test --workspace --all-features` passed
  with 1,729 tests passed, 32 ignored and no failures.
- `cargo build --locked -p spacesuit-cli --bin spacesuit` and
  `spacesuit config validate` accepted the unchanged project files and both
  examples. The schema exported by `spacesuit config schema --format json`
  matched the checked-in schema. The CLI and schema agreed on 36 combinations
  of delivery mode, access and filename following, including rejection of
  writable and copied credentials with following enabled.
- On OrbStack with Engine 29.8.2 the local Controller image from `38f21fc`
  has the same helper source. Disposable `docker run` calls exercised
  `auth-view prepare`, `publish` and `clear` with synthetic credentials.
  Under the user home at ten-second intervals, a read-only consumer saw
  only the selected file through rename, symlink selection and retargeting.
  Writes failed and clearing removed the file. Test volumes were removed.
- Immediate reads could be stale. In a separate system temporary directory
  the file-to-symlink transition failed on four consecutive polls. An
  independent Docker bind also returned stale data. The last complete
  publication survived. That location remains unqualified. This check
  did not repeat installed account switching, Windows or Kubernetes tests.
