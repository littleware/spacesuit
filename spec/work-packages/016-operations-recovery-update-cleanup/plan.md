---
type: feature-plan
feature_id: '016'
title: Operations recovery and cleanup
status: active
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-23'
spec_ref: spec/work-packages/016-operations-recovery-update-cleanup/spec.md
requirements_impacted:
- FR-CODEX-003-INTERACTIVE
- FR-RADIO-001-BINDING
- FR-HOST-CONTROL-002-LIFECYCLE
- FR-HOST-CONTROL-003-OWNERSHIP
- FR-HOST-CONTROL-004-DURABILITY
- FR-HOST-CONTROL-006-OPERATIONS
- FR-HOST-CONTROL-009-RUNTIME-CONTROLLER
- FR-WORKSPACE-003-DURABILITY
- HLR-PLATFORM-005
- HLR-PLATFORM-006
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-OPS-002
- NFR-PLATFORM-OPS-003
- NFR-PLATFORM-PERF-001
- NFR-PLATFORM-PERF-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-REL-002
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
interfaces_touched: [IFC-CODEX-SESSION-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-BACKEND-DOCKER-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-WORKSPACE-MANAGED-STATE-001]
risk_level: high
rollout_strategy: staged
---

# Implementation plan: Operations recovery and cleanup

## Summary of approach

Deliver the smallest coherent production operations slice: `list`, `stop`,
`sync`, authentication status/refresh, read-only inspection, preview-bound
cleanup, then recovery and export. Every operation uses the same resolved plan,
lifecycle, projection, ownership, and receipt paths as creation. Tests exercise
the production API directly; there is no separate evidence system. Native
package update and rollback use the existing transactional platform setup,
not a second host-controller subsystem.

## Architecture and design

T018 first normalizes a live Codex binding to read-only unless the public
configuration explicitly selects read-write. Propagate the exact access through
the target claim, prepared mounts and backend inspection. Existing retained
resources keep their observed access until normal managed replacement.
T018 reuses the Controller's background survey and serialized maintenance
owner. Rotate through bindings on an independent deadline on the same worker.
Keep ordinary requests and due service repair ahead of new account probes. Inspect only the exact live auth target in an owned running environment.
Compare the two non-secret selection fields with the current official
`accountSession/list` session and workspace. Reject incomplete/unstable
observations. A mismatch triggers a fresh owned-process and idle check before
refresh. Recheck the successor account and client readiness. Opaque copy
refresh, strong-network admission and manual maintenance retain their existing
boundaries. Exercise changed login, changed workspace, ordinary renewal,
busy work, unsupported identity data and recovery across an account change.

### Qualify private read-only auth directories (T019)

Use the provider's authoritative pathname. Retain the configured filename
for the explicit read-only source-link option. On Docker use a finite,
network-isolated trusted reader with one read-only host file at a fixed
regular-file mountpoint. Reopen the filename on each survey. Publish inside
owned engine storage and expose only the credential directory read-only.
The host Codex directory stays outside all auth mounts. An unsupported
or unstable source produces no partial publication.
Kubernetes already owns the cluster source. Its materializer keeps lock and
completion records beside `data`.
Expose only the credential in the workload directory. Preserve the canonical
cluster source and sharing with older bindings.

Publish a complete, owner-private file by atomic rename. Keep staging,
ownership records and other sources outside the directory visible to Codex.
Verify the declared read-only directory and the exact managed path used by
Codex. Reconcile missing, invalid, rotated and replaced inputs explicitly,
including sign-out and recovery after Controller downtime. Exercise the
existing idle account comparison and activation against the published file.
Exclude credentials and account identifiers from logs, receipts and exports.

After qualifying source acquisition, update the projections interface, its
direct provider contracts and their acceptance cases together. Run trusted
validation in this checkout before implementation, then run formatting,
strict Clippy, the workspace tests and both provider journeys. Build the
native CLI and matching Linux Controller image from the same integration
revision as the SSH fix. Install locally and check existing workloads before
and after the Controller update. Recreate an existing user workload only with
separate approval for its maintenance window. No project Dockerfile change is
required. An ECS-native provider is outside this package.

### Retain exactly the previewed diagnostic records (2026-10-21)

Collect the existing typed metadata once, during preview. Retain one versioned
pending snapshot in the existing local operations area, capped at 64 MiB on
disk. Use the existing file-lock and recoverable atomic replacement helpers,
with one empty lock file for this pending slot.
A new preview replaces the previous one, and successful archive creation
removes the pending snapshot. An abandoned preview occupies one bounded slot.
Ordinary doctor/status still observe current state.

