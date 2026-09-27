---
type: feature-tasks
feature_id: '024'
title: Dependency-ordered runtime-owned launch implementation
status: review
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-09-26'
plan_ref: spec/work-packages/024-runtime-owned-launch/plan.md
---

# Implementation tasks

The owner authorized full implementation and testing of PR #165 on 2026-09-26.
T001 is complete: acceptance and contract activation are recorded, and the
trusted full bootstrap passed on `2308be5ef9dace4fd2d266cce7ae0f32dda0087d`
(exit 0, 345355 ms). T002's native extraction and regression checks are complete;
T003 is in progress; T004-T008 remain pending. Work sequentially on one WP-024 branch; each task should be a
reviewable commit with its relevant tests. Design evidence does not check off
implemented behavior.

### T001 - Accept and activate the bounded contract

- Depends on: []
- Impacts:
  - Architecture: [ADR-025]
  - Requirements: [FR-HOST-CONTROL-010-RUNTIME-LAUNCH]
  - Tests: [TC-CON-HOST-CONTROL-003, TC-SEC-HOST-CONTROL-001]
- Steps:
  1. Present concrete decisions: Controller-retained prepared inputs/credentials,
     default-on publication setting, prepared-image remote launch, explicit
     host-dependent modes, single-owner migration, and the two-stage networking
     boundary. Record owner acceptance of this exact scope. Do not infer acceptance
     of all details from permission to investigate.
     The 2026-09-26 mount/auth amendment is already owner-approved: writable
     mounts, engine-accessible runtime bindings, live/copy auth with live default,
     a small file check and deferred Kubernetes shared storage. Do not ask again.
  2. Promote the directly affected canonical contracts listed in `plan.md` and
     consolidate the draft schema into the existing canonical interface. No
     duplicated live contract. Preserve historical package evidence.
  3. Run full trusted validation against the accepted base. Mark implementation
     eligible only after this passes and the owner decision is recorded.
- Definition of done:
  - Owner acceptance of the exact bounded contract is recorded; directly affected artifacts are activated and full trusted validation passes before implementation starts.

Coverage: ADR-025, FR-HOST-CONTROL-010-RUNTIME-LAUNCH, all proposed interfaces and TM-HOST-CONTROL-001; cases C01-C12 and S01-S10.

### T002 - Extract one lifecycle without changing placement

Progress: moved provider-call terminal journaling from the CLI into the existing
core backend facade, with explicit caller identity and clock. The native CLI
uses that shared step. Four focused facade tests pass, including persisted
intent-before-effect and uncertain-result reopening. Exact cleanup now uses
core authorization/state transitions and shared Docker effects with explicit
state, resources, journal, operation identity and clock; the caller commits
the returned state. Command-level equivalence and interrupted-removal replay
pass. Native activation no longer changes process cwd; image resolution takes
an explicit directory and activation selects the store held by its existing
environment-set lock. Native default-allow creation now calls shared workspace
ensure/start effects; app-server inspection/start and generation recovery also
use shared provider functions, including Codex inspection, live-process reuse
and ordered projection/context/managed-policy materialization. The local Docker workspace regression passes
through shared creation and exact removal, including stop/restart persistence.
The app-server Docker regression also passes shared service startup and reuse
after journal reopening, preserving the same PID across authenticated connects.
Host projection/auth capture now returns one private prepared input result;
native image preparation is separate and still runs at its original point in
activation. The full CLI suite passes (159 command tests and 8 setup tests,
4 existing live fixtures ignored). This does not yet move lifecycle ownership.
Changed-input service reconciliation, Docker state construction and compute/session
reuse decisions now also live in the shared provider. The live service regression
proves that failed state persistence prevents stop and publication, while unchanged
inputs preserve the running process. Provider, CLI and network regressions pass.
The shared prepared-workspace entry point now composes creation/start and input
materialization, accepting native-admitted strong resources through the existing
network adapter. A real Docker test captures a canary, removes its host source,
and verifies the published bytes plus existing stop/restart/cleanup behavior.
This completes T002's native extraction and effect regression checks. Controller
placement and the full two-caller I02 comparison remain T004/T005 evidence;
they cannot run before those consumers exist and are not claimed passed here.

- Depends on: [T001]
- Impacts:
  - Specifications: [SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH]
  - Interfaces: [IFC-BACKEND-DOCKER-PROVIDER-001]
  - Tests: [TC-INT-HOST-CONTROL-001, TC-CON-HOST-CONTROL-003]
