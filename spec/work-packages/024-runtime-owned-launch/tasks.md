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
T003 publication/input and T004 Controller execution checks are complete;
T005 is in progress and T006-T008 remain pending. Work sequentially on one WP-024 branch; each task should be a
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

Progress: complete for publication and retained inputs. Native register/status/
unregister and post-init/launch use one publisher with default-on replacement,
initial registration under opt-out and explicit updates. Publication captures
once, streams bounded objects over private administration, validates scope and
closure, and atomically commits the latest definition. Existing state retains
applied references and cleanup intent; replacement/unregister collect only owned
copied objects after their references are released. Live host sources are never
owned by that cleanup. Restart, concurrent replacement, failed state/file/directory
writes, chunk/count/byte limits and exact replay tests pass.

Selected Codex auth defaults to an exact RW live binding; explicit copy remains
one-way. Engine source resolution preserves access and native inputs. Windows
and Linux Docker canaries verify image/source availability, RO/RW/auth metadata,
missing-source noncreation and exact probe cleanup. Three real private-socket
publication/restart/unregister cycles preserve captured bytes, private file
permissions and live host sources. Public-command publication and non-root
administration are rejected. Fixture container, anonymous volume and source files
were removed; only the ordinary build cache remains.

The publication component is qualified; runtime launch is not. T004 must consume
and release exact applied references (including abandoned launch-only inputs),
restore/materialize inputs and establish launch capability. The complete managed
native CLI/Slack journey belongs to T005; applied-mode adoption belongs to T006.
Those dependent assertions stay unverified in the case ledger. No installed
runtime, user environment, real credential or Desktop registration changed.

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

Progress: complete for Controller admission, retained inputs, creation, service
preparation, exact deletion and restart recovery, with the component/Windows
checks recorded in the result ledger.
The existing owner commits state; one bounded executor handles slow provider
work, including retained lifecycle, service inspection, native import and
absence checks. Shared provider effects cover native and runtime creation,
materialization and cleanup; their orchestration is not yet consolidated.

The result ledger records deterministic faults and real Windows Docker evidence:
source files absent at launch, local/Git acquisition, interrupted source lookup
and clone, lost-start recovery preserving edited work, responsive status/cancel,
explicit cancellation retry, two-project/three-environment isolation, all four
storage-mode pairs, external removal and exact cleanup. Published-work recovery
performs read-only ownership inspection without resetting Git. Fixture resources
are removed; no installed runtime, real credential or Desktop entry was changed.

The small runtime auth-file fixture passes for default live and explicit copy,
including host/container writes, read-only denial and preservation on deletion.
Service-start interruption and cancellation now preserve the original process,
saved thread and workspace through recovery/retry. Three complete lifecycle
cleanup cycles and typed input-failure/restart/cancellation checks pass. The
shared SSH provider preserves its host key and daemon across caller recovery;
stop/restart works with an unresponsive app-server. Runtime Hub/session recovery
and active/approval-waiting client work still require T005. The full two-caller
comparison and CLI/Slack/Remote journey require
T005; adoption/rollback require T006. Component evidence is not full acceptance.
The owner-requested footprint review found material growth beyond the plan;
see the consolidation audit in the result ledger. The owner retained the
current task order: consolidate within each task and test lasting behavior
and failure boundaries, without preserving removed implementation details.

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