Creation loads that snapshot without contacting providers. Bind consent to
its full record manifest, destination and a digest of the invocation's config,
project and environment selectors. Validate persisted record identities before
constructing archive paths. Changed bytes, selectors, destination or consent
fail before archive publication; an existing destination remains untouched.
Preserve the typed source allowlist and never stage credentials, user content
or a diagnostic archive before consent. Keep the public command and JSON shapes.

Expected footprint: about 200-250 production Rust lines across existing core
diagnostics/store and CLI operations files, focused core and separate-process
CLI tests, this package bundle, direct testcase intent, three documentation
pages and their manifest revision, and one concise report. There is no new
service, dependency or provider operation. Reuse existing compression/archive
libraries for tests and the existing task build cache.

Validate the bounded amendment before implementation. Prove separate native
preview/create commands and equality of previewed/archive records, including
changing timestamps/observations. Cover replacement and cleanup, altered
records/selectors/destination/consent, an existing destination, missing/corrupt
pending state, interrupted replacement, lock exclusion and the storage bound.
Run package acceptance and final trusted validation before submitting the
focused runtime PR. Do not install binaries or alter active environments.

### Automatic registration retirement (2026-09-23)

Reuse the existing operation record, native environment-set lock, SSH selector
and Desktop configuration lock. Add one optional ownership record containing
the exact native configuration directory and a closed enum: created connection,
added workspace, or reused declaration. Publish
that fact after configuration publication; interruption before recording it
leaves ownership unknown and conservatively retains the declaration. Preserve
the fact across retained launches. Unknown legacy entries are never adopted
merely because their alias has the Spacesuit prefix.

On native activation, SSH reconnect and iterations of the existing enabled
Fresh/Delete worker, inspect recorded environments with generated SSH files.
Use a bounded Docker provider query for only the recorded container ID/name,
on the recorded target after comparing the selected target. Successful absence
of both permits the shared registration cleanup. Errors defer cleanup and do
not block unrelated work. A busy environment-set lock defers background work.
Keep stopped, renamed or same-name replacement containers, other targets and
unproven registrations intact. Do not add polling to read-only CLI commands.

Remove only the workspace declaration we added; remove its connection only
when we created it and no other projects remain. Reused/unknown declarations
remain. Keep operation records and all durable runtime resources for normal
recovery/removal. Clear the creation metadata after native declaration retirement,
without changing recorded lifecycle/resource facts; retry if files were retired
before this write. Repeat cleanup safely after interruptions. The owner deferred
saved Desktop entry removal on 2026-09-25 until a suitable programmatic operation
exists. Preserve automatic registration and document the manual workaround as
a known issue that does not block this release. No runtime change, private-state
mutation or UI automation is authorized by this documentation amendment.

Expected footprint: existing CLI foundation/activation/runtime files and
`crates/spacesuit-cli/src/commands/fresh.rs`,
the Docker provider and adjacent tests, approximately 300-450 production Rust
lines; no new module, dependency, process or store. Validate this canonical
amendment before implementation. Test ownership, stopped/replaced/offline and
different-target cases, concurrency and retry; use one disposable local Docker
project to prove automatic cleanup after external deletion and retained volume
survival. Complete package Rust checks and committed trusted validation,
review, then merge the authorized PR. Preserve the unrelated project throughout.

### Desktop registration cleanup (2026-09-23)

Before staging full-removal finalization, derive the existing SSH file and alias
from the retained operation record's project, environment and session. Verify
any present generated file's saved selector and sole Host entry. Under the
existing Desktop configuration lock, remove only that alias's declaration,
preserving other connections and options; then remove its generated SSH config.
Perform both before discarding ownership metadata so an interrupted cleanup can
be retried. Missing registrations are no-ops. Stop, component removal and dry
run do not call this helper. Already absent compute uses the same full cleanup.

Reuse `foundation/desktop_project.rs`, `foundation/desktop_ssh.rs`, their module
export and `extensions/operations/{mod,project}.rs`, with adjacent regression tests and
the existing recovery guide/result. Expected footprint is about 100-180
production Rust lines plus focused tests. Remove the environment's own SSH key
pair and pinned host key with its registration.
No private Desktop-state mutation or additional process/store is involved.
The installed importer is additive. Automatic removal of imported Desktop
connections/projects remains deferred under the owner's known-issue decision;
manual cleanup of test leftovers must not be called automatic cleanup passing.
For runtime changes, validate the canonical amendment before implementation and
complete package Rust checks afterward.

### Issue 113 failed network admission recovery (2026-09-21)

Keep the exact resources already returned by workspace ensure when subsequent
network setup fails. Return the existing partial status and workspace payload,
close admission, and let native launch checkpoint the existing Docker operation
record and failed environment state. Preserve known ownership and prior owned
metadata without claiming successful initialization. Record admission-opening
failure through the existing journal so it remains inspectable.