- Steps:
  1. Separate native capture/build/client setup from launch and exact removal.
     Put neutral transitions/store interfaces in core and Docker effects in the
     existing provider. Replace implicit current directory/current-user state
     with explicit operation inputs. Existing local paths call this code first.
  2. Preserve strong native enforcement and heartbeat lifetime. No new resident
     process, crate or dependency. No duplicated launch function for remote use.
- Definition of done:
  - current local lifecycle/cleanup/client/network tests pass, plus equivalence tests proving the extracted implementation's real effects.

Coverage: R04,R05,R07,R08,R11; SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH; IFC-BACKEND-DOCKER-PROVIDER-001; cases I02,I07,I08,C11,C12.

### T003 - Publish runtime-owned project inputs

Progress: the default-on registration preference now survives public parsing and
internal normalization, with a typed consumer accessor. The first two C01 tests
in `runtime_launch_contract` check defaults, explicit false, invalid types and
unchanged Radio/auth enablement. Private begin/write/abort publication now uses
the existing Controller store and ownership-scoped input directories. It reserves
bounded storage, verifies completed object digests, rejects changed duplicate
chunks and crossed scopes, and recovers partial uploads and interrupted aborts.
Cleanup failures remain visible for that publication without blocking unrelated
Controller work. A private normalized-configuration value now reuses the current
schema/semantic checks without host-file reads or resolved secret export. Typed
runtime input/live-binding references enforce scope and exact declared target
access while preserving the selected engine's source representation.
Core commit now validates typed definition/delivery metadata and every declared
completed object before atomically storing the latest pointer and commit receipt.
It checks projection-owned targets, object/consumer scope and live-binding access;
changed concurrent publication conflicts, identical publication retains its
revision, and launch-only publication preserves an existing latest pointer.
Restart, failed-write, credential-change and missing-prior-input repair checks
pass. An uncertain state replacement prevents further store mutations until
reopening, preserving the possibly committed receipt.
The four publication operations now use the existing private admin transport
and Docker service dispatch, preserving their canonical flat wire shape and
excluding them from both public request unions. Framed dispatch/reopen checks
pass with synthetic inputs; request buffers are zeroed on drop. Extra fields on
the no-argument quota query now fail closed without changing its valid wire form.
Conversion of native prepared inputs now produces a validated private definition
and bounded upload chunks without reopening host sources. It retains exact live
bindings, separate credential consumers and context delivery, and regenerates
managed Codex policy from the retained configuration. Synthetic capture/upload/
commit/reopen and interrupted-upload retry checks pass. Empty files, environment
values and context remain explicit zero-byte inputs in the private definition;
successfully captured empty trees and explicitly optional absence are retained
without weakening required-source checks. Existing per-file/environment limits,
generated-file targets and environment text validity are checked before commit.
The Controller can now restore prepared inputs from an exact committed
publication into the existing materializer types, independent of later latest
pointer changes or copied host sources. Restoration preserves scoped auth,
context/environment identities, empty captures and portable live-source identity;
staged, crossed, missing inputs and unrelated plans are rejected. Provider
execution integration and replacement-time input collection remain pending;
native command publication is described below. Public auth expansion now selects live by default, with explicit
copy and retained normalized copy grants preserved. Native preparation binds
only the live auth file; publication stores its binding without credential bytes.
Launch/refresh check the selected live file without copying over it; the binding
identity check uses one short-lived network-disabled metadata probe, never a
resident service. The Windows canary proves propagation, write-back, RO denial,
copy-write refusal and cleanup; source replacement remained live on this host.
Runtime-owned delivery, full adoption and physical Mac semantics remain unverified.
Private explicit unregister now records its exact owned input set and removes
the latest pointer before cleanup. Restart resumes that set; replay cannot remove
a later registration. Retained environment/pending-operation and unfinished-upload
guards prevent implicit purge. Terminal history does not block unregister.
Three fixture cycles preserve live source bytes, other projects and unexpected
files. Collected payloads release quota while immutable receipts remain bounded;
an admitted lifecycle mutation retains its terminal receipt slot. Private admin
dispatch and public-transport rejection pass. Applied-reference release in
runtime execution still remains pending.
Native `project register/status/unregister` commands now use the same private
admin transport. Register prepares the project/image without allocating an
environment; native launch publishes the same captured inputs before handing
credentials to its provider. The selected engine is passed explicitly throughout.
A disabled Controller remains local-only, and an unavailable enabled Controller
is not implicitly started. Failed publication does not prevent connecting to
proven healthy retained work; it remains required before lifecycle mutation.
The command-flow fixtures verify initial and identical publication, opt-out and
explicit update, failed-upload cleanup, lost commit acknowledgement and crossed
receipt rejection. Status is metadata-only and retains no operation receipt.
Host-fetch-only forwarded credentials are omitted after context capture while
separately selected runtime consumers remain intact. Publication borrows bounded
native capture; no second host read or persistent helper is added.
Post-init now follows successful local initialization through the same publisher.
Disabled runtimes are skipped; an unavailable enabled runtime reports incomplete
registration without undoing the initialized files. With auto-update false, an
existing registration is inspected before capture and left untouched.
Existing publication records now retain bounded exact operation/environment
references. Replacement records collection intent atomically with the new latest
pointer; environment removal releases its input reference in the same state save.
Cleanup touches only manifest-owned copied objects and resumes after interruption.
Identical replacement keeps its revision and retires the unreferenced duplicate;
unclaimed launch-only inputs survive until lifecycle admission. Restart, exact
handoff/release, write faults, bounds and unexpected-file checks pass. The new
Controller launch executor still must consume/release these references in T004,
including settling abandoned launch-only publication. Actual private Docker
transport/native launch qualification remain T003 work.
Provider availability now inspects the exact cached image and uses one bounded,
network-disabled metadata probe for all declared live inputs. Exact-ID cleanup
checks ownership, including after lost responses and on recovery. Publication
resolves observed Docker Desktop WSL2 drive bindings to strict engine paths;
unsupported Windows aliases remain host-dependent. Windows and Linux live
canaries verify valid mounts, missing image/source, no missing-directory creation
and source preservation. Full Controller dispatch/execution still remains pending.
Private publication and restoration alone do
not establish remote launch capability.

