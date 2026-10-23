---
type: feature-plan
feature_id: '006'
title: Interactive Codex foundation
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-24'
spec_ref: spec/work-packages/006-interactive-codex/spec.md
requirements_impacted:
- FR-CODEX-001-PAIR
- FR-CODEX-002-REMOTE
- FR-CODEX-003-INTERACTIVE
- FR-CODEX-005-TRANSPORT
- HLR-PLATFORM-002
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
interfaces_touched: [IFC-CODEX-SESSION-001, IFC-HOST-CONTROL-OPERATIONS-001]
risk_level: high
rollout_strategy: staged
---

# Implementation plan: Interactive Codex foundation

## 2026-09-24 managed updater correction

Follow-up from checkpoint G: root cannot read another UID's executable links
with the accepted dropped-capability policy. Replace that false-quiescence
probe with the existing process table's observable official Codex executable
names, including the kernel's shortened helper names. A matching live process
only vetoes an update; it supplies no ownership or mutation authority. Ignore
exited zombies and reject a failed observation. Reuse one guard for preflight
and in the updater, including immediately before publication. Preserve all
existing package-integrity and ownership checks. Verify active developer-owned
Codex under dropped capabilities, late activity during preparation, clean
deferral, stopped-process retry and the resulting usable official runtime.
The footprint remains the existing provider file, adjacent tests and direct
test intent/evidence; use one disposable local container for the guard probe.

Bring the existing updater's exact core and core-plus-voice archive inventories
and executable modes into agreement with WP-004's accepted image build. Reject
missing, duplicate, unexpected and non-regular members before extraction;
verify package metadata and reported version before the atomic active-link
switch. Distinguish an observed pre-publication rejection from a transport loss
or uncertain publication using existing provider result types. Preserve and
report the valid current runtime when an automatic update is deferred. Cleanup
makes only owned inactive package/staging directories writable before removing
them, so it works with all container capabilities dropped.

For retained configuration refresh, use the provider's existing owned process
discovery before stopping that process. Keep exact container, runtime, socket
and process checks; do not guess from a stale saved generation. Reconcile an
older interrupted update only when its full recorded intent matches this
retry and fresh inspection proves the previous package remains active and
quiescent. Require a later exact owned-container stop receipt to prove that an
abandoned updater cannot still publish. Save a newly observed process generation
before stopping it. Use the existing append-only journal; unrelated uncertainty
remains. When an official client connects through a managed socket alias,
resolve that alias in the existing kernel observation and check it again after
the snapshot. Continue proving executable, UID, PID lifetime and reciprocal
socket inodes against the exact listener; path spelling is not process identity.

Add adjacent regression tests for deferral and exact interrupted-intent matching.
Exercise the real updater script with both accepted layouts, malformed archives,
failure before publication versus uncertain effects and owned cleanup under
dropped capabilities. Verify refreshed process observations and the official
package in the existing disposable Windows environment, then prove ordinary
launch, retained data and owned cleanup. Run the package Cargo commands and
full trusted specification validation. Keep only concise evidence and remove
task-owned package/test resources. The production footprint is two existing
Rust files; no interface, dependency, store or persistent component is added.

## 2026-09-23 managed Remote resume correction

Remove the unconditional permission override in the existing Docker provider's
native Remote invocation. Do not special-case command arguments: interactive
`/resume` uses the same initial client options. Source-qualify the official
0.155.1 startup and interactive resume checks, then exercise the public managed
connection using that native client against one disposable local environment.
Verify new task, explicit resume, interactive resume, fork, saved permissions,
active-work continuity and a subsequent result. Record the exact native/runtime
versions and distinguish Windows evidence from the owner's physical Mac cell.
Retain the existing outer policy and user argument handling. Run the package
Cargo checks and trusted specification validation. Remove only the disposable
environment and qualification artifacts; leave the owner's existing work alone.
The footprint is one existing production Rust file and directly affected
canonical artifacts. There is no new runtime component or migration; rollback
uses the previous native Spacesuit package.

## 2026-09-21 retained-runtime correction

Remove whole-container diff collection from image and updated-runtime
inspection in the existing Docker provider. Preserve direct active-package
checks and the existing updater's verified download, quiescence and atomic
installation. Add adjacent tests for the image package, newer managed
packages and inconsistent runtime metadata. Rebuild the native executable
and retry the owner's retained unrelated-project container without replacing compute
or workspace. Record the actual reconnect outcome and any later failure
separately. This is a deletion of unnecessary work, with no replacement
scanner, new store, dependency or interface. Rollback uses the previous
native package; no environment migration is required.