Progress: native and Controller service recovery now use the same provider
entry point and durable journal seam. Recovery inspects owned processes even
after Codex updates and preserves an earlier live process after a conflicting
start attempt. Removed generation-selection helpers and tests that no longer
serve a production caller. Managed/local CLI orchestration and the actual
Slack/Remote journey remain; this task is not complete.
The accepted optional client-attachment step uses private Controller
administration: retain the authorized public key before SSH preparation and
return inspected connection facts without giving the CLI lifecycle authority.
That Controller path now passes scoped persistence/retry tests and a real
headless-launch/SSH/restart check preserving process, host key and edited files.
The CLI now consumes that path for new eligible environments, retaining
only native selection/client metadata and replayable requests. Stop and relaunch
use the Controller's retained lifecycle. Scoped state/retry checks pass; this is
not a qualified CLI journey. Managed list/status now query the retained creation
and current Controller facts; exact Controller IDs resolve to the native locator.
Selected-component removal, reconfiguration and failure recovery, local-only
orchestration and full Hub qualification still need completion.
Full managed removal now requests the owner's read-only inventory, rechecks
native confirmation and sends the existing Controller Delete request. The local
locator persists through lost replies and failed client cleanup, then an Absent
marker permits metadata-only recovery. Focused recovery and Windows regression
checks pass. Real Windows-to-Controller preview, deletion and completed-deletion
replay pass across Controller restart; project registration and the host canary
survive. This is not full CLI/Hub acceptance. Selected-component removal and the
remaining T005 routing are not complete.
The existing Hub creation journal now accepts runtime creation receipts and
retains the assigned operation/environment through replay, cancellation and
explicit retry. Project capability discovery and per-creation key enrollment
are now wired through the existing Hub and Controller. The owner-approved v5
receipt amendment supplies inspected connection facts; enrollment reuses the
current session protocol and never overwrites later service recovery facts.
Focused restart/key/route tests pass. Actual Controller-to-Hub SSH and the live
Slack/Remote journey remain unqualified; this is not full T005 acceptance.
Native Radio-enabled creation now retains the Hub public key before Controller
dispatch and registers the inspected connection through existing Hub enrollment.
The native locator also records pending credential preparation before asking the
Hub to allocate that key. A lost reply resumes the same identity before launch;
failed local persistence prevents key allocation or dispatch.
Deletion retires the matching Hub route/key after Controller-confirmed absence;
failed cleanup preserves the native locator for retry. Key replay and recovery
checks pass; the complete live CLI/Hub journey remains unverified.
Native and Controller workspace creation now call the same workspace/content
orchestration, including interrupted-start inspection and the durable resource
checkpoint before file writes. Windows native and isolated Controller checks
preserve captured files, process identity and saved work across restart and
interrupted service start. Service recovery/start and official project
registration also use one provider sequence for both callers. Only a missing
service invokes the native ownership callback; healthy reuse bypasses it.
Both callers already use the same provider authentication seeding operation;
native source-version persistence and Controller effect replay retain their
existing ownership boundaries. Client attachment and the overall lifecycle
still need the remaining T005 consolidation and qualification.
Managed relaunch now resumes its saved creation before automatic publication
can replace unclaimed inputs. With auto-update disabled, retained relaunch
does not upload unused launch-only inputs. Native restart/request replay and
the core applied-input tests pass; full CLI acceptance remains pending.
Creation and operation receipts now share core validation across CLI and public
clients, including exact operation identity and the accepted latest-versus-exact
publication retry semantics. Both native and managed launch also use the same
optional Desktop declaration handler; declaration errors do not abort launch.
The owner's 2026-09-28 clarification makes normal launch the retry surface and
normal removal the cleanup surface. The CLI remains a request/client adapter;
Controller routing of existing mutations is authorized. Complete this within
T005, preserving the current task order and the native strong-network exception.
Normal launch now dispatches one Controller retry for an already failed creation
and retains its request through lost replies. New failure is reported to the
caller. Controller retry gives each explicit attempt a fresh bounded deadline
while preserving environment/resources and immutable request acknowledgements.
The runtime contract and CLI regression suites pass; this does not complete
retained component mutations, the ownership cutover or full live acceptance.
Remote pair/status/disable now route Controller-owned selections through the
existing authenticated SSH endpoint and shared app-server request handler.
The isolated Windows Docker check uses the host's OpenSSH client to read actual
Remote status and workspace bytes with the Controller stopped, then after
restart, preserving the service and SSH identity. Pairing/disable with a ChatGPT
account, CLI environment selection and the complete CLI/Hub journey remain unqualified.
Retained `launch --connect` now uses a healthy saved SSH endpoint without a
lifecycle request. Enabled publication is still attempted; failure is reported
before connection and returned after client exit. Both transports share the
existing tunnel and pairing logic. The command sequencing test passes; full
native interactive acceptance remains pending.
I02 now passes with real local and Controller launches from one captured project:
normalized policy, exact image, projections, storage, Git, services and exact
independent cleanup agree. Both consumers use the same plan compiler. This closes
the two-caller component comparison, not full CLI/Hub/Slack acceptance.
Headless `codex` and `exec` now use the shared managed launch preparation and
existing execution path. The isolated fixture verifies file work and Codex
inspection with the Controller stopped; full command invocation remains unqualified.
The parity audit also identified managed `codex update`, configured automatic
updates and `auth refresh` as remaining routing work. The Controller has no
network access; these mutations must retain its ownership without granting a
new network capability or reverting to a native lifecycle writer.
The existing first-message handoff test now also starts with zero environments,
records a runtime receipt, reopens the Hub and enrolls the retained session.
Both runtime-created and reused routes keep Ready blank, reject delayed
pre-Ready input and bind exactly one first native turn. This is local protocol
evidence; actual Controller-to-Hub SSH and live Slack/Remote remain unqualified.
Native projection/authentication mutations and Controller launch effects now
use the same core journal helper. Durable intent precedes file effects and lost
post-effect acknowledgements remain uncertain; this removes duplicate terminal
recording without changing lifecycle ownership or adding a protocol operation.

- Depends on: [T004]
- Impacts:
  - Specifications: [SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH]
  - Interfaces: [IFC-HOST-CONTROL-RUNTIME-002, IFC-HOST-CONTROL-OPERATIONS-001]
  - Tests: [TC-CON-HOST-CONTROL-003, TC-INT-HOST-CONTROL-001, TC-SEC-HOST-CONTROL-001, TC-ACC-HOST-CONTROL-002]
- Steps:
  1. Native CLI requests the Controller-owned lifecycle, including for locally
     prepared inputs. It owns no default-allow lifecycle and has no silent native
     fallback. Retain only the staged native strong-network execution adapter.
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