- Depends on: [T002]
- Impacts:
  - Specifications: [SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH]
  - Interfaces: [IFC-CONFIGURATION-POLICY-PLAN-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-HOST-CONTROL-RUNTIME-002]
  - Tests: [TC-CON-HOST-CONTROL-003, TC-SEC-HOST-CONTROL-001, TC-INT-HOST-CONTROL-001]
- Steps:
  1. Add the default-on flag and one register/status/unregister command family.
     Implement bounded manifest capture, object staging, credential scope,
     compare-and-swap publication and latest/applied references in existing state.
  2. Integrate native setup/launch with publication; false preserves the latest
     remote definition while local launch uses an operation-scoped definition.
     Explicit register updates it. Never enumerate host inputs or upload secrets
     without the explicit selected provision/export authority.
  3. Preserve exact engine-accessible RO/RW bindings without native execution.
     Add `authentication.codex.mode` (live default/copy) through the existing
     config/projection path. Keep current applied modes on adoption and never
     mount the whole Codex home or delete host sources. Extend C01/C07 and the
     small I15 canary fixture; add no AWS/AKS or online auth test suite.
- Definition of done:
  - all publication faults/races/limits pass; failure leaves complete old state; engine-accessible live inputs are eligible and unavailable client-only dependencies are identified; selected auth defaults live and copy remains explicit.

Coverage: R01-R03,R09,R12,R13; configuration/projection/runtime interfaces; C01-C07,C09,C10; S02-S06; I15,I16.

### T004 - Execute launch and removal in the Controller

- Depends on: [T003]
- Impacts:
  - Specifications: [SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH]
  - Interfaces: [IFC-HOST-CONTROL-RUNTIME-002, IFC-BACKEND-DOCKER-PROVIDER-001]
  - Tests: [TC-CON-HOST-CONTROL-003, TC-INT-HOST-CONTROL-001, TC-SEC-HOST-CONTROL-001]
- Steps:
  1. Extend the existing runtime backend and journal. Add one bounded executor
     with owner-committed checkpoints; preserve quick status/cancel/health.
  2. Implement default-allow create, inspect/recover, retained lifecycle and exact
     delete with no native worker. Reuse existing Docker materialization and
     workspace acquisition; do not install host credential tools in the Controller.
- Definition of done:
  - real isolated Docker launch works with copied-source directories absent or registered live sources engine-accessible, without a native process; all effect-boundary fault tests reconcile the same IDs and ownership.

Coverage: R04-R08,R12; runtime/backend interfaces; C08,C11,C12; I01-I08,I10,I11,I15,I16; S01,S07,S10.

### T005 - Connect CLI and Slack to runtime capabilities

- Depends on: [T004]
- Impacts:
  - Specifications: [SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH]
  - Interfaces: [IFC-HOST-CONTROL-RUNTIME-002, IFC-HOST-CONTROL-OPERATIONS-001]
  - Tests: [TC-CON-HOST-CONTROL-003, TC-INT-HOST-CONTROL-001, TC-SEC-HOST-CONTROL-001, TC-ACC-HOST-CONTROL-002]