## 2026-09-09 bounded correction

Reproduce installed-client discovery using the invoking terminal's actual
environment and observe the official native TUI through the existing Remote
transport. Correct only the proven discovery or transport defect in the
existing native-client and tunnel modules. Version observation must be bounded
and its failure must remain distinguishable from no executable on PATH.
Preserve configuration-home, user-profile, application-data, and temporary
directory variables in native probes and the TUI. Inspect enabled host MCP
names with the installed CLI, then supply an invocation-only configuration
table whose entries disable host startup expectations. An empty table would
merge without clearing those expectations; naming entries is necessary.
Source-qualify that Remote start/resume/fork omit these overrides from the
environment configuration and prove the environment MCP tools remain ready.
The added CLI inspection uses `-c features.plugins=false` only for the list
command, excluding plugin contributions that are not in the native TUI's
config-backed expectation set. The TUI keeps its plugin settings. Inspection
has a ten-second deadline and one-MiB aggregate output cap, uses existing child
supervision, extracts only names/enabled fields, and clears captured buffers
without saving or displaying raw configuration. Bound the list to 256 entries,
names to 256 ASCII bytes in the official name alphabet, and the generated
override to 16 KiB. Inspect from the same project directory as the native TUI.
Use focused adjacent Rust tests and a native Windows connection/reconnection
journey that reaches interactive readiness with the required MCP startup
notifications. Run full package Cargo and trusted specification validation.
Retain only concise outcomes in the existing package result; no raw frames or
user credentials enter diagnostic output. Temporary diagnostic instrumentation
is removed before review. The expected footprint is two existing Rust files,
the existing Codex boundary guide, and directly affected canonical artifacts;
the only added process is that bounded, short-lived native CLI inspection.
There is no new service, store, runtime artifact, interface, or dependency.

## Smallest coherent vertical slice

1. Bind the existing Codex interface fingerprint and implement only the typed
   Rust values needed to prove image runtime identity, observed client
   identity, compatibility, one app-server process, Remote transport, and a
   session handle.
2. Verify the baked Linux release/digest from immutable image metadata.
   Discover the installed official native client locally, record both
   identities, and use initialization plus required operations—not release
   equality—as the compatibility decision. Perform no normal-path release
   lookup or native-client download.
3. Extend the WP-005 Docker adapter only with verified image inspection,
   detached app-server start/inspect/stop, and an interactive stdio connector.
   Every operation first revalidates the recorded primary-container ownership.
4. Start the official app-server on one controller-owned Unix socket. Serve an
   authenticated host-loopback WebSocket only for the lifetime of the native
   Remote client and bridge it to upstream's official Unix-socket proxy.
5. Launch the installed official native TUI with protected Remote arguments and
   `/workspace`; preserve all other literal arguments. Keep compatibility
   pass-through unless the explicit handshake/content rule proves a
   schema-qualified path conversion is required.
6. Exercise the boundary with unit tests and one native Windows Docker smoke,
   including same-version, ordinary cross-version, and required-operation
   failure cases. Record only outcomes and timings, then remove exact
   test-owned resources.
7. Exercise the generated `.devcontainer/devcontainer.json` with the actual
   VS Code Dev Containers workflow. Its host initialization calls
   `spacesuit launch`; native `launch`, native `launch --connect`, and Reopen in Container
   must reuse the same primary container, `/workspace`, runtime user, resolved
   plan, and durable state. A second development container is a failure.

## Verification

- Contract tests live beside the Rust implementation and validate canonical
  examples; no separate runner or fixture framework is introduced.
- Negative tests cover unsupported cells, contradictory or corrupt image
  identity, unavailable native clients, protected arguments, unowned containers,
  second/ambiguous servers, public binding, missing/wrong auth, incompatible
  paths, and host fallback.
- The Docker smoke proves one app-server process, one Unix socket, initialize,
  Remote connection, ordinary reconnect, exact placement, no container port,
  exact Dev Containers reuse/reopen, and exact owned cleanup. It does not
  require credentials, model traffic, or a public network.
- Ordinary Cargo checks run locally. One post-merge two-cell quick Mac Cargo
  workflow is the only hosted Mac use in this package.

## Completion boundary

WP-006 completes when this first production interactive boundary, actual VS
Code Dev Containers entry, and Windows smoke pass. Desktop production SSH, authentication delivery, online
model use, headless mode, network enforcement, Radio, full performance
distributions, broad platform matrices, and release qualification remain with
their named packages.
