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
T003 publication/input qualification is complete; T004 is in progress and T005-T008 remain pending. Work sequentially on one WP-024 branch; each task should be a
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

Progress: durable creation admission and metadata-only observation now extend
existing Controller state. A single replacement reserves request/operation/
environment identity, exact applied publication, session-key association and
quota. Replay survives restart and later publication changes; changed requests,
reused session keys and crossed/private authority fail before effects. Starting
reservations count toward project/installation quotas and the 16-operation bound;
native creation/restart count those reservations too. Admission reads only the
bounded definition, leaving payload verification to execution. The shared SSH
key parser moved to core without changing native normalization behavior.

Shared provider effects now accept either the native journal or a bounded
executor channel. Only the owner writes the journal; each intent must receive
durable acknowledgement before its provider call. Lost acknowledgements stop
execution, and loss after provider entry remains uncertain. The same shared
workspace effect tests exercise both placements. A metadata-only input reader
selects the exact retained publication for execution without moving Controller
state; payload integrity is checked on the reading thread. These are execution
seams, not a running Controller executor or public lifecycle dispatch.

The owner now selects an immutable execution snapshot, admits exact scoped
effect identities into its bounded journal, and saves sequential input/resource/
service checkpoints. A deadline fences new effects while allowing outstanding
observations to be recorded. Checkpoints cannot skip stages or pass an unsettled
effect. Completion requires the exact registered running environment and hands
its input reference from operation to environment atomically. Reopening preserves
unfinished runtime intents for inspection, instead of applying native receipt
recovery. Synthetic backend tests cover these transitions and a quota of one.

The existing Docker store now retains the actual resolved workspace plan, image
and exact resource handles for input/resource checkpoints. The owner validates
progress before the backend write, then acknowledges after the core write.
Reopening finishes an interrupted backend-first commit; missing/crossed handles
fail without guessing or provider effects. Failed backend writes require reopen
before another write. Deterministic store tests exercise both write boundaries.

Production input preparation now rebuilds the launch request from its retained
publication, using the same policy/source/credential preparation as native launch.
Git-context resolution metadata survives publication beside its captured files;
the compiler validates those bindings without consulting the original checkout.
Focused fixtures reopen the publication after deleting copied sources and check
the reserved identity, image, requested source ref, RO/RW mounts and live/copy auth.
Crossed scope, changed retained image and expired preparation are rejected.
These checks do not perform engine effects or establish runtime readiness.

The resource execution function now composes discovery, input checks, source
resolution, acknowledged input checkpoints and shared workspace creation. A
deterministic test runs that function with actual Controller stores: rejecting
the input checkpoint prevents creation, and reopening an accepted checkpoint
resumes the same input identity. Mounted-engine discovery uses the registered
host endpoint and observed engine architecture, including inside Linux.

The service composition now calls shared input materialization, app-server
startup and official project registration, then prepares the restricted Hub
SSH route without a Desktop key. Input materialization uses the same journal
acknowledgement boundary as resource effects. Service checkpoints retain exact
endpoint/key metadata; the store test covers an interrupted backend/core save
and rejects crossed keys. These are component results, not a running executor
or proof that the full service sequence succeeds against Docker.

The server now dispatches one lifecycle worker with bounded owner-acknowledged
journal/checkpoint messages. Engine and materialization work use that worker;
health and publication metadata remain available, and native lifecycle claims
cannot overlap it. A pre-effect failure releases its exact reservation and
superseded input reference; possible effects retain ownership and uncertainty.
Terminal failure survives reopen without immediate redispatch. Registration and
completion commit executor-observed facts without engine I/O; an interrupted
final write resumes metadata only, with expired completion retained as failure.
The server tests exercise expired execution and a stalled acknowledged intent,
not a successful real-engine launch or the public operation-status/cancel path.

Public create and observe-operation requests now use the existing control frame
and owner dispatch. Creation acknowledges durable admission before execution;
status/replay preserves exact scope and identity without state writes. Receipt
validation checks request identity, stage/disposition and endpoint shape before
a client can consume it. The public frame/local JSON path enforces 16 KiB before
reading an oversized payload; private administration retains its upload bound.
Actual server socket tests cover restart replay, crossed requests, early size
rejection and public operation status during a held execution intent.

Full service execution/recovery, retry/cancel settlement, provider removal and
abandoned launch-only cleanup remain. Capability/peer v5 cutover and client
adoption remain part of T005/T006; accepting these two requests is not a complete
v5 deployment or successful runtime-launch qualification.
Completed file/context/policy setup now resumes from its exact provider success
receipt without rewriting inputs. Input checks and copied-auth seeding share
that validation, including repair of an interrupted terminal acknowledgement.
The journal fault test and live edited-file regression cover this completed-step
boundary; unacknowledged provider success and full service recovery remain.
Codex and app-server inspections are now read-only shared provider calls, so
unfinished mutation intents cannot block recovery inspection. Controller-scoped
start identities are recognized, and the original pending start is settled from
the observed process before new effects. Completed project registration is not
repeated ahead of a later pending SSH step. Real-store fault cases cover running,
absent and unready processes; the live service fixture loses its start receipt
and inspects the surviving process. Other ambiguous effects and the complete
Hub launch/SSH journey remain unverified.