- Steps:
  1. Native CLI requests the same managed lifecycle; local-only mode executes the
     shared code in process. Migrated mode has no silent native fallback.
  2. Replace default-allow worker availability with project capability. Implement
     durable per-creation Hub key preparation, exact session enrollment and
     Ready/first-message semantics using existing Radio/session code.
  3. Keep Desktop keys/importer and native client launch optional and local;
     preserve explicit Remote pairing and existing session/history ownership.
- Definition of done:
  - isolated protocol tests and actual Slack/Remote file-work journey pass; runtime readiness and authentication readiness are reported truthfully.

Coverage: R01,R02,R04,R06,R07,R09; runtime/operation interface; C09,C11,C12; I09; S09; A01-A07.

### T006 - Migrate retained environments and prove rollback

- Depends on: [T005]
- Impacts:
  - Specifications: [SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH]
  - Tests: [TC-INT-HOST-CONTROL-001, TC-SEC-HOST-CONTROL-001, TC-ACC-HOST-CONTROL-002]
- Steps:
  1. Implement the inventory/backup/stage/commit/native-locator sequence in plan.md.
     Preserve active clients and mixed native-strong/runtime-owned installations.
  2. Translate supported pending identities only after settling the old operation.
     Reject unsupported/ambiguous adoption without changing unrelated work.
  3. Prove both rollback-before-effects and rollback-after-effects against the
     signed checkpoint in an isolated fixture. Unknown state versions are read-only
     failures. Never restore stale metadata over new live resources.
- Definition of done:
  - exact original files/history/compute survive adoption and supported rollback; one lifecycle writer exists at every tested boundary.

Coverage: R08,R10,R11; runtime storage/versioning; I12-I15; S08; A08,A09.

### T007 - Remove obsolete default-allow delegation and document operation

- Depends on: [T006]
- Impacts:
  - Requirements: [FR-HOST-CONTROL-010-RUNTIME-LAUNCH]
  - Tests: [TC-CON-HOST-CONTROL-003, TC-INT-HOST-CONTROL-001, TC-ACC-HOST-CONTROL-002]
- Steps:
  1. Remove default-allow worker claims, duplicate launch/cleanup bodies, and native
     authoritative records for migrated environments. Retain only the explicit
     thin native-strong adapter and its current authority; no broad compatibility
     framework or fallback ladder.
  2. Update `docs/guides/radio-and-slack.md`, `docs/guides/auth-and-git.md`,
     `docs/reference/cli.md`, `docs/reference/state-and-files.md` and the existing
     recovery guide as directly needed. Explain latest publication versus live
     host files, the flag, credentials, input limits and native strong dependency.
- Definition of done:
  - docs match observed behavior; fixture cleanup leaves no Desktop entries, orphan resources, unreferenced staged inputs or default-allow native worker.

Coverage: R01-R13; current user-facing docs and existing test intent; C01-C12,I02,I13,I15,I16,A03-A05,A08,A10.

### T008 - Qualify the Windows deliverable and prepare Mac handoff

- Depends on: [T007]
- Impacts:
  - Use cases: [UC-RUNTIME-LAUNCH-001]
  - Tests: [TC-CON-HOST-CONTROL-003, TC-INT-HOST-CONTROL-001, TC-SEC-HOST-CONTROL-001, TC-ACC-HOST-CONTROL-002]
- Steps:
  1. Run focused tests during implementation, then the complete acceptance commands
     in goal.md once final code is ready. Run changed image smoke tests and actual
     Windows A01-A10 observations; preserve separate live and deterministic results.
  2. Record one concise result with the 48-case ledger and exact source/images.
     Give the Mac agent exact replay commands and prerequisite checks. Mark its
     unrun cells awaiting owner execution, not passed or an indefinite reason to
     keep adding Windows work.
  3. Open a scoped PR and attach it to the task. Merge only under the user's
     implementation authorization and required checks; no public release.
     Install/update a live user runtime only when that rollout is authorized and
     the migration/rollback has already passed on the disposable fixture.
  4. Future release tags use SemVer (for example `v0.2.0-rc.1`), per the owner.
     Do not create another descriptive checkpoint tag or trigger paid release
     builds as a side effect of qualification.
- Definition of done:
  - every required Windows/automated case passes, cleanup is verified, remaining Mac/mobile/auth-scope limitations are explicit, and no unproven full-release or Kubernetes claim is made.

Coverage: all four WP-024 testcase artifacts and UC-RUNTIME-LAUNCH-001.