Treat partial terminal outcomes as unresolved in recovery inspection. Settle a
known failed network attempt only after retry or stop proves its recorded
resources, using the existing receipt digest and terminal event. Keep unknown
or unrelated attempts visible. Route failed environments through the existing
ownership-checked stop/removal path; already stopped or absent compute must not
prevent cleanup of its recorded owned resources. Full removal already removes
the inert environment's journal after the fixed cleanup cascade.

Expected footprint: the existing Docker provider, native runtime, core recovery
inspection, and two existing operation integration files; approximately 200-350
production Rust lines changed, adjacent tests and the existing recovery guide.
No new service, process, dependency, persistent field, store or public schema.
Use one owned synthetic project and a disposable image derived from the tested
local base to inject network setup failure. Verify visible failed state and
partial inspection, retained workspace/history on retry, settlement after proof,
stop and removal, and rejection of crossed or absent ownership. Remove exact
test resources and retain only concise outcomes in the existing WP-016 result.

Run focused canonical checks and full trusted validation before implementation;
then targeted tests, the live owned failure/recovery path, all package acceptance
commands and final trusted validation before the separate PR and merge. Native
installation follows the remaining issue fixes. Physical Mac replay is separate.

### 2026-09-13 runtime interruption recovery

Use `unless-stopped` for the ordinary primary and retain `no` for restricted
compute and setup helpers. Keep legacy ordinary `no` resources inspectable;
the existing local ensure operation upgrades only a freshly proven-owned exact
container through Docker's in-place update and re-inspects it. It must not
recreate compute to change this mutable policy. Preserve the original container
IDs and all contained state during the live installation.

The existing Controller service loop visits registered environments with a
bounded interval and serializes recovery with its current control/admin mutex.
Freshly inspect the imported realization and app-server. Skip healthy, stopped,
absent, restricted, or unregistered environments. For missing readiness in
exact running compute, reuse the existing fenced retained restart transaction
with a private recovery mode. That mode restores app-server and SSH while
forbidding Docker stop/start and compute replacement on every replay. Keep the
operation identity stable across interrupted retries and advance the existing
environment and app-server generations only once. Existing explicit restart
continues to perform its normal retained stop/start. Pending foreign, Fresh,
Delete, or explicit lifecycle operations retain priority and their own intent.

Automatic recovery uses the imported applied configuration and public-key
identities, never current host YAML or credentials. Report failed readiness
without claiming a healthy environment. Reuse the registered host key and let
finite native SSH preparation resolve the current published port.
No new wire variant, persistent catalog, worker process, or service is needed.

Test provider policy creation and exact in-place legacy adoption, healthy reuse,
stopped/missing/foreign/restricted rejection, uncertain provider effects,
Controller reopen and repeated recovery, generation fences, and concurrent
stop. A disposable live environment must retain a workspace sentinel and
official task identity/history across container interruption, then recover
without a local SSH connection. Verify authenticated SSH and official
app-server history after recovery. Exercise manual stop separately. Do not
restart Docker/WSL or either user container as a test. Record phone UI proof
separately from server-side Remote readiness. Complete the existing full Rust
and trusted specification checks, merge the PR, build/install the matching
native package and Controller image, and restore the two original containers
through supported retained launch without removal.

### 2026-09-10 Desktop project registration correction

After generating the owned SSH configuration, prove public-key authentication
and execution through that alias. Use the existing bounded native command
runner and enforce an overall deadline, strict host-key checking, and a fixed
non-content response. Only then merge the alias and `/workspace` into
`$CODEX_HOME/codex-app/config.json` (default native `~/.codex`), schema version 1.
Serialize updates with a bounded file lock and publish recoverably. Preserve
all other aliases, folders, options, and existing labels; reject malformed,
unsupported, unsafe, or oversized files without replacing them. Default and
named sessions use their already distinct SSH aliases. Repeated registration
does not create duplicate entries or rewrite unchanged bytes.

Use Desktop's existing `codex://codex-app/apply-config` importer when installed;
the declaration also remains available for Desktop startup. Missing Desktop
does not invalidate a usable SSH connection. Opener failure is reported
concretely without claiming that Desktop imported the declaration. Do not edit
private app state, move task checkouts, or send task prompts. Cover preservation,
idempotency, concurrency, unsupported input, and failed authentication beside
these helpers; prove the installed Desktop actually lists the remote project.

### Owner-approved 2026-09-25 finite SSH preparation

