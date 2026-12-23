---
type: feature-spec
feature_id: '016'
title: Operations recovery and cleanup
status: active
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-23'
modules_touched: [host-control, platform, projections, workspace, codex, radio, backend-docker]
interfaces_touched: [IFC-CODEX-SESSION-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-BACKEND-DOCKER-PROVIDER-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-WORKSPACE-MANAGED-STATE-001]
requirements_impacted:
- FR-CODEX-003-INTERACTIVE
- FR-RADIO-001-BINDING
- FR-HOST-CONTROL-002-LIFECYCLE
- FR-HOST-CONTROL-003-OWNERSHIP
- FR-HOST-CONTROL-004-DURABILITY
- FR-HOST-CONTROL-006-OPERATIONS
- FR-HOST-CONTROL-009-RUNTIME-CONTROLLER
- FR-PROJECTIONS-005-REFRESH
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
use_cases_impacted: [UC-INSTALL-001, UC-RECOVERY-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Operations recovery and cleanup

## Context and problem statement

This package is reopened by the 2026-08-24 usable-project amendment. Several
documented lifecycle and refresh operations were never registered in the CLI,
and full project projections had no operational refresh path.

WP-016 delivers this outcome: Make every environment understandable,
recoverable, exportable, and safely cleanable without source inspection or
risk to unrelated or durable data. Native package update and rollback remain
owned by the platform distribution channel.

It may start only after every hard work-package dependency and entry gate listed below is complete or accepted. The gates it contributes to are outputs, not start conditions. A failed or unavailable prerequisite blocks the package; it does not authorize reduced scope, silent fallback, or a weaker realization.

## Goals and non-goals

### Follow the account selected by a live Codex binding (2026-11-19)

The owner approved T018 for environments using live Codex authentication.
This owner decision supersedes WP-024's earlier writable default. Shared
Codex auth is read-only by default. Explicit `access: read-write`
permits writes to the selected file. Both access modes follow a change visible
at the configured path inside the environment. The existing Controller owns
detection on each supported runtime. The container and its other processes
continue running during activation.
The Controller observes the selected file's login owner and workspace
and compares them with the serving account reported by official Codex. When
both selections are known and differ, it waits for observed idle work, checks
the same process and selection again, and activates the file through the
existing environment-scoped refresh. Routine token renewal has no effect.
The existing survey worker gives live bindings a bounded polling cadence. Activity in
another environment cannot repeatedly postpone a due account check. The Controller
owns the decision even when the connected client is Remote, Desktop or Slack. Existing accepted prerequisites and G1 apply.

The scope is the existing Controller survey, Codex administrative session,
registered live-binding proof, refresh operation, public configuration, projection
access checks on Docker and Kubernetes, and direct tests. Identifiers
are transient. Credential contents stay inside the environment. The design adds
no daemon, credential store, public command, host upload or dependency.
An explicit Slack sign-in and its shared-source confirmation belong to Radio.

### Read-only live authentication after pathname replacement (2026-11-20)

The owner approved a private directory containing only `auth.json` for
read-only live authentication. Codex may replace its configured source by
rename. The working environment must see the next complete file by name
and its idle app-server must use the selected account on a subsequent model
request. An active turn and unrelated processes survive the switch. The
configured source remains authoritative. A Docker source belongs to the
registering host and a Kubernetes source belongs to the selected cluster.

The owner authorized implementation and local installation of T019 with
`authentication.codex.follow_symlink: true`. This optional setting applies
only to live read-only Codex auth and supersedes WP-008's link rejection
for this one explicitly selected file. It trusts the owner of the configured
filename to select a bounded regular credential file at each refresh,
including by retargeting a symbolic link. A normal rename replacement
also takes effect. The default policy continues to reject source links.
Auth refresh grants access
to the selected host credential file only. Mounting its host parent in the
Controller, a helper or a project would expose unrelated Codex session data
and is outside this feature. Directories, special files and incomplete reads
cannot supply a credential. The existing Controller owns polling and publication. Explicit
write-through, copy mode, general-purpose mounts and host-to-cluster import
keep their existing semantics. Legacy workloads retain their actual grants
until an explicitly scheduled recreation.

### Live authentication integration (2026-12-14)

Bring the already qualified T018 and T019 changes to the current main
branch together. The installed development build accepts an explicit
read-only filename grant that the current main branch rejects. Verify
the same project input against the integrated CLI, including omission of
`file` to select the host default. Keep the read-only restriction and
test rejection with copy mode or write access. No running environment
needs to be reconfigured for this integration check.

### Diagnostic preview consent correction (2026-10-21)

The owner renewed the request to fix the observed diagnostic preview/create
failure simply and robustly after PR #198 documented it. T017 retains the
previewed typed metadata in one bounded pending slot in the existing operations
store, then creates the archive from those exact bytes. A new preview replaces
that slot; successful creation removes it. Later observations do not change the
approved snapshot. Exact contents, selectors and destination remain bound to
consent; changed records or inputs fail before publication.

Preserve the source allowlist, 64 MiB uncompressed record bound, local-only
output and no-overwrite behavior. The encoded pending file is also capped at
64 MiB; interrupted replacement uses the existing bounded staging/backup path.
No diagnostic archive exists before consent. The correction uses accepted
package dependencies and G1, owns the existing core diagnostics/store and CLI
operations code, direct regression tests, affected documentation and concise
WP-016 evidence. It changes no release gate or installed runtime.

### Known issue: saved Desktop entry cleanup (2026-09-25)

The owner deferred automatic cleanup of saved Desktop connections and projects
until a suitable programmatic operation is available, accepting a known issue
with a manual workaround for the current release. Automatic registration and
the delivered T015/T016 cleanup of owned native SSH/setup declarations remain
required. The saved-entry part remains unimplemented and deferred, not passed
or release-blocking. After native declaration cleanup, users delete stale
connections in Desktop and remove any remaining obsolete project entries.
This amendment changes acceptance scope only; it adds no runtime behavior,
interface, process or store. Future automatic cleanup must preserve unrelated
entries without modifying Desktop, editing private state or automating its UI.

### Automatic retirement after external deletion (2026-09-23)

The owner authorized implementing and merging the next cleanup step. T016
reuses native activation, SSH reconnect and the existing optional Fresh/Delete
host worker to retire registrations after external container deletion. Inspect
only recorded environments on the selected Docker target. Require successful
absence of both the recorded immutable container and its recorded name; a
stopped, renamed, replaced, unavailable or different-target environment retains
its registrations. Serialize against native launch/removal using the existing
environment-set lock. Registration cleanup never removes retained volumes,
repositories, history, journals, Hub state or other runtime resources.

Record whether the Desktop setup connection or just its workspace declaration
was created, or was already present, in the existing native operation record.
Preserve reused connections, unrelated projects and legacy declarations whose
ownership was not recorded. Full removal and automatic retirement share the
same ownership-aware cleanup. There is no new daemon, command, store or wire
operation. Read-only Spacesuit commands and dry runs remain read-only. With no native
host process running, cleanup occurs at the next activation or SSH reconnect.

The installed Desktop build has no supported external forget operation. Its
saved connection/project removal is the owner-deferred known issue above; this
amendment does not authorize private app-state edits or claim that deleting
the setup declaration removes an imported app entry. Accepted prerequisites
and G1 remain the implementation basis for the available native behavior.

### Owner-requested Desktop registration cleanup (2026-09-23)

T015 closes the native declaration part of T008's inverse. Full environment
removal retires the selected environment's generated native SSH alias and
Desktop setup declaration before discarding the existing cleanup record.
This also applies when Docker already deleted the container. Ordinary stop and
component-only removal retain the registrations. Prove the exact project, environment and
session using the existing operation record and saved SSH selector; preserve
other aliases and sessions. Missing files are successful no-ops; unsafe,
unsupported or mismatched input remains unchanged with a retryable error.

Reuse the existing helpers, configuration lock and removal finalization. T016
adds ownership to the existing record; no new command, service, watcher or
dependency is authorized. Desktop's
current importer adds projects but does not remove its previously imported
connections, projects or pins. Document the owner-accepted manual workaround;
do not edit private Desktop state or claim automatic saved-entry cleanup has
happened. Accepted prerequisites and G1 remain the implementation basis.

### Issue 113 failed network admission recovery (2026-09-21)

The owner requested correction of the remaining physical Mac findings after
PR 119. T013 fixes loss of known resource ownership after network admission
fails. Once the provider has established an owned resource set, a later
network-realization failure returns that proof as an existing partial workspace
response. Native launch retains the existing operation record and marks the
environment failed, without claiming it is ready or opening admission. Failure
while opening admission likewise retains known resources and visible partial
operation evidence. Preserve prior owned projection and registration metadata
needed for later reconciliation.

Recovery inspection keeps a partial terminal visible until it is explicitly
resolved. A successful, ownership-proven retry or stop may settle the matching
failed network attempt; unrelated and unknown outcomes remain unresolved.
Existing stop and removal commands accept a failed environment with recorded
ownership and reobserve the exact resources before mutation. No name-only
adoption, unproven deletion, automatic replay, new command, persistent field,
store, dependency or public wire contract is introduced.

This bounded correction owns the Docker provider, native runtime and existing
operation stop/removal integration, core recovery inspection, adjacent tests,
the direct host-control module/testcase clarification and existing recovery
guide/result. Accepted G1 and hard dependencies remain the entry basis. Pass
full trusted validation before implementation and at the final source revision;
preserve live user environments and use only owned fixtures for failure tests.

### Owner-approved 2026-09-13 runtime interruption recovery

After a WSL update interrupted Docker and left both retained work environments
offline, the owner explicitly authorized implementation, a tested and merged
pull request, and an updated local executable. T012 owns the bounded recovery
correction below. Existing user containers must not be removed or used for
failure injection. Existing package gate acceptance and the implemented
retained Runtime Controller operation remain the entry basis; this correction
does not claim completion of WP-021 or its provider interface work.

Ordinary default-allow primary containers use Docker's `unless-stopped` policy.
Local launch upgrades a proven-owned legacy primary in place, without changing
its immutable identity, workspace, or Codex home. Restricted primary containers
retain disabled automatic restart and require fresh local network admission.
Docker remains the authority for whether an explicitly stopped container may
restart; the Controller must never turn a stopped or absent environment into
running compute during automatic recovery.

The already enabled Runtime Controller performs bounded reconciliation of its
locally registered running default-allow environments. After a runtime restart,
it restores missing app-server and SSH readiness through the existing retained
realization, ownership checks, journal, process generations, and public keys.
Healthy services are reused. Recovery never stops or replaces running compute,
starts stopped compute, creates an environment, reads current project YAML,
copies new authentication, or overrides an existing task. A concurrent stop,
changed registration, missing compute, or unverified ownership fails closed.
The finite SSH preparation resolves the current host port when a client reconnects;
phone reconnection does not depend on a Desktop connection triggering repair.

Native launch registers Remote-only environments with the already enabled
Controller independently of the project's Radio setting. Reuse the existing
local import, native registration fences, and deterministic profile identity;
do not enable Radio or contact its Hub when Radio is disabled. Such readiness
records omit the optional Radio public key and require no private Radio route.
Existing Radio registrations retain their exact key and ingress validation.
The existing native registration fence retains an optional realization digest
so unchanged Remote-only imports reuse their profile generation and changed
configuration advances it once. Older fences remain readable; a missing digest
causes one conservative generation advance before the new fingerprint is saved.
Pending import recovery and forward environment observations preserve this
digest. This adds no catalog or control operation.

Additional owned code is `crates/spacesuit-provider-docker/src/provider.rs`,
`crates/spacesuit-provider-docker/src/runtime_control.rs`, and
`crates/spacesuit-provider-docker/src/bin/spacesuit-runtime-controller.rs`,
`crates/spacesuit-cli/src/commands/radio.rs`, the Radio relaunch guard in
`crates/spacesuit-cli/src/commands/runtime.rs`, and the existing
`crates/spacesuit-cli/src/commands/foundation/launch.rs` activation path, with
adjacent tests and `docs/operations/recovery.md`. Expected footprint is roughly
400-800 production Rust lines plus focused tests. Use the existing service loop
and bounded pending-mutation record; add no dependency, service, host daemon,
store, remote operation, or arbitrary command surface. A private pending-mode
field may distinguish service restoration from explicit compute restart and
must be readable when absent in retained records.

```gherkin
Given an owned default-allow environment was running before Docker restarted
When Docker restores it and the enabled Runtime Controller reconciles it
Then its original container workspace and Codex history remain
And authenticated SSH and the retained official Remote app-server are usable
And deliberately stopped absent foreign and restricted environments are unchanged
```

### Owner-approved 2026-09-10 Desktop project registration correction

The owner requested a fix and merged pull request for disconnected SSH
environments and the absence of their projects in Codex Desktop. This bounded
T008 slice makes successful client activation register the selected SSH alias
and `/workspace` through Desktop's existing versioned configuration importer.
Launch and recovery preserve unrelated declarations, named-session separation,
existing checkouts, active tasks, and history. Pinning tasks is not acceptance.
Registration must not relocate existing projectless tasks or rewrite Desktop's
private state. A ready SSH registration requires authenticated execution through
the exact generated alias with strict host-key verification.

This slice additionally owns `foundation/desktop_ssh.rs`,
`foundation/desktop_project.rs`, and their adjacent tests beneath
`crates/spacesuit-cli/src/commands/`, plus the existing launch/module integration
and `docs/operations/recovery.md`. Expected implementation is two bounded native
helpers, existing integration calls, and focused tests; it adds no dependency,
resident process, provider API, protocol proxy, or task/history store. The only
new retained configuration is Desktop's own versioned project declaration.
Accepted package prerequisites remain valid. Full trusted specification
validation is required before implementation; existing user containers must
remain running throughout development and verification.

### Owner-approved 2026-09-25 finite SSH preparation

The owner's requested restart correction also owns T009: a Desktop or native
SSH connection to a running retained default-allow container automatically
runs the existing local launch/recovery path,
then reaches the current provider-observed loopback SSH endpoint. This repairs
both missing exec-started services and stale published ports after a container
or Docker restart. It preserves the same retained container, checkouts, and
history when configuration is unchanged, and reuses the current app-server
instead of starting another one. Exact read-only ownership inspection precedes
activation; a stopped, removed, or mismatched container is not started or
recreated by a background SSH reconnect. Restricted connections reuse a current
native controller; missing admission still requires explicit local launch.

The owner requires the native Spacesuit executable to finish its command work
and exit instead of remaining in the SSH transport. The generated OpenSSH alias
runs a finite `__ssh-prepare` command through `Match exec`, then reads the current
endpoint from an owned SSH include and connects directly. OpenSSH owns the
connection; Spacesuit neither forwards its bytes nor stays alive with it. The
owner explicitly permits the same preparation during SSH settings inspection,
including `ssh -G`. This does not authorize mutations from read-only Spacesuit
commands. Preparation failure must prevent use of a stale saved endpoint.

The November 19 owner amendment covers simultaneous settings lookups for a
healthy SSH alias. Reads of intact runtime settings may overlap. Publication,
removal and recovery of interrupted replacements require exclusive access.

The selected project root, project identity, named session and environment ID
retain their encoded selector in the owned SSH configuration. Preparation uses
current saved project configuration and the existing ownership/admission checks.
The additional include contains only the existing endpoint and SSH options;
it is published and retired with the owned registration. Normal local launch
refreshes existing aliases during upgrade. Existing connected sessions are not
terminated by configuration publication and must close before an old loaded
native executable can be removed on Windows.

Codex Desktop is an optional client, never a runtime dependency. Default-allow
environments continue running without it or a native Spacesuit process. T012's
existing server-side Runtime Controller restores retained services independently
of client preparation. This correction does not replace that recovery with an
SSH-triggered prerequisite or claim that ordinary container startup itself
restores services. The existing native strong-network controller remains required
only for its accepted restricted-network lifetime.

This bounded correction renames `foundation/ssh_connect.rs` to
`foundation/ssh_prepare.rs` and owns the existing SSH registration, command/module
registration, and launch selector references, with adjacent tests and the recovery
guide. It adds no service, resident proxy, listener, dependency, public interface,
or state store. One small per-alias SSH include is the only additional runtime
artifact. Accepted prerequisites remain the basis; trusted specification validation
precedes implementation and final package checks precede publication.

### Owner-requested 2026-12-23 installed SSH executable correction

T009 also covers launches from temporary builds. Generated SSH preparation
and Kubernetes proxy commands must use the installed Spacesuit entry point
and remain usable after the launching worktree is removed. This changes only
native command selection in the existing SSH registration and its tests.

### Owner-requested 2026-09-10 client continuity correction

The owner requires switching between Desktop, Remote, Slack, and the official
CLI while continuing the same task. T010 corrects existing Radio discovery and
resume behavior: the authorized selected environment's bounded catalog includes
tasks from every working directory and client source. Existing route, owner,
environment, generation, and thread identity checks remain authoritative.
Reading, resuming, continuing, or forking an existing task preserves its
app-server working directory and effective model, reasoning, approval, and
sandbox settings unless the user explicitly changes them. New Radio tasks keep
the existing selected workspace and permission defaults.

This bounded correction additionally owns
`crates/spacesuit-radio/src/driver.rs`, its adjacent tests, and the directly
affected continuity steps in `TC-ACC-RADIO-001`. Inspect the official native CLI
resume behavior against a disposable retained task; amend only the already
owned native-client argument integration if a forced default is proven to
override an existing task. No new module boundary, driver, route operation,
project catalog, task store, or synchronization process is authorized.
Desktop's supported project importer remains the registration boundary;
upstream projectless-task grouping limitations must be reported accurately.
Full trusted specification validation precedes implementation.

### Owner-approved 2026-09-10 Remote project registration

The owner explicitly approved automatic Remote project registration. T011 adds
one bounded launch-time operation through the existing native Remote bootstrap
connection to the exact running app-server. Before ready output or pairing,
list its official projects and ensure one project whose sole root is
`/workspace`. Preserve an existing project's identity and name. If absent,
create it with the selected project/session label and a stable environment
idempotency key. The upstream project store remains the data of record; no
local project catalog or task assignment store is introduced.

This operation additionally owns the existing `commands/remote.rs`, the narrow
active-environment integration in `commands/runtime.rs`, and the launch call.
It reuses the existing bounded `app_server_requests` connection, dependency,
and authentication path. Expected footprint is one bounded helper with adjacent
tests and two integration calls, with no new process, module, transport, or
retained storage. The native Radio thread driver remains exclusively in the
Hub. This approved bootstrap operation never starts, resumes, moves, or edits
tasks. Desktop's supported importer remains its independent project boundary.
The existing session contract is clarified to distinguish the Radio driver
from native Remote bootstrap; its wire definitions and Hub placement are
unchanged. Full trusted validation precedes implementation.

### Owner-approved 2026-09-09 authentication activation correction

The owner requested a fix, pull request, and merge for authentication refresh
leaving the running Codex process on its cached account. The owner separately
approved the bounded coordinated restart across the existing launch, private
network-controller, and client transport code for both normal and restricted
networking. This amendment implements AC-9 of
`FR-HOST-CONTROL-006-OPERATIONS` and the direct authentication-refresh slice of
`TC-ACC-HOST-CONTROL-001`. Existing dependency and gate acceptance remains the
entry basis; this correction does not claim renewed platform qualification.

For this correction only, the package additionally owns the necessary edits in
`crates/spacesuit-cli/src/commands/runtime.rs`,
`crates/spacesuit-cli/src/commands/foundation/launch.rs`,
`crates/spacesuit-cli/src/commands/foundation/controller.rs`,
`crates/spacesuit-cli/src/commands/foundation/mod.rs`, and
`crates/spacesuit-provider-docker/src/tunnel.rs`. These edits reopen an exact
ready context, stop its app-server, reuse client registration, and retarget the
existing native tunnel. No other lifecycle behavior or ownership is changed.

The owner additionally approved correcting the two provider defects exposed by
the live refresh checks, while preserving the requirements' intent. This
correction also owns `crates/spacesuit-provider-docker/src/provider.rs`: retain
the exact supervisor and stdin-disconnect checks, create restricted primary
containers through the existing direct Docker path, and wait for verified
app-server/proxy shutdown before publishing authentication. Compose remains
the project-image authority and Dev Containers must reuse the same primary.
No new provider API, service, store, or weaker admission path is introduced.

### Owner-approved 2026-09-09 identical-authentication shortcut

The owner requested that explicit refresh be a no-op when the captured source
is byte-for-byte identical to the current owned authentication target. Compare
the complete opaque files before quiescence or publication, including when the
source file metadata has changed. An exact match returns `unchanged: true` and
`codexRestarted: false` without changing authentication, process generations,
client connections, registrations, admission, or durable state. A previous
source-version match or matching account alone is insufficient: Codex may
have renewed the target independently. A different token or account continues
through the accepted coordinated replacement path. Missing targets require
publication; unsafe or unverifiable comparisons fail without lifecycle changes.

This bounded T006 amendment additionally owns two read-only snapshot accessors
in `crates/spacesuit-core/src/projections/contract.rs` and a comparison helper
in the existing Docker provider. It adds no wire contract, credential store,
credential fingerprint, account parser, persistent component, or dependency.

### Owner-approved 2026-09-09 deletion and reconnect correction

The owner selected container-local storage as the default with configurable
persistence, and required scope-explicit settings. The top-level `storage`
object names `workspace` and `codex_home` separately; each accepts `container`
(default) or `volume`. Workspace covers all of `/workspace`, including Git,
edits, and worktrees beneath that root. Codex home covers the complete
environment `~/.codex`, including history, sessions, and any worktrees there.
Other paths, including `/tmp`, remain container-local. Container-local state
is deleted immediately with its project container/group in Docker Desktop or
OrbStack; volume-backed scopes survive and reattach. A removed checkout is
reacquired from the current configured remote ref. Ordinary stop/start and
reconnect preserve acknowledged workspace and Codex state in every selection.

Every managed connection loads current project configuration and eligible
source snapshots. Current Codex settings govern the native client invocation
as well as the environment app-server. Configuration changes that require
compute replacement preserve the checkout and Codex history; changing the
repository/ref alone never resets an existing checkout. New copied/generated
input declarations replace their exact owned targets on reconnect, including
removal of formerly declared targets. No source failure may erase a prior
complete target or report an unapplied configuration as current.

This correction owns the directly affected configuration parsing and schemas,
native-client argument construction, launch/controller reconciliation, Docker
provider storage and resource records, initialization Compose template, and
their adjacent tests and existing configuration/operations documentation.
`ADR-024` records the storage decision and migration boundaries. Existing
module ownership and accepted entry dependencies remain unchanged. The
amendment authorizes implementation after full trusted specification
validation; it does not claim unrun macOS or release qualification.

### Issue 113 mutable Codex configuration and recovery replay (2026-09-22)

Codex maintains runtime content in its own configuration file, including
upstream plugin/marketplace state. When the authored project configuration and
eligible source snapshots are unchanged, those runtime edits must not restart
healthy compute, the app-server or the strong-network controller. Continue to
verify the exact configuration target's regular-file shape, user ownership and
permissions. Other projected targets retain their content checks; removal
preflights retain exact prior-content checks for every target. A changed project
document or source still follows the existing refresh/activation path.

Use the existing private controller replacement path for native version 1.9.
Complete the existing failed-network-start acceptance replay and make its first
failure identify the actual returned error. No new public contract, field,
parser dependency, process or store is needed. This correction implements the
owner's standing direction to preserve mutable Codex state and eliminate
unnecessary mismatch-driven failures.

### Goals

- Make every environment understandable, recoverable, exportable, and safely
  cleanable without source inspection or risk to unrelated or durable data.
- Ship the native `list`, `stop`, `sync`, `auth status`, and `auth refresh`
  operations documented for ordinary project use. They consume the same typed
  lifecycle and projection primitives as create/reuse and never prompt for a
  token or infer ambient authority.
- Deliver only through the frozen module specifications and interfaces listed in this package.
- Produce automated, real-platform, secret-free evidence for the exact package cells and gate contributions named below.

### Non-goals

- Automatic diagnostic upload or a second host-controller self-updater.
- Cleanup based on names/labels without immutable ownership proof.
- Treating credentials, prompts, model output, or project file content as observability data.

## Stakeholders and actors

- Product owner and gate approver: `@emyhrer`
- Package implementer and reviewers
- Developers using native macOS and Windows hosts
- Official native Codex client and environment app-server/runtime where applicable
- Selected Docker provider and kubeconfig projection where applicable

## User journeys and scenarios (source of truth for E2E behavior)

### Scenario 1: Operations recovery update and cleanup succeeds

```gherkin
Given WP-002, WP-003, WP-005, and WP-008 are complete and G1 is accepted
When doctor/status/inspect/logs/diagnostics/recovery/export/GC provide exact safe outcomes and preserve every unselected durable and unowned resource
Then the package records a successful outcome without broadening any frozen contract
And every declared test and required package cell produces reviewable evidence
And host-control launch performs no package update lookup download installation or migration
```

### Scenario 2: Required behavior fails or is unverifiable

```gherkin
Given the package is collecting evidence for G4
When a fault loses acknowledged work, diagnostics leak content, logs exceed caps, cleanup crosses ownership/scope, or host control mutates the installed package
Then the package records a failed or blocked contribution without weakening the resolved plan
And no dependent package or contributed gate is unlocked
```

## Requirements (mandatory)

### Functional and quality requirements

- `FR-HOST-CONTROL-002-LIFECYCLE`
- `FR-HOST-CONTROL-003-OWNERSHIP`
- `FR-HOST-CONTROL-004-DURABILITY`
- `FR-HOST-CONTROL-006-OPERATIONS`
- `FR-PROJECTIONS-005-REFRESH`
- `FR-WORKSPACE-003-DURABILITY`
- `HLR-PLATFORM-005`
- `HLR-PLATFORM-006`
- `NFR-PLATFORM-OPS-001`
- `NFR-PLATFORM-OPS-002`
- `NFR-PLATFORM-OPS-003`
- `NFR-PLATFORM-PERF-001`
- `NFR-PLATFORM-PERF-002`
- `NFR-PLATFORM-PRIV-001`
- `NFR-PLATFORM-REL-001`
- `NFR-PLATFORM-REL-002`
- `NFR-PLATFORM-SEC-001`
- `NFR-PLATFORM-SEC-002`

### Data requirements

- Exclusively owned implementation, documentation, and evidence surfaces:
  `crates/spacesuit-provider-docker/src/bin/spacesuit-runtime-controller.rs`,
  `crates/spacesuit-core/src/operations/**`,
  `crates/spacesuit-cli/src/commands/extensions/operations/**`,
  `crates/spacesuit-radio/src/driver.rs`,
  `crates/spacesuit-cli/src/commands/remote.rs`,
  `crates/spacesuit-cli/src/commands/radio.rs`,
  `crates/spacesuit-cli/src/commands/runtime.rs`,
  `crates/spacesuit-cli/src/commands/foundation/launch.rs`,
  `crates/spacesuit-cli/src/commands/foundation/controller.rs`,
  `crates/spacesuit-cli/src/commands/foundation/mod.rs`,
  `crates/spacesuit-cli/src/commands/foundation/desktop_ssh.rs`,
  `crates/spacesuit-cli/src/commands/foundation/desktop_project.rs`,
  `crates/spacesuit-cli/src/commands/foundation/ssh_connect.rs`,
  `crates/spacesuit-cli/src/commands/mod.rs`,
  `crates/spacesuit-provider-docker/src/tunnel.rs`,
  `crates/spacesuit-provider-docker/src/provider.rs`,
  `crates/spacesuit-core/src/projections/contract.rs`,
  `crates/spacesuit-core/src/configuration/document.rs`,
  `crates/spacesuit-core/src/configuration/project.rs`,
  `crates/spacesuit-core/src/configuration/mod.rs`,
  `crates/spacesuit-core/src/configuration/plan.rs`,
  `crates/spacesuit-core/src/host_control/init.rs`,
  `crates/spacesuit-cli/src/commands/foundation/native_client.rs`,
  `crates/spacesuit-provider-docker/src/contract.rs`,
  `crates/spacesuit-provider-docker/src/lib.rs`,
  `crates/spacesuit-provider-docker/src/runtime_control.rs`,
  `crates/spacesuit-provider-docker/tests/docker_foundation_smoke.rs`,
  `schemas/spacesuit.project.schema.json`, `schemas/spacesuit.schema.json`,
  `.devcontainer/spacesuit.example.yaml`,
  `docs/reference/configuration.md`,
  `docs/operations/cleanup.md`, `docs/operations/doctor-and-diagnostics.md`,
  `docs/operations/recovery.md`, `docs/operations/troubleshooting.md`,
  `docs/operations/update-and-rollback.md`, `docs/reference/state-and-files.md`,
  `spec/reports/work-packages/WP-016/**`, `spec/reports/gates/G4/**`.
- This package registers commands through its owned `crates/spacesuit-cli/src/commands/extensions/operations/**` surface and may make only the bounded additive Rust integration edits defined in the work-package registry; it cannot refactor or change behavior owned by WP-002 or WP-003.
- Direct Rust tests live beside the behavior they exercise or in an existing integration-test root. This package creates no evidence runner, package verifier, generated result corpus, parallel state store, or test-only runtime component.
- State and evidence use versioned typed contracts; secret values and user content never enter test reports.
- Retention follows the applicable durability, log, diagnostic, and release-evidence contracts.
- The owner-approved 2026-08-26 correction removes the nonfunctional
  host-controller self-update family from `FR-HOST-CONTROL-006-OPERATIONS`,
  `SPEC-HOST-CONTROL-001-OPERATIONS`,
  `IFC-HOST-CONTROL-OPERATIONS-001`,
  `IFC-CONFIGURATION-POLICY-PLAN-001`, and `ADR-010`; platform packaging remains
  the sole native update and rollback path.
- Every restart, restore, rollback, migration, or provider recovery that may create or change a local network namespace first closes workload and credential gates, invalidates the prior admission binding, and obtains a fresh namespace-bound open decision before resuming work.

### Error handling requirements

- A missing hard dependency or entry-gate report yields `blocked`; a failed, skipped, or unverifiable criterion blocks this package contribution to G4.
- Unsupported provider behavior is diagnosed before credential-bearing work and is never approximated.
- Partial mutations are reconciled through exact ownership and journal receipts.

## Dependencies and constraints

### Hard work-package dependencies

- `WP-002`
- `WP-003`
- `WP-005`
- `WP-008`

### Entry gates

- `G1` must be accepted before this package starts.

### Gate contributions

- `G4` consumes this package evidence; `G4` is not an entry prerequisite for this package.

### Required cells and evidence scope

- Run the bounded provider-neutral and available local-runtime failure,
  restart, export, diagnostics, cleanup, and recovery slices, plus the negative
  proof that host-control launch performs no package update work.
  Full platform replay belongs to WP-014, WP-015, and G9; provider-specific
  replay belongs to WP-011 and WP-012.
- On native Windows, exercise `list`, `stop`, `sync`, `auth status`, and
  `auth refresh` against a real project with copied/generated/environment/mount/
  Git/instruction/skill/Codex-auth projections. Prove atomic update,
  prior-target preservation, exact lifecycle state, and no token prompt or
  ambient-source fallback.
- For every restricted-network local restart, restore, rollback, and namespace-changing recovery, prove the old admission record cannot reopen a gate, autonomous restart stays disabled, and a fresh nonce, removed helper, final authority inspection, and current denial probes are required before resume.
- Diagnostic negatives seed full process-environment listings and
  cross-platform core/crash artifacts on host, local-runtime, and Kubernetes
  inspection surfaces and prove previews/bundles never request, open, read, or
  retain them even after ordinary consent.
- A later provider package replays shared suites on its own origins; an earlier package never claims evidence for a provider that does not yet exist.
- One branch, worktree, issue, and pull request are used for this package.

## Open questions

- None. A newly discovered choice that changes scope, security, platform support, interfaces, ownership, or acceptance behavior requires a planning change before implementation continues.

## Acceptance evidence

### Direct TESTCASE automation obligations

- `TC-ACC-HOST-CONTROL-001`
- `TC-ACC-PROJECTIONS-001`
- `TC-CON-HOST-CONTROL-001`
- `TC-CON-PLATFORM-001`
- `TC-PERF-PLATFORM-002`
- `TC-SEC-PLATFORM-005`
- `TC-SEC-PLATFORM-007`

### Reused TESTCASE evidence

- `TC-ACC-CODEX-001` is owned by `WP-001`. Its accepted package result is a dependency input; this package does not rerun or copy that test corpus.
- `TC-ACC-WORKSPACE-001` is owned by `WP-005`. Its accepted package result is a dependency input; this package does not rerun or copy that test corpus.
- `TC-SEC-PLATFORM-009` is owned by `WP-001`. Its accepted package result is a dependency input; this package does not rerun or copy that test corpus.

### Acceptance commands

All commands use only repository files created by this package or inherited from completed hard dependencies.

```text
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

Record one concise secret-free Markdown result from the commands above. Gate owners may summarize completed prerequisite results; no raw-result corpus or generated report hierarchy is required.

## Spec delta

## ADDED

- WP-016 owned implementation, fixtures, package-local automation, package report, owned documentation synchronization, and declared gate contributions for the requirement and interface IDs above.

## MODIFIED

- Live auth following and explicit write authority amend
  `FR-HOST-CONTROL-006-OPERATIONS`, `FR-HOST-CONTROL-010-RUNTIME-LAUNCH`,
  `FR-PROJECTIONS-004-SECRETS`, `FR-BACKEND-KUBERNETES-003-INPUTS`,
  `IFC-HOST-CONTROL-OPERATIONS-001`, `IFC-CONFIGURATION-POLICY-PLAN-001`,
  `IFC-PROJECTIONS-MATERIALIZATION-001`, `IFC-BACKEND-DOCKER-PROVIDER-001`,
  `SPEC-HOST-CONTROL-001-OPERATIONS`, `SPEC-PROJECTIONS-001-MATERIALIZATION`,
  `SPEC-BACKEND-KUBERNETES-001-HOSTING`, `TC-ACC-HOST-CONTROL-001`,
  `ADR-009` and `ARC-SYS-0001`.

- `FR-HOST-CONTROL-006-OPERATIONS`, `SPEC-HOST-CONTROL-001-OPERATIONS` and
  `TC-ACC-HOST-CONTROL-001`: finite native SSH preparation, permitted selected
  settings preparation, direct transport and client-independent runtime recovery.
- `FR-HOST-CONTROL-004-DURABILITY`, `SPEC-HOST-CONTROL-001-OPERATIONS` and
  `TC-ACC-HOST-CONTROL-001`: include owned native client registration cleanup,
  including the environment's own SSH key pair and pinned host key, in full
  removal, with retry and preservation boundaries and explicit Desktop cache
  limitations.
- `SPEC-HOST-CONTROL-001-OPERATIONS` and `TC-CON-HOST-CONTROL-001`: clarify retention of known partial resource proof and ownership-proven retry/stop/removal for the issue 113 correction.
- Package-local automation is added only for the direct obligations: TC-ACC-HOST-CONTROL-001, TC-CON-HOST-CONTROL-001, TC-CON-PLATFORM-001, TC-PERF-PLATFORM-002, TC-SEC-PLATFORM-005, TC-SEC-PLATFORM-007. Other canonical TESTCASE linkage remains with WP-017.
- Predecessor TESTCASE artifacts and reports remain unchanged; this package records only its direct test outcomes.
- The owner-approved package-update ownership correction and the bounded
  2026-09-09 authentication activation correction are the canonical behavior
  changes authorized by this implementation package.

## REMOVED

- The duplicate host-controller update/rollback command and contract family;
  verified native packages and their transactional setup remain unchanged.