Private native admission now selects a scoped committed publication or latest
definition without requiring a Hub key. It uses the same queue/executor and
keeps launch-only selection separate from publication. Public creation still
requires its key and rejects private authority. No-client readiness retains the
registered app-server without SSH endpoints/credentials; recovery skips SSH
until a client is authorized. The real local Docker Controller now launches a
local-only project from captured inputs after source removal. Authenticated
project/list confirms the official workspace project; Controller restart and
admission replay retain the same process, project and edited file. Exact fixture
cleanup is verified. This establishes that native no-Hub path, not the remaining
Git/Hub, retry/cancel, removal or migration journeys. No installed rollout follows.

Core cancellation now durably fences new effects, preserves scoped replay keys
under the existing receipt budget and queues inspection after possible effects.
Pre-effect cancellation releases quota; later settlement releases only observed
absence and preserves retained/uncertain work. Completed launch cancellation
does not stop the environment. Real-store tests cover public/private scope,
restart, failed request/settlement writes, and exact queued input collection.
Public/private cancellation dispatch is now wired. The owner acknowledges while
a worker is held, permits its outstanding observation and prevents further
effects. After joining that worker, it queues read-only Docker inspection;
unknown/partial resources retain uncertainty. Queries have bounded execution.
Socket/reopen and query-failure tests pass. A real service-failure fixture proves
that cancellation retains the running workspace and edited file across Controller
restart and replay.

Explicit public/private retry now preserves the original environment, effect
history and total deadline, with at most three attempts. Retained work keeps its
inputs; proven no-effect retries reacquire quota and may select latest, while
explicit private selections stay exact. Atomic-save, scope, restart, immutable
acknowledgement and exhausted-attempt tests pass. A real failed launch succeeds
after Codex repair, retaining the same resources and edited file through retry
and Controller restart. Normal-running deferred input collection and remaining
interruption/removal boundaries are still unfinished.

Ambiguous projection writes now inspect exact owned target bytes/modes and
removed paths before settlement. The live lost-receipt fixture recovers without
replacing the file; later edits remain untouched with visible uncertainty.
Completed setup still preserves edits without rereading content. Context,
policy and copied-auth ambiguous effects now inspect exact output before
settlement. The context helper's read-only mode validates existing transaction
state while preserving later authored instructions. Credential-copy recovery
tests reject changed/unavailable bytes without republishing; completed copies
skip later comparisons. The live fixture loses context/policy receipts, reopens
and settles without replacing outputs. Edited policy remains uncertain with its
bytes and journal untouched. Other resource/service interruptions remain.

Deferred input collection now runs on the same lifecycle worker after launch
work settles. Cancellation and pre-effect failure persist cleanup intent without
removing files on the owner loop. The worker receives an immutable exact manifest;
the owner commits only its completion. Failed cleanup retains diagnostics for
explicit administration/reopen and cannot spin or remove unexpected files.
Filesystem fault and Controller socket tests cover normal-running collection,
preservation of current inputs, interruption and responsive status.

The real no-Hub Controller control endpoint now passes retained stop/restart:
an intentional stop survives Controller reopening, explicit restart preserves
the same compute, edited workspace, Codex-home canary and official project,
and replaying the old stop after restart does not stop the new process. This
is partial I07 evidence; active/archived/approval-waiting task cases, scoped
removal and the Hub/client journey remain unverified.

The provider now has a runtime removal entry point using the same recorded
removal effect as native cleanup. It observes frozen ownership before stopping,
settles a lost stop acknowledgement, and removes the exact compute/storage
graph without reading task state or host configuration. Recording-engine cases
cover running/stopped/absent compute, foreign ownership and lost journal
acknowledgements. A real Docker component test launches through the Controller,
then invokes this worker removal path: exact container, network and both volumes
are removed, replay accepts absence and the host source file survives.
That component evidence did not establish Controller-owned Delete.

Controller deletion now uses that worker path. Admission saves the exact
request and resource fingerprint before effects; only the owner acknowledges
worker journal events. Completion releases the exact environment and applied
inputs, retaining the reusable project definition. Backend pruning follows the
durable core receipt and recovers without Docker effects after a failed write.
Core and backend regressions cover admission/completion faults, deferred retry,
immutable replay, crossed removal proofs and final journal recovery. Real
public-endpoint deletion now passes for running/stopped/already-absent compute
and retained volumes, preserving the project and host source. An expired
attempt retains resources and an immutable uncertain receipt; a separately
confirmed request can reconcile remaining resources without resetting the
old deadline. Deferred expiry while offline is covered too. Qualification
commands and cleanup are recorded in the WP-024 result.
Hub route removal, the full client journey and remaining lifecycle interruption
cases still prevent completion of T004/T005.