Use OpenSSH's `Match originalhost ... exec` invocation to run one finite native
preparation command before reading the current endpoint through an owned include.
Its bounded versioned selector contains only the native
project root, project identity, environment ID, and session; encode it as URL-safe base64 JSON
in the existing owned SSH file so paths and names never become shell syntax.
Select the installed Spacesuit command before changing a pending or ready
registration. Keep its absolute installation path, including package-manager
links, in preparation and Kubernetes proxy commands. Test with isolated
installation and build directories and a missing installation.
Quote the trusted native executable for the host OpenSSH implementation and
escape its percent expansions. Reject malformed, unsupported, mismatched,
relative-root, or oversized selectors before activation. The owner permits this
preparation during configuration lookup such as `ssh -G`; unrelated host lookups
must not activate it. Read-only Spacesuit commands remain read-only.

For the November 19 amendment, use the existing settings lock in shared mode
for ordinary lookup and enumeration. If replacement files require recovery,
release shared access, obtain exclusive access and inspect the current files
again. Keep SSH preparation nonblocking. Run the store regression tests, the
local workspace checks and the installed Desktop fork in the owning testcase.

Prepare current saved project configuration, verify the selected project, and
read the exact environment's ownership record under the environment-set lock.
Use the existing read-only provider inspection to require that this exact
retained container is still present and running. Missing, mismatched, or stopped
compute fails without creation or start. Call existing retained launch for
default-allow; restricted connections use only a current native controller and
require explicit local launch if admission is unavailable.
Obtain the ready endpoint from the typed registration and require a nonzero
loopback address. Finish preparation before OpenSSH reads the endpoint and
connects directly. A failed preparation must not use the previous endpoint.
Windows holds the alias file open during configuration parsing. On a failed
actual connection, repeat the same finite preparation command after parsing to
finish deletion cleanup; this failure path never relays bytes or establishes a
session. Successful preparation selects direct transport without this repeat.
Pin the SSH host key under the stable alias; dynamic port changes do not change
that identity. The inner readiness probe reads only the endpoint include, bypassing
the preparation hook while retaining exact alias selection, strict host-key
checking and public-key authentication. Authentication refresh preserves the
saved selector. Publish the include atomically and retire only a selector-proven
owned include, preserving foreign files and retaining retryable cleanup.

Architecture delta: replace the existing native byte relay with finite Rust
preparation; add no process type, resident process, dependency, service, store,
protocol or public interface. The only additional artifact is one small SSH
include per alias, needed because OpenSSH must read the endpoint after preparation
can change it. Reuse existing publication, ownership and locking helpers. Expected
production footprint is roughly 100-180 changed Rust lines in the existing helper,
SSH registration and command/launch wiring, plus adjacent tests. Native launch
migrates generated aliases; already connected clients retain their current session.

Keep runtime recovery independent of clients: the existing server-side Controller
restores registered services without any local Spacesuit process or Codex Desktop.
Do not introduce a client prerequisite or change the strong-network controller.

Use only a disposable owned test environment for the restart regression:
create workspace/history sentinels, restart it through Docker, then execute a
real command through the unchanged alias and verify current port selection,
one successor app-server generation, unchanged container identity, and intact
sentinels. Exercise consecutive and concurrent connections, malformed selectors,
wrong host keys, connection failure, a stale configured port, and stopped
or deleted compute remaining absent or stopped after reconnect. Keep a real SSH
command open after preparation exits and prove the tested Spacesuit executable
can be replaced while that command remains usable. Check finite preparation from
`ssh -G`, unrelated-host isolation, include cleanup and failure without stale-port
fallback. Reuse T012's owned headless recovery test with no client preparation
during recovery. The two
active user containers must never be stopped or used for restart injection.

### 2026-09-10 client continuity correction

Use the existing environment-scoped Radio connection and complete bounded
thread catalog for the already supported owner-authorized resume selection.
Remove the catalog's fixed working-directory restriction; retain pagination,
archive handling, the catalog bound, and all identity and generation fences.
Send resume and fork requests without overriding the source task's working
directory or permissions. Continue a resumed task using the authoritative
app-server settings; a new task still receives the existing explicit defaults.
Adjacent driver tests must exercise a task outside the default workspace with
different effective settings and prove subsequent commands preserve them.
Use a disposable official native CLI resume to determine whether its existing
new-task directory argument also overrides an existing task before changing it.
Document the supported Desktop discovery behavior and any remaining upstream
projectless grouping limitation without editing private Desktop state.

### 2026-09-10 Remote project registration

Reuse the existing native Remote bootstrap request helper against the exact
owned running app-server. Scan at most ten pages of 100 projects using the
source-qualified `project/list` schema. Reject malformed pages, duplicate
project IDs, cyclic cursors, exhausted bounds, or ambiguous workspace projects
before creating anything. Reuse exactly one project with sole root `/workspace`
and preserve its name. Otherwise call `project/create` with the selected label,
sole root `/workspace`, and a stable environment-derived idempotency key.
Validate the returned project identity and sole root before readiness.
Unsupported methods and request failures are visible launch failures.

Borrow the active provider without transferring its network-admission lifetime.
Run registration before Desktop import, ready output, and pairing. Keep the
upstream project store authoritative and retain no response frames or new local
record. Verify pagination, idempotency, preservation, ambiguity, malformed or
unsupported responses, and bounds beside the helper; repeat real launch and
query the official project API to prove stable identity and a single root.
The existing session contract clarification changes neither wire records nor
Radio placement. No new dependency, transport, service, or task mutation is
permitted.

### 2026-09-09 authentication activation correction

Use the existing exact environment lock, opaque authentication capture and
atomic publication, app-server stop/start requests, Radio quiescence and
Controller retirement, generation reconciliation, and Desktop/Radio
registration. Extract the existing client activation sequence for reuse.
The container, network namespace, admission epoch, workspace, and Codex history
remain in place. No account parsing, token refresh, login, or host writeback is
introduced.

The existing private native controller performs restricted-network refresh
under its current admission. Its authenticated private control request carries
only the selected environment/state and source-version fences, never credential
bytes. It captures its accepted source again and rejects a changed selection
before mutation. The response carries the redacted refresh result. Version
the private controller record for this added action and refuse an older
controller before dispatch with supported local relaunch guidance. Retarget
the existing Remote listener to the verified successor process while retaining
its current provider/admission owner; do not add a listener or heartbeat.
Close bridge workers tied to the superseded process so idle Remote clients
also receive a disconnect and can reconnect to the successor.

Auth-source failure performs no lifecycle work. Quiesce before stopping,
stop before publication, and publish before successor start. Any later failure
returns failure and preserves the exact retained state for local recovery;
success requires the successor and every configured connection. Unit fault
tests cover these boundaries. A real official app-server account query proves
the selected synthetic A-to-B identity change, and a native owner-session
refresh checks retained history and client registration without recording
credentials or private account data.

Expected footprint: five existing CLI Rust files, the existing Docker tunnel
file, focused adjacent tests, and one owned troubleshooting paragraph; roughly
350–550 added first-party code lines plus focused tests. There are no new
dependencies, services, processes, stores, generated evidence corpora, or
retained probes. Canonical edits are this bundle and the direct requirement,
detailed specification, testcase, and one concise package result.

The owner-approved provider correction adds one existing Rust file and its
adjacent regression tests. Restricted creation uses the existing direct Docker
creation code with explicit interactive stdin, stdin attachment, no image pull,
and the admission-supervisor command. The existing exact `StdinOnce=true`
validation remains. Publish the existing Compose environment selection and
truthful project/service discovery labels so Dev Containers finds the running
primary without creating another container. Compose still resolves and builds
the project image; provider-owned runtime and security settings remain exact.
Obtain a direct-created primary's service hash from Compose's own
`config --hash spacesuit` over the exact existing project file and provider
overlay. Publish that returned hash as standard Compose discovery metadata so
group deletion includes the primary. Never fabricate a hash or duplicate its
algorithm; do not introduce an Engine API adapter. Legacy primaries missing
this metadata are replaced through the same data-preserving transfer path.

Before signaling the exact app-server, close its verified official client
proxies. Recheck their executable, UID, lifetime, argv, and exact socket peer
at the signaling boundary; process names alone never authorize a signal.
After signaling the exact app-server, retry read-only shutdown observations
within the existing stop deadline while its verified client proxies disconnect.
Only a successful exact observation may authorize continuation. Persistent
inspection failure is partial because stop was already dispatched; a crossed
listener remains a conflict. Real checks cover an attached official proxy,
restricted account replacement, editor discovery/reuse, and controller loss
with the existing supervisor/heartbeat and independent default-drop behavior.

### 2026-09-09 identical-authentication shortcut

Before entering the coordinated restart, compare the captured snapshot with
the current target in the exact owned running container. Reuse the existing
Docker exec secret-stdin pipe and installed `cmp`/coreutils for a byte comparison;
return only a closed same/different result. Check target ancestry, file type,
owner, mode, and stable metadata around the read. Drain stdin even when a
difference is found early. No credential bytes or content hashes enter argv,
stdout, stderr, state, logs, or evidence, and no staging file is created.
Missing targets select normal replacement. Unsafe paths, inspection failures,
or concurrent target changes report failure before quiescence or publication.

Ordinary refresh and restricted refresh perform this read-only check in the
CLI under their existing environment lock. Restricted refresh borrows and
verifies the existing controller's current admission before comparison and
dispatches its existing refresh action only for different bytes. This works
with an already running controller from the authentication correction, without
a controller protocol change or relaunch. A match returns the
redacted unchanged result before changing the controller ready record, Radio,
SSH, Remote, or the app-server. Do not update stored source metadata on a no-op.
Different bytes retain the accepted capture/stop/publish/reconnect sequence.