Retained restart effects are now separated from backend persistence in the
existing provider module. The synchronous caller uses the same extracted
sequence with owner-committed checkpoints. Rejected or lost checkpoint
acknowledgements after stop/start prevent subsequent effects, and the next
executor observes retained compute without repeating the stop/start. This is
the shared execution prerequisite.

Retained stop/restart now dispatch on that existing worker. Admission and
completion stay with the owner; bounded checkpoint acknowledgements precede
further effects. Duplicate callers await the same final receipt, and uncertain
execution waits for explicit replay or reopen instead of spinning. Real-store
tests cover all restart checkpoint acknowledgements and metadata-only completion.
A real Docker stop held by a disposable test helper leaves health/project status
responsive within two seconds and concurrent replay performs one stop. Existing
compute, saved workspace/Codex-home files and the official project survive restart.
Background service inspection now uses the same worker and publishes changed
observations through the owner. Missing services on running compute admit the
existing repair sequence; stopped compute remains stopped and healthy processes
are reused. User lifecycle requests queued during read-only inspection take
precedence over automatic repair. The live fixture kills its app-server while
inspection is held: health/status respond within two seconds, recovery preserves
compute start time, edited files and project, and a queued stop/restart preserves
the same environment. Exact fixture cleanup passes.

Explicit observation now uses the same lifecycle worker and shared read-only
Docker effects. The owner captures authority and commits returned facts; an
outstanding retained mutation recovers before taking a fresh observation.
Inspection failures cannot prove absence, and stale results cannot overwrite
a subsequent restart. Malformed/cross-runtime requests are rejected before
execution. The live fixture releases a background worker, holds the explicit
observation worker, and verifies health/project status within two seconds,
followed by observation and retained stop/restart/file/project preservation.
Native reconciliation/import and successful Fresh completion now use one shared
readiness inspection on that worker. Metadata preparation, interrupted import
recovery and completion stay on the owner. Component tests prove that inspection
alone writes no registration, owner completion performs no engine work, missing
readiness/foreign resources are rejected, and receipt replay survives reopen.
Real private-endpoint reconciliation/import remain responsive during held Docker
inspection and preserve registration identity, edited files and the later
retained stop/restart/project journey.
Native deletion/no-effect absence checks now run on the same worker. Preparation
and completion revalidate owner metadata and bind results to the exact request
and engine; only observed absence permits release. Component tests cover partial
resources, failed queries, crossed completions and metadata-only replay. A real
held absence query leaves health/project status under two seconds; completion
replays after Controller restart and the host source survives. Exact cleanup
passes.
The real I06 isolation case now launches two environments from one project and
one from another, using separate workspace/Codex-home volumes. Distinct saved
files and actual empty app-server threads survive Controller restart and selected
deletion of neighboring environments. Exact backend records and all surviving
work remain; both project registrations and the host source survive. No credential
or model call is involved, and exact two-project cleanup is verified.
All four workspace/Codex-home storage-mode pairs now pass real external-removal
and explicit Fresh checks. Container-local markers disappear; exact owned volume
bytes remain; Controller restart/observation never recreate compute; Fresh uses
independent storage. Old-environment deletion preserves the new one and exact
cleanup removes all test resources. Physical-removal faults before/after each
container/network/volume removal reopen the same journal and remove each object
once, preserving ownership and replay. Active-task, acquisition/SSH interruption
and full Hub/client cases remain T004/T005.
Ref lookup now reconciles an interrupted temporary resolver using exact
acquisition labels, immutable container ID, image/user and nonpersistent mounts.
The shared provider removes only that helper before repeating uncheckpointed
lookup; committed plans remain pinned. HTTPS/SSH fault tests cover lost creation,
failed inspection, interrupted removal and foreign-resource preservation.
Interrupted cloning and service-SSH recovery still require qualification.
Actual SSH acquisition now passes for two synthetic repositories after copied
key/input sources are removed. Killing the Controller after Docker starts
compute recovers the original start through read-only ownership inspection,
then acknowledges it before later effects. Container-local and volume workspaces
preserve their exact compute, tracked/untracked edits, captured input and official
app-server project. Published remote reuse no longer inspects/reset-checks Git or
touches retired staging. Exact environment/server/Controller cleanup passes.
Mid-clone recovery, service SSH and the full Hub/client journey remain open.
Git-acquisition cancellation now passes with a neighboring real app-server
thread. Health/project/operation status and cancellation each respond within
two seconds while clone is held. The existing provider call may finish with
stopped compute; cancellation prevents its subsequent start. Resource inspection
settles uncertainty, and explicit retry after Controller restart preserves that
same container and saved work. Retry waits for cancellation inspection, keeps
the original deadline/attempt limits, and ignores replay of older cancellation.
The live case also exposed and fixes background inspection starving an admitted
launch: queued lifecycle work is selected before another inspection tick. Exact
fixture cleanup passes; I04 passes on Windows. Mid-clone crash recovery and
post-service cancellation/SSH cases remain part of T004.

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