Architecture delta: the expected authored footprint is three existing Rust
files (snapshot accessors, provider comparison, and CLI handling), adjacent
tests, and the existing troubleshooting
paragraph; approximately 150-250 production lines plus focused tests. The
implementation remains Rust with the existing bounded Docker exec mechanism.
There is no new process type, resident service, store, dependency, interface
seam, file-format migration, credential digest, or retained probe. Source
metadata alone cannot prove equality with a container-renewed token.

Validation covers identical bytes with changed source metadata, same-account
token changes, account changes, missing/unsafe targets, unavailable/unstable
input, and comparison errors. Live ordinary and restricted checks retain an
open official client through an identical refresh and prove unchanged process,
connection, authentication target, registration, admission, and history facts.
Changed credentials must still disconnect and activate the successor. Run the
package acceptance commands and trusted validation before implementation and
again at the committed revision; retain one concise result and remove exact
task-owned runtime resources.

### 2026-09-09 deletion and reconnect correction

Use `storage.workspace: container` and `storage.codex_home: container` as the
public defaults; either may independently select `volume`. The Docker provider
records each scope's actual storage and observes only real resources.
The project and session determine the environment identity and container name;
configuration and acquisition changes never select a different environment.
The workspace identity retained by that environment is independent of the
current acquisition plan, including when a deleted checkout is reacquired.
Legacy volume-backed records remain readable. When a recorded primary still exists,
a storage-mode change transfers that scope without resetting it. If the
primary was deleted, a container-local scope starts fresh and never revives an
orphaned legacy volume. Cleanup of old storage requires exact prior ownership.

For container-local compute replacement, keep the stopped prior container
until the successor has received its complete workspace and Codex state through
Docker's archive-copy boundary. Stream data with bounded memory, without a
host archive, added permanent volume, background cleaner, or persistent data
sidecar. Preserve the prior immutable container identity through an owned
temporary rename, recover interrupted transfers from the existing operation
record. Persist the successful successor and its pending predecessor proof in
that same operation record before retiring the stopped predecessor. A retry
finishes this cleanup before another replacement; explicit removal refuses
uncompleted transfer records. No second checkpoint store is introduced.
Initial acquisition uses the existing trusted Git setup boundary; any staging
resource is temporary, belongs to the same project group, and is removed
before readiness. Strong-network replacement still obtains fresh admission
before project execution or credential publication.

Pass the current explicit portable Codex settings to every native invocation
with ordinary explicit CLI overrides taking precedence. Keep environment-only
settings such as MCP transports in the environment. Reconcile current
projections on each connection and restart the app-server when changed
settings require activation. Recreate compute only for a changed immutable
container setting or an explicit rebuild. Strong-controller reuse must not
skip source refresh merely because the YAML digest is unchanged.
Reuse the existing plan/projection preparation to compare current source
content and actual managed file targets before returning a healthy controller.
For the runtime user's exact Codex configuration target, validate file shape,
ownership and permissions without requiring its mutable content to equal the
initial generated snapshot. Keep content checks for other targets and every
removal preflight. Source changes still trigger normal refresh and activation.
Retain safe target descriptors and one source digest in the existing operation
record. Preflight all removed targets against their exact prior content and
ownership before publication; source failures leave the previous targets intact.

Expected footprint: the existing configuration document/project/plan code,
two distributed schemas, initialization template, three existing CLI launch/
controller/runtime files plus native-client construction, provider contract
and realization code, adjacent meaningful tests, and existing documentation.
Approximately 900-1500 production Rust lines plus focused tests. No new
dependency, resident process, permanent store, or evidence corpus. The only
additional runtime objects are bounded creation/transfer resources that are
removed before success or retained as explicit recoverable partial state.

Acceptance proves both deletion choices using real Docker Desktop group
deletion, fresh remote resolution after default deletion, stop/start data
retention, model/effort changes in an actual native Codex connection, and
environment/mount/projection changes with dirty, untracked, ignored, Git, and
Codex-history sentinels retained. Fault tests cover incomplete transfer,
source failure, ownership mismatch, and fresh restricted admission. OrbStack
behavior requires its own later platform replay and is not inferred from a
Docker Desktop pass.

### Issue 113 reconnect and recovery replay (2026-09-22)

Use the existing projection verifier for the narrow mutable Codex configuration
case. Keep source digests, safe path checks, file ownership, permissions and
removal proof unchanged. Advance private native controller compatibility to 1.9
so a resident with the old hash comparison is replaced once through normal
launch. Pass the same target/session's recorded network ownership proof during
authored-setting refresh too: the provider already rechecks the complete graph
and admits the current policy. Do not confuse a changed source digest with lost
resource ownership. Retain that proven network's creation intent alongside its
creation policy label; current admission still uses the newly compiled policy.
Keep unchanged-source seccomp retention conditional on the
unchanged project configuration. Improve the existing opt-in recovery test's
error diagnostic; its existing fault/good image selection remains unchanged.

Expected footprint: the existing Docker provider, native controller constant,
and adjacent runtime acceptance test, about 40 production lines and focused test
changes. No dependency, parser, public schema, service, store or new image base.
Reuse the owned network fixture for unchanged-source reconnect and source-change
refresh; create one disposable fault-image derivative and recovery project for
the existing acceptance test. Prove runtime config edits preserve the running
container/controller while missing, unsafe or incorrectly permissioned targets
still fail verification. Complete failed start, retry, marker retention, stop
and exact removal. Run trusted validation before implementation, package checks,
and final committed validation; report physical Mac replay separately.

### System-level impacts

- Hard work-package dependencies: WP-002, WP-003, WP-005, WP-008.
- Entry gate: G1.
- Gate contributions: G4.
- This package registers commands through its owned `crates/spacesuit-cli/src/commands/extensions/operations/**` surface and may make only the bounded additive Rust integration edits defined in the work-package registry; it cannot refactor or change behavior owned by WP-002 or WP-003.
- Contribution gates are outputs and never package start conditions.
- No module may create a grant, redefine another module data owner, or bypass a frozen interface.
- Failure handling preserves durable state and refuses ambiguous or unsupported mutation.

### Module-level impacts

- `host-control`: implement only the behavior and owned data assigned by its module README and detailed SPEC.
- `platform`: implement only the behavior and owned data assigned by its module README and detailed SPEC.
- `workspace`: implement only the behavior and owned data assigned by its module README and detailed SPEC.

### Owned code and evidence surfaces

- `crates/spacesuit-provider-docker/src/runtime_control.rs` (automatic retained readiness recovery only)
- `crates/spacesuit-cli/src/commands/radio.rs` (existing Controller registration and reconciliation independent of Radio enablement only)
- `crates/spacesuit-provider-docker/src/bin/spacesuit-runtime-controller.rs` (bounded recovery scheduling only)

- `crates/spacesuit-cli/src/commands/runtime.rs` (authentication correction and Remote-only relaunch guard only)
- `crates/spacesuit-cli/src/commands/foundation/launch.rs` (approved authentication, reconnect, Desktop, and Remote-only Controller registration corrections)
- `crates/spacesuit-cli/src/commands/foundation/controller.rs` (authentication correction only)
- `crates/spacesuit-cli/src/commands/foundation/mod.rs` (approved authentication, reconnect, and Desktop corrections)
- `crates/spacesuit-cli/src/commands/foundation/desktop_ssh.rs` (Desktop readiness and reconnect registration)
- `crates/spacesuit-cli/src/commands/foundation/desktop_project.rs` (Desktop project declaration and import)
- `crates/spacesuit-cli/src/commands/foundation/ssh_prepare.rs` (finite retained SSH preparation)
- `crates/spacesuit-cli/src/commands/mod.rs` (additive private SSH command registration only)
- `crates/spacesuit-provider-docker/src/tunnel.rs` (authentication correction only)
- `crates/spacesuit-provider-docker/src/provider.rs` (approved creation/shutdown, authentication comparison, and ordinary restart-policy adoption corrections)
- `crates/spacesuit-core/src/projections/contract.rs` (authentication snapshot accessors only)
- `crates/spacesuit-core/src/operations/**`
- `crates/spacesuit-cli/src/commands/extensions/operations/**`
- `docs/operations/cleanup.md`
- `docs/operations/doctor-and-diagnostics.md`
- `docs/operations/recovery.md`
- `docs/operations/troubleshooting.md`
- `docs/operations/update-and-rollback.md`
- `docs/reference/state-and-files.md`
- `spec/reports/work-packages/WP-016/**`
- `spec/reports/gates/G4/**`

## Interface and contract changes

- `IFC-CONFIGURATION-POLICY-PLAN-001`: implement and test without a breaking change unless a separately reviewed contract amendment lands first.
- `IFC-HOST-CONTROL-OPERATIONS-001`: implement and test without a breaking change unless a separately reviewed contract amendment lands first.
- `IFC-NETWORK-CONTROL-ENFORCEMENT-001`: consume fresh namespace admission decisions during restart, restore, rollback, and recovery; never reuse a stale binding.
- `IFC-WORKSPACE-MANAGED-STATE-001`: implement and test without a breaking change unless a separately reviewed contract amendment lands first.

## Data model and migrations

- New state is versioned, atomic, redacted, ownership-bound, and covered by old/new reader fixtures where applicable.
- A migration is explicit and previewable; it cannot silently enable authority, change repository identity, delete durable state, or expose a secret.
- Recovery artifacts remain available until post-state verification and acknowledgement.

## Testing strategy (mandatory)

### End-to-end and integration

- `UC-INSTALL-001`: run the applicable primary, alternate, failure, recovery, and unsupported paths.
- `UC-RECOVERY-001`: run the applicable primary, alternate, failure, recovery, and unsupported paths.
- `TC-ACC-HOST-CONTROL-001`: implement the package-local automation for its exact preconditions, steps, expected outcomes, data, and evidence fields; leave the canonical TESTCASE linkage for WP-017.
- `TC-CON-HOST-CONTROL-001`: implement the package-local automation for its exact preconditions, steps, expected outcomes, data, and evidence fields; leave the canonical TESTCASE linkage for WP-017.
- `TC-CON-PLATFORM-001`: implement the package-local automation for its exact preconditions, steps, expected outcomes, data, and evidence fields; leave the canonical TESTCASE linkage for WP-017.
- `TC-PERF-PLATFORM-002`: implement the package-local automation for its exact preconditions, steps, expected outcomes, data, and evidence fields; leave the canonical TESTCASE linkage for WP-017.
- `TC-SEC-PLATFORM-005`: implement the package-local automation for its exact preconditions, steps, expected outcomes, data, and evidence fields; leave the canonical TESTCASE linkage for WP-017.
- `TC-SEC-PLATFORM-007`: implement the package-local automation for its exact preconditions, steps, expected outcomes, data, and evidence fields; leave the canonical TESTCASE linkage for WP-017.
- `TC-ACC-CODEX-001`: rely on the accepted `WP-001` package result as a dependency; do not rerun or copy its test corpus.
- `TC-ACC-WORKSPACE-001`: rely on the accepted `WP-005` package result as a dependency; do not rerun or copy its test corpus.
- `TC-SEC-PLATFORM-009`: rely on the accepted `WP-001` package result as a dependency; do not rerun or copy its test corpus.

### Unit and contract

- Provider and consumer fixtures cover: IFC-CONFIGURATION-POLICY-PLAN-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-WORKSPACE-MANAGED-STATE-001.
- Fault injection covers every controller-owned mutating boundary; stable errors and canonical values use golden fixtures.

### Non-functional verification

- Run the bounded provider-neutral and available local-runtime operations slice;
  full platform replay belongs to WP-014, WP-015, and G9, and
  provider-specific replay belongs to WP-011 and WP-012.
- Race every namespace-changing operation against project entrypoints, attach/exec, credentials, Codex, and Radio. The prior admission binding must be unusable and work may resume only after the fresh epoch passes.
- Audit diagnostic source selection with process-environment and core/crash
  sentinels plus provider/file open-read spies; ordinary bundle consent must
  not admit any forbidden source.
- Security claims require denied behavior to fail from every origin that this package actually realizes; later provider packages replay the same suite on their own origins.
- Performance, resource, log, privacy, durability, compatibility, and documentation checks use the numeric and matrix contracts in their NFRs.

## Observability and operations

- Human output names the component, safe next action, exact versions, plan fingerprint, and affected owned resources.
- JSON/JSONL evidence remains schema-valid and separate from diagnostic stderr.
- Logs and bundles obey content exclusion, redaction, consent, 16-MiB segment, 7-day, 256-MiB environment, and 2-GiB global limits.

## Phasing and rollout

1. Reconfirm hard dependencies, entry gates, requirement ownership, and unchanged interface fingerprints.
2. Implement `list`, `stop`, auth status, read-only inspection, and `sync` as
   one usable vertical slice with no prompts.
3. Add refresh, preview-bound cleanup, recovery, export, and direct negative
   tests in bounded increments; remove the nonfunctional duplicate self-update
   surface and prove launch performs no package-update work.
4. Pass direct unit/integration suites and every package-owned real cell without a separate runner or generated result corpus.
5. Update only owned documentation and evidence paths, freeze the package report, and submit its declared gate contributions.

## Risks and mitigations

- Risk: provider limitations tempt a silent approximation. Mitigation: typed preflight and strict unsupported errors before mutation or credentials.
- Risk: failure corrupts or crosses durable state. Mitigation: immutable identity, ownership receipts, journal replay, and fault injection.
- Risk: evidence or docs overstate maturity. Mitigation: claim-to-test mapping and gate-controlled status labels.

## Checklist

- [ ] Hard dependencies and entry gates are accepted.
- [ ] Interfaces and schemas are versioned with passing contract fixtures.
- [ ] Every impacted requirement has canonical TESTCASE coverage; package automation and eligible predecessor evidence match the ownership graph.
- [ ] Security review and negative tests pass for every package-owned origin.
- [ ] Owned docs, status labels, and package reports are synchronized.
- [ ] Full validation and repository policy scans pass.
