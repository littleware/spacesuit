---
type: feature-plan
feature_id: '021'
title: Radio control plane and multi-project Mission Control
status: review
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-12-14'
spec_ref: spec/work-packages/021-multi-project-mission-control/spec.md
requirements_impacted: [FR-CONFIGURATION-POLICY-001-CONFIG, HLR-PLATFORM-008, FR-ENVIRONMENT-005-RADIO-SESSION, FR-HOST-CONTROL-004-DURABILITY, FR-HOST-CONTROL-008-RADIO, FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, FR-RADIO-002-SLACK-SOCKET, FR-RADIO-004-AGENT-DRIVER, FR-RADIO-007-LIFECYCLE, FR-RADIO-008-MISSION-CONTROL, FR-RADIO-009-CONCURRENT-AGENTS, FR-RADIO-010-CATALOG-CONTROLS, FR-RADIO-011-NOTIFICATIONS, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
interfaces_touched: [IFC-CODEX-SESSION-001, IFC-RADIO-PROVIDER-001, IFC-RADIO-AGENT-DRIVER-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002]
risk_level: high
rollout_strategy: replacement-before-release
---

# Implementation plan: Radio control plane and multi-project Mission Control

## T019 bounded Slack gap recovery

Keep the unfinished upper boundary alongside the route's existing durable
watermark. Send both time bounds on every page, including retries and cursor
recovery. Use a provider-confirmed cutover so a difference between the Hub and
Slack clocks cannot omit an offline message. Keep one shared durable UTC
not-before deadline per Slack app, workspace and affected reply-read method.
Check it before transport I/O, including immediately after process restart.
Keep normal Socket Mode intake, live delivery and other methods independent.

## T019 Slack follow-up delivery

Keep ordinary text as authenticated message input. Reuse the existing
expected-turn steer and stable client message identity when an active turn is
known. Persist its exact target before dispatch. Fail visibly on an ambiguous
or stale submission and never replay it into a successor. Existing pending
Hub work keeps its recorded disposition. At idle use the existing start/resume
path. A text-command message selects native queue admission on the exact bound
thread. Use the official `thread/queue/add` operation and verify the returned
client identity. Codex owns subsequent editing, deletion and execution.
Use the existing driver, journal and transcript projection. No new store,
process, dependency, or scheduling loop is required.

## T019 continuous recovery and question resolution

Give the existing Radio adapter and service a resumable page result. Keep
ephemeral provider cursors within one recovery walk, restart from a durable
Slack timestamp, and commit only a contiguous prefix whose dispositions are
durable. Live input joins the same route ordering. Reduce page size on a byte
limit and yield on provider backoff. Leave a confirmed gap visible per route.

Use the native active turn to resolve an async question by item and index.
Keep a stable question locator separate from short-lived, single-use submission
authority. Blocking forms require a matching live server request even when
Slack holds the display. Use compact option references and paged selection.
Approval lifetimes and authority retain their existing rules.

Compact the delivered native prefix only after validating its order, identity
and content against the existing journal. Carry in-flight output and sparse
exceptions across the atomic change. Bound active-turn work independently of
completed chat size. The current task-thread question path supersedes the
historical display-cache and launcher descriptions below for questions.

## T019 asynchronous questions

Use the official app-server's completed agent-message question array and its
per-item question index. Reconcile the current active turn's typed questions
and native user answers from authenticated history on attach and before sending.
The installed Desktop represents an answer as a user-input record identifying
the question, its title and the supplied answer. Use its qualified encoding
over native expected-turn steering. Acknowledge the submitted answer through
the same chat and retire the corresponding control on native resolution or
turn end. Reuse the signed owner modal and existing delivery journal. Retain
only bounded question identity, card receipt and closure state needed to edit
the original Slack card across retries. Render long options with their full
text and map the selection back to the original value. Preserve older journal
entries and conversation digests.

The change touches the Radio driver, controller, Slack adapter, their existing
interfaces and local tests. Use the existing Hub and app-server. Pass full
trusted canonical validation before implementation. Qualify on a disposable
task with the installed Desktop and actual Slack question controls.

## Large conversation recovery

The existing full-conversation and retained recovery requirements cover this
repair. On native servers that support paginated history, read thread
metadata and fetch bounded pages of turns and items from the same authenticated
session. Resume the exact chat with history omitted from the resume response.
Use the existing immutable message identities, active-turn reconciliation and
ordered outbox. Keep the environment frame limit, provider interface and
storage format. Qualify a real backlog on its retained Slack attachment.

## T004 retained reboot continuation (2026-11-17)

The owner authorized automatic reconnection, its tests and installed verification.
Use the accepted WP-021 gates and existing Controller recovery, maintenance
journal and Hub route registration. Cover the gap between service restoration
and route publication, including restoration already stranded by an older build.
The implementation belongs in the runtime owner and its existing tests.
Validate the amended contract before implementation, then exercise the original
Desktop and Slack chat on the installed build after recovery.

## T004 Slack progress preference (2026-11-19)

Use the existing Hub project state, signed App Home project selections, control
revision and per-binding journal. Apply the saved choice before staging a newly
observed message, including during recovery. Classify the complete native item
before deciding on its parts. Checkpoint every skipped part with its original
identity and digest. Already staged deliveries finish under their original
identities. The owner authorized this WP-021 amendment and its implementation
under the accepted entry gates after trusted validation. The change is confined
to existing Radio state, project controls, conversation delivery and their tests.

## T004 full conversation correction (2026-11-16)

The installed reconnect check also exposed two bounded recovery defects. Native
connection observations must not postpone retained-service detection indefinitely;
keep the existing timing parameters, request priority and mutation fences. Codex
history can retain earlier `inProgress` entries while the current live turn is
last in its full-history response. Observe that latest turn using native runtime
status and confirm it across resume; do not transfer a Radio-owned command to
another turn. Replace an obsolete external observation without replay, interrupt
or carrying its pending controls forward. Historical message delivery must not
depend on obsolete activity markers. Cover both defects in the existing driver
and Controller scheduling tests and repeat installed Hub replacement/continuation.
Expected additional footprint: existing driver/history handling and Controller
owner-loop request classification, colocated tests and their direct test intent.
No new interface, dependency, process, store or changed timer is required.

The owner authorized contract, implementation, tests, PR merge and installation.
Use the existing accepted WP-021 gates. First pass full trusted validation of
this amendment, then implement and qualify the message path.

Expected footprint: Radio driver normalization, controller, existing state and
Slack rendering plus colocated tests; directly affected requirements, designs,
acceptance tests and the two existing IFCs/shared Codex bundle. No new service,
process, dependency, transcript store or environment image change. Add normalized
DriverConversationMessage records and provider conversation-message output with
speaker, stable source identity and ordered delivery sequence. Capture completed
native items and recover available messages from authenticated thread read/resume.
Do not publish a potentially incomplete final active snapshot item; its completion
or a later authoritative snapshot supplies the completed text.

Retain source-identity/content digests in the existing per-binding journal and
stage them atomically with the existing outbox. Recover orphaned outbox metadata;
retry in message sequence order. Do not discard an older message to deliver a
newer one after a failed provider receipt. Native client IDs matching existing
Radio commands suppress input echoes; text equality never establishes ownership.
Long messages split mechanically within the existing text bound with stable part
identities. Reject crossed threads, identity/content conflicts and unavailable
required content visibly. Only user-facing message items are normalized; hidden
reasoning, tool traces and compaction are not published as conversation replies.
Native successful terminal events settle work and result files, without a second
copy of already delivered message text or a fabricated no-response answer.

Deploy driver/controller/provider consumers together. Existing records deserialize
unchanged; absent message metadata starts native history reconciliation. Older
unkeyed historical final posts may repeat once during this initial upgrade;
new keyed messages must not repeat on ordinary recovery. Preserve old pending
output and its identities. Rollback must preserve the new journal and use a
compatible Hub, never discard checkpoints or replay commands.

Validation: focused native-message, controller persistence/recovery and Slack
rendering tests; full workspace tests, formatting and strict Clippy; trusted full
specification tooling validation. Installed Apple Silicon/OrbStack proof compares all native
user/assistant text against actual Slack message bodies in a synthetic task,
including multiple replies, a Slack continuation, a second native client,
compaction and Hub reconnect. Keep the owner's active task untouched. Record
physical iPhone interaction separately when available; shared API simulation
cannot claim physical-device verification. Retain concise counts and outcomes.


## T004 native-task discovery regression repair (2026-11-15)

FR-RADIO-008 already requires every registered environment's Codex tasks to
appear in Mission Control. Restore automatic catalog reconciliation when a
native client starts a task before any provider attachment exists. Use the
existing authenticated environment session, all-source paginated thread
catalog and exact-thread attachment path; do not require an owner Resume
command, a client disconnect, or provider reconfiguration.

Expected footprint: the existing Radio Hub/driver catalog path, one private
bounded background catalog operation so discovery cannot stall provider input,
colocated regression tests and the direct acceptance intent. Reuse existing
attachment storage and provider root delivery; add no process, dependency,
task store, transcript copy or public interface. Revalidate the owner, project,
environment and route before attaching observed work. Preserve existing roots
and exact native threads across repeated scans and Hub restart, and never
replay a prompt or create a replacement Codex task. Validate the focused
artifacts before implementation, then run Radio and workspace tests, formatting,
strict Clippy, and an installed native-client/Slack continuation check.

The owner corrected the discovery root copy: use only the native task title.
Also cover recovery of a fenced route through a confirmed registration of the
same current environment. Reuse `HubState::bind_environment` exact revalidation
instead of returning early from the matching Runtime Controller receipt path;
retain its pending lifecycle/cleanup checks and existing route identities.
The Runtime Controller's verified launch-reuse path must also revalidate the
unchanged route through that existing registration operation before reporting
Ready. Matching route metadata alone does not clear an unavailable fence;
rejected revalidation must remain a visible launch failure.
After the existing automatic recovery repairs a lost Hub network attachment,
revalidate the route for the proven healthy native process as well. Do not
require a local launch, restart healthy compute, or change either recovery timer.
Initialize a newly attached native task through that same controller recovery
path so its current history/status is available before provider input, without
starting a turn or waiting for a Hub restart.

## Issue 180 structured-question amendment (2026-10-07)

The owner requested full implementation and testing of issue 180. Qualification
must prove a real native question, owner notification, explicit answer and useful
continuation in the same task under ordinary Default collaboration mode. Keep
YOLO as the default and preserve explicitly configured approval settings.

The installed Codex 0.160.0 exposes the opt-in
`features.default_mode_request_user_input` flag. Its native question includes
option labels/descriptions and `isOther`; the existing normalized question
records discard descriptions and cannot represent an alternative text answer.
The owner approved the bounded contract update, versioned schemas and retained-
state migration on 2026-10-07. Implement under the existing WP-021 entry gates:

- Add optional bounded option descriptions and an explicit alternative-text
  allowance to the existing driver/provider question records. Retain option
  labels as the exact upstream answer values. Do not encode semantics in labels.
- Add optional versioned `choiceDetails` to the existing question records:
  version 1, `allowOther`, and position-aligned nullable `optionDescriptions`.
  Version the two IFCs and update their direct schemas and consumers together.
  The shared Codex bundle also requires a session-IFC version review; its own
  records and behavior do not change.
  Preserve the shared Codex schema identifier so consumers of its unchanged
  route/turn definitions remain valid without a second work-package amendment.
  Absence retains the existing question semantics and serializes identically;
  do not rewrite current saved envelopes, digests, routes or delivery identities.
  Test retained-state reads explicitly. Unsupported detail versions fail visibly
  without replay or discarded state; no historical format converter is added.
- Render native choice controls and a separate optional alternative-answer
  input. Require exactly one explicit answer per question; opening/dismissing
  a form never answers. Keep option descriptions out of signed answer metadata.
  Task-thread launchers carry the existing opaque correlation and resolve the
  authorized retained display, avoiding Slack's button-value limit. Existing
  posted controls remain readable and use the same pending-request checks.
- Default the upstream feature on through existing managed Codex configuration,
  preserving explicit configuration. Qualify start and retained-task reload.
  Native 0.160.0 ignores config overrides when resuming an already-loaded thread;
  do not pretend that a per-resume override enables it or force client eviction.
  Existing environments need the updated projection and ordinary relaunch when
  their loaded configuration lacks the feature. Verify actual availability,
  request/response schema and continued execution. Do not force Plan mode or
  override a saved permission selection.
- Retain all existing route, owner, generation, plan, expiry and replay checks;
  malformed, secret or unqualified questions fail visibly without inventing
  an empty answer. Test actual eligible approvals separately from questions.

Expected footprint: existing Radio driver, question contracts, controller and
Slack renderer/parser, existing project Codex-default expansion, and colocated
tests; the two directly affected IFCs and schemas; the owning package and direct
configuration/question/notification requirements, testcases and concise result.
No new interface boundary, service, process, store, dependency or production
runtime artifact. Temporary
qualification uses synthetic content and existing upstream/product surfaces;
retain no raw transcript or separate evidence corpus.

Before runtime edits, pass full trusted canonical validation of this amendment.
Then run focused driver/provider/security tests, the
package's complete local acceptance commands, and the real Slack Web journey.
Record physical-phone interaction, visible mention, provider publication and
observed browser/device push separately. An unobserved phone or push result
remains incomplete; unsupported-only termination cannot close issue 180.

## Checkpoint E current Codex socket compatibility

Codex 0.156.1 publishes the managed socket as an alias. Resolve the existing
controller-authored endpoint before the session adapter's Unix-socket check and
connect to that resolved path. Keep the restricted SSH command, exact route
identity and file-transfer protections. This changes only the existing
`spacesuit-agent-session` binary entry point and its colocated Unix tests;
there is no new interface, field, dependency, process or store. Test real
WebSocket frames through direct and aliased sockets plus invalid targets,
rebuild the local image helper, and verify Slack Ready/file delivery in the
retained disposable environment before closing E. Run the existing full
repository and canonical checks; retain only concise evidence and clean up
the temporary build resources.

The same live check reproduces a permission reset after an app-server restart:
current Codex restores a named permission profile, but its legacy sandbox flag
does not record that profile. Request the equivalent built-in
`:danger-full-access` profile for new Radio tasks in the existing driver. Keep
resume free of policy overrides so Codex retains a task's own saved profile,
including a more restrictive selection made by another client. Extend the
existing start/resume tests and prove full-access and read-only restoration
with the official current app-server, then repeat live file delivery after
stop/relaunch. This is the same existing new-task permission policy, with no
new authority, interface, store, history parser, dependency or process. Only
the existing driver and directly affected specification/evidence files join
the footprint above. Legacy tasks without a saved native profile are not
silently assigned a new policy or represented as migrated.

## Checkpoint E session and lost-acceptance correction

Implement owner-approved T017 after full canonical preflight. Replace the
session engine's growing response map with one latest response and consecutive
`request-N` validation under IFC-ENVIRONMENT-RADIO-SESSION-001 v3. Remove the
client/Radio adapter's cumulative retirement checks. Keep strict frames,
authenticated routes, poisoned uncertain exchanges and all file protections.
Extend existing driver recovery to match a unique native user-message client ID
to the durable start/continuation command when no turn reference was saved.
Emit existing acceptance/terminal events and reconstruct only the exact owned
result-drop mapping; never replay work or infer ownership from recency.

Expected footprint: existing session engine/client/protocol/exports, Radio
adapter/driver/controller and only necessary core recovery handling, their
colocated/integration tests, this package and the directly affected IFC/schema,
ADR, SPECs, testcases and concise result/checkpoint. No new process, service,
store, dependency or persistent field. Qualify long sessions and fault recovery
with deterministic tests, then matching locally built Hub/base/project images
and one disposable Slack project. Test mixed-version rejection and retained
upgrade/rollback without affecting other environments; remove owned fixtures.
Run full workspace fmt/Clippy/tests, available platform CI and final canonical
validation. Record exact sources/images and unproved cells. The Runtime
Controller interface is unchanged; matching-peer rebuild/migration is in the IFC.

Checkpoint E uses the existing disposable project and local images for live
Settings mutation/recovery and formatted replies under T004. Reuse the existing
deterministic Settings and presentation tests for injected failure boundaries;
record actual Web observations separately from those tests and deferred mobile.
For the reproduced duplicate textual Stop/Restart guidance, carry the already
normalized logical request ID through the existing private Hub selection enum
to the existing notice sender; retain the transport ID for acknowledgement.
Extend the existing text-lifecycle regression to compare distinct envelopes,
message/app-mention forms, retries and distinct owner messages while proving
no lifecycle or model admission. The production change is approximately ten
lines in `hub.rs`, with its colocated regression and directly affected package,
testcase, result and checkpoint files. No process, store, dependency, public
field, interface, parser or security policy is added. A bounded native Slack
check already confirms identical post IDs return one message timestamp.
Validate before source changes, then rebuild/install the Hub, repeat the live
request and complete T004's desktop cells. Remove only the fixture environment.

Checkpoints B/C use the existing T007 lifecycle testing strategy and one disposable
local project. Retain only concise outcomes in the package result, update its
task and checkpoint references, and validate the authored specification changes.
No production code, interface, dependency, process or test framework is added.

Checkpoint D applies T009/T010's existing Fresh/Reuse test intent to the same
disposable project, with two total environments and at most one running.
Use the existing native worker and local images; preserve and restore the
pre-existing template registration, remove only fixture-owned environments,
and record live observations separately from deterministic regressions.
The observed non-default shallow-branch failure requires a bounded correction
in `initialize_remote_git` in the existing Docker provider: select the resolved
branch at clone time so Git establishes its normal fetch/upstream configuration.
Keep the selected depth, subsequent exact-commit verification and retained
workspace behavior. Extend the existing native SSH acquisition test in
`docker_foundation_smoke.rs` to exercise shallow acquisition and assert the
actual branch/upstream. Retest the original Slack creation after rebuilding the
native CLI. Beyond those two existing Rust files, author only this package
bundle, the direct workspace testcase, concise result and release checkpoint.
No new component, process, store, dependency, interface or security policy is
needed; temporary test resources use the existing ownership-checked cleanup.

## Issue 113 retained-result recovery correction (2026-09-22)

Apply T007/T013's existing reconnect contract in the Radio controller and core.
Obtain authoritative retained-turn proof before testing refreshed observations;
exempt only that already-dispatched job from the waiting-work authorization
guard. Keep every other pending job guarded and preserve durable terminal
publication. Extend the existing recovery regressions and replay the completed
local Slack fixture. The expected production change is under 30 lines in two
existing Rust files; no new process, store, field, dependency or interface.
Also make the two affected Slack proxy test fixtures explicitly use blocking
request sockets, independently of the host's accepted-socket inheritance.

## Unchanged native launch and active client continuity

Apply the existing T013 and TC-ACC-RADIO-003 client contract to the default-allow
native path. Under the existing environment-set lock, verify the ready owned
container, selected Docker target and local image, current configuration and
projection sources, unchanged control ingress, image runtime and running
app-server. Reuse that accepted realization and its plan for connection; do not
publish a freshly compiled observation as a replacement runtime. Keep fresh
projection verification and normal activation for rebuild, changed or absent
inputs, incomplete recovery and missing processes. Strong-network launch retains
its existing controller and admission path. Do not weaken plan compilation,
Radio fences, replacement recovery, lifecycle authorization or ownership checks.

For native compatibility recording, acquire the existing lock and reread current
state. Allow only compatibility metadata and its update timestamp to differ
from the client's snapshot; verify the complete operation record and remaining
state before merging the new observation. Keep the general unchanged-state
guard strict for lifecycle and authentication operations.

Expected footprint is the existing native runtime, launch, native-client and
controller call sites with colocated regression tests, approximately 150-250
production lines. No process, store, schema, dependency, public interface or
evidence corpus is added. Validate this amendment before implementation. Prove
changed-input/ownership rejection and concurrent metadata preservation, run the
package checks, then connect additional official clients during a real Slack
turn and verify completion, unchanged runtime/route identities and clean exits.
Record the original failure and bounded results in the existing package report.

## Conversation recovery failure isolation

Validate the bounded FR-RADIO-004/SPEC-RADIO-001/TC-INT-RADIO-001 and package
amendment before source edits. In the existing Radio error, native driver and
Hub recovery code, distinguish a structurally valid correlated rejection of
`thread/read` or `thread/resume` from environment-session failure. Preserve
the public `RAD_DRIVER_SESSION` code and carry the distinction only as bounded
in-memory failure context. Do not classify by upstream message text or retain
that text. Existing malformed-response, identity, transport and enforcement
protections remain unchanged.

Use colocated driver/Hub regressions to prove response correlation, failed-task
retention and another usable conversation, including Hub recovery. Prove the
owner-visible failure and successful other/new work through the live Slack
client using matched local artifacts. Expected production footprint is three
existing Rust files plus their tests; no new interface, dependency, process,
store, durable field, history reconstruction or bulk evidence is introduced.
Keep the missing historical rollout as an explicit unavailable task unless
its original authoritative data is independently recovered.

## Verified attachment restaging

Validate the bounded session v2 amendment before source changes. Amend the
existing Rust file store, session version and direct Hub call-site fixtures;
preserve the wire operation set and durable formats. Use bounded reads and
direct file-handle verification for existing files, enforce read-only
publication, and retain typed rejection for unsafe or changed entries. Reuse
the existing Radio job/outbox state for visible permanent staging failures.

Prove same-session and reconnect recovery, lost responses, retained v1 bytes,
conflicts, link/special-file replacement, exact cleanup and version rejection.
Build matched local Hub/base images and qualify the pending live Slack file,
then repeat after Hub recovery with one agent turn and an independent content
oracle. Follow the IFC's coordinated upgrade/rollback policy and preserve
unrelated running work. Keep concise evidence in the existing WP-021 report;
this task adds no service, store, dependency or bulk evidence collection.

## Hardened-image runtime qualification correction

Amend the existing Hub verification predicate and its colocated tests in
`crates/spacesuit-provider-docker/src/provider.rs`. Require exactly one PATH
entry and permit at most one exact image CA variable; do not accept arbitrary
environment values or weaken other runtime checks. Add cases for Wolfi,
duplicate entries, missing PATH, substituted certificate paths and unexpected
variables. No additional process, component, dependency or persistent data is
needed. Validate this bounded package amendment before implementation, then
run the provider tests and native installation replacement/reconnection replay.
Use the portable `rm -f` option for ephemeral SSH-key cleanup in the existing
`docker_foundation_smoke.rs` replay; retain its deletion and absence assertions.
Retain concise results in the existing WP-021 report directory and return the
result to WP-017 qualification.

## Summary

Preserve the proven per-thread Radio state machine and provider/app-server
adapters, but replace their placement and cardinality. Establish the
backend-neutral agent-session boundary first so the Hub can run without Docker
or other runtime authority. Then extract one foreground Hub, add routing around
unchanged per-thread cores, and finally add the optional Controller,
multi-environment lifecycle, recovery, and strong-network realization.

## Portable provider-interface handoff (2026-09-10)

The owner requested a draft PR containing the agreed provider-interface work
description and all previously local inputs needed to continue in a Spacesuit
container. `handoff.md` records that description, the source baseline, the
reading order, restoration and validation instructions, and the first bounded
implementation checkpoint. `handoff-context.tar.gz` transports the supporting
canonical graph and the unchanged pinned authoring inputs at their original
paths. Primary WP-021 documents and the provider contract are directly tracked.

This preparation changes no runtime component, contract behavior, validation
rule, trust anchor, release verdict, or migration decision. The next step is
the source-to-v4 assessment and an explicit retained-state transition plan.
The implementation must still satisfy this package's front door and preserve
the existing job, delivery, deduplication, and history identities.

## Architecture delta and footprint

The 2026-09-18 native verification failed before either launch: Hub installation
succeeded, then the CLI rejected Controller enablement at the existing native
environment-set lock. The retained Controller image selection did not change.
The old verifier left the previously stopped Controller down because its
recovery covered backup errors only. Restore that exact workload and correct
the verification tooling before drawing conclusions about runtime inventory.
Keep the candidate product unchanged pending evidence identifying the competing
native operation; do not infer an owner from an empty persistent lock file or
add acquisition retries. Track the existing PowerShell verifier and a focused
test beside the other platform tests (approximately 400–600 lines including
the existing script). Include an isolated Windows file-lock fixture in that
test; only Windows execution can establish its native result. This fixture
does not identify the owner's historical lock holder or pass native launch
qualification. Add a diagnostic-only mode that queries the existing
Windows lock and bounded process metadata, without building, installing,
restarting, terminating processes, or reading credentials. Backup cleanup must
restore exactly those container IDs that were running before the backup, even
after a partial stop or copy failure. Inject failures at these boundaries and
at Controller installation; retain original backup volumes and failed results.
This adds no product code, contract, runtime resource, dependency or retry.
The subsequent instrumented Windows run passed Controller installation and
first/repeated launch with all required services Ready and identities reused
between launches. Both matched candidate services are now installed and healthy.
That result completes the native launch check; it does not identify the earlier
lock holder or justify a speculative product change.

The 2026-09-17 Controller correction separates the existing socket acceptors
and bounded connection handlers from one queued state owner. That owner alone
executes persistence, Docker operations and recovery; a short in-memory
publication lock protects validated capability snapshots, never provider I/O.
Connection-owned Fresh wait leases fence cached availability even while the
owner is blocked. Queued requests take precedence over background recovery.
Replace the current shared service mutex and contention rejection in the
Controller binary, using one private server module and its focused tests plus
the existing provider recovery comment. Expect approximately 400–600 server
production lines replacing approximately 370, with no new dependency,
process, socket, store, public field or CLI retry. Validate this bounded
amendment before source; prove blocked-work and slow-client isolation, lease
loss, actual completion, overload bounds and unchanged ownership before the
full package checks. Native Windows repeated-launch qualification remains
required and cannot be inferred from Linux tests.

The owner-approved Fresh increment adds one opt-in ordinary-user native launch
worker in the existing executable, one protected local registration record
(64 KiB maximum, 64 templates), and typed bounded claim/completion through
IFC-HOST-CONTROL-RUNTIME-002 v2. The worker resolves exact registered native
inputs and uses the existing common launch and per-environment network
controller. Keep requests and receipts in the existing bounded Controller
journal, and resource ownership/recovery in existing native environment
records. Do not add a listener, container, dependency, credential snapshot,
generic dispatcher, second launcher or reboot-autostart packaging. The
preparation bridge estimate remains 800–1,400 production lines, including at
most one new CLI module; directly affected UI and tests are additional. Source
inspection identifies 16 host files: the new commands/fresh.rs and existing
commands/mod.rs, radio.rs, runtime.rs, extensions/operations/mod.rs (the existing
PreparedProject constructor only), foundation/mod.rs, launch.rs and
controller.rs; core runtime_control/contract.rs, controller.rs and store.rs;
Docker runtime_control.rs, radio_system.rs, provider.rs and its Controller
binary, plus the existing runtime_control module exports as needed. Radio's
hub_state.rs and runtime_controller_client.rs also need the declared retained
v1/v2 transition. These small integration surfaces refine the initial 10–12
file estimate without adding a runtime component or store. Reassess any
material production-code or runtime-footprint deviation before generating it.

The final pre-implementation review estimates 1,350–1,850 host production lines:
650–850 for closed v2 types and existing Controller reservation/claim/retry/
cancel/import transitions, 350–500 for the worker and common-launch checkpoint
propagation, 180–260 for existing Docker admin waiter/import integration, and
90–140 for retained-version and partial-source verification, with some overlap.
This exceeds the original estimate; the owner explicitly approved proceeding
with the revised estimate on 2026-09-06. The process, module, registration and
storage bounds above remain the same. Radio UI/state implementation and tests
remain additional.

New task creation contains no prompt. Fresh prepares one independent
environment and a blank provider conversation; Reuse reserves a blank
conversation in the exact ready existing environment. The first later ordinary
message uses the existing ingress/StartTurn behavior and supplies the actual
Codex thread identity. This avoids an empty model turn, new driver operation
or startup content buffer. Existing provider attachment reservations and
bounded Hub lifecycle metadata own creation/delivery progress; no separate
task or transcript registry is introduced. A confirmed provider root is
reused, while the inherited pre-receipt at-least-once uncertainty is explicit.

Draft and validate the directly affected HLR/FR/SPEC, ADR-022/ARC-SYS ownership,
Runtime Controller contract, UC and contract/security/acceptance intent before
source implementation. Shared module owners remain unchanged. The owner
clarified that Fresh clones the specified source directly: show the configured
source by default and allow existing typed ref overrides such as branch or PR
number. Ordinary workspace Git/GitHub workflows manage later branches and PRs.
Use existing clone, checkout and ref-resolution behavior; no workspace contract,
component-version or public configuration extension is needed.

The owner clarified on 2026-09-07 that every actual Fresh launch or relaunch
must read the current
`spacesuit.yaml` at the registered project path. Registration authorizes the
project/path/runtime/template mapping and quotas; it does not freeze the
configuration document or the identity of the filesystem directory. Remove the
registration-time configuration-digest and directory-object checks. Keep
ordinary configuration validation and exact registered project/runtime checks.
The Controller preserves an omitted source override as omitted; the native
launch selects the configured ref or advertised repository default from its
current document. An explicit typed override remains part of the request.
An admitted retry that launches again also reads current YAML. A running
session keeps its applied configuration until actual relaunch; Refresh,
reconnect and registration recovery leave it unchanged. Existing native
configuration/workspace records describe that realization and do not pin later
launches to old file values. Preserve exact creation/environment/workspace
ownership while using ordinary launch reconciliation. The default form choice says it uses `spacesuit.yaml`
at launch; any last-reported ref is an advisory preview. No live configuration
refresh seam, configuration/credential snapshot, new dependency or store is
introduced by this correction.

The existing no-early-input rule also requires a durable cutover across live
delivery and provider history. Under the owner's 2026-09-08 amendment, post one
Ready reply and use its precise message timestamp, confirmed from its exact
authenticated post receipt or one bounded read of up to 100 replies. Keep
one typed ready-delivery disposition on the existing creation record and one
immutable input-after timestamp on the existing attachment, each at most 64
serialized bytes within the unchanged 4 MiB state limit. Reserve the needed
headroom before publication. The existing implementation is amended in
hub_state.rs, hub.rs and slack_transport.rs, with approximately 100–180 added
production lines plus colocated tests. Add no history walker, dependency,
store, process, public interface action or model/driver operation. Ambiguous
posts allow readback only; cancellation must retain the unused reservation
until publication is reconciled. History and delayed live delivery filter by
the same immutable boundary; valid input after the actual Ready reply survives
a crash before local receipt commit. Update the root through existing progress
delivery after confirmation. Preserve confirmed boundaries on upgrade, and
distinguish a persisted old root-edit attempt from a new reply attempt. Read
back the old exact authenticated marker/editor and persist its completion
before a fresh-session Ready reply or pending cancellation cleanup; its coarse
edit time grants no input authority. Native qualification must prove the exact
Ready reply and first later message; missing readback within the bounded page
is explicit uncertainty and never permission to repost.

The live Settings increment uses existing mission_control.rs,
slack_transport.rs, hub.rs, mission_control_correlation.rs, state.rs and
controller.rs, with private module visibility in lib.rs, a driver.rs read helper and existing service.rs
plumbing only where required. Keep existing driver model/effort operations and
colocated tests; update the existing Slack guide. Add no process, service,
dependency, public operation, token registry or retained-payload converter.
The durable addition is one checked u64 Settings revision and at most one
pending Settings authorization record in each existing per-thread Radio core.
The record contains the existing job identity, consumed revision, original
opaque native token and a combined digest of the exact authority and selected
operation/value. Retain no duplicate identity graph or catalog. Bound it to
1 KiB of serialized metadata per core within the
existing state-file bound; native tokens remain within 150 characters, IDs
within 256 bytes and digests within their existing representation. Clear the
record on terminal job settlement while preserving terminal jobs and logical
deduplication. Existing snapshots default missing revision to zero and missing
pending authorization to absent. New state is not promised readable by older
strict binaries; preserve it on downgrade and use a compatible binary rather
than resetting jobs or registrations.

The native view adds one transient optional descriptor per existing
HubRadioService: view ID at most 256 ASCII bytes, hash at most 256 UTF-8 bytes
without controls, original authenticated 83-byte route correlation and its
original expiry, page 0 through 9, existing 71-byte Digest, and optional existing
job ID at most 256 bytes. Retained field content is at most 931 bytes, excluding
Rust struct and allocator overhead. The closed native metadata has only route
correlation and page, at most 115 bytes. Retain no trigger, view JSON, choice
map or catalog. Clear the descriptor on matching close, replacement, expiry,
route/fence invalidation, inaccessible view, service removal or restart;
closing the view never cancels accepted work. Use the existing event loop and
compare semantic render inputs before minting random choice tokens, so idle
operation neither repeatedly updates the modal nor polls the catalog.

### Provider v4 completion (2026-09-10)

The owner authorized implementation of the PR 86 review plan. This continuation
resolves the reviewed contract conflicts inside the existing provider seam:
retain every accepted command and Hub workflow; require signed lifecycle
selection; distinguish conversation work from owner views without inventing a
conversation or job. Textual Stop/Restart opens the existing exact signed
selection surface and does not directly admit a lifecycle mutation. Delete
keeps its separate confirmation. Provider kind is an opaque bounded identity;
ingress transport is an independent capability.

Implement strict v4 wire records, camelCase variant fields and exact unique
capability sets. Static Hub controls retain their original signed correlation
on the work envelope; active-turn and pending-request controls retain it on
their typed action. Internal lifecycle interruption uses a private admission
record, never a tokenless provider request. Provider ports receive provider
coordinates only, and shared Hub projections/requests own workflow semantics;
native rendering and native response context remain adapter-owned.

Use a small private storage codec, strict historical reads and current writes
with the existing execution state machine. Advance Radio metadata to
`spacesuit.radio-state/v2`, Hub metadata to `2.0.0`, and attachment intent and
pending records to v2. Decode only the exact supported v1/v3 representation;
reject mixed old/new fields and unknown versions. Preserve all job/message/
delivery IDs, terminal deduplication, history watermarks, reservations,
generations, consumed revisions, pending requests, and uncertain operations.
Keep nested driver, session and Controller protocol versions independent.

Validate old outbound digests in their original encoding before translating
in memory; retain original encrypted records until normal settlement. Preserve
spool version, key, scope, record IDs, expiry and authenticated-data/filename
derivation. Do not rewrite raw attachment payloads or change Slack logical
message, job or multipart identity domains. Validate pending Settings with the
original authority encoding and current semantic authority; fail expired or
changed undispatched work under its original job, never replay uncertain work.
Legacy tokenless internal work is accepted only from owned storage under its
existing exact admitted authority; unsupported provenance fails visibly.

Readers support old/current metadata and payload combinations across atomic
replacement and restart. Before installation, stage a tested candidate and
take a protected consistent snapshot during deliberate writer quiescence.
Older binaries reject new metadata. Once new work or effects exist, preserve
them and repair forward; never restore a stale snapshot or re-register away
retained work. These rules supersede earlier topology-migration and downgrade
re-registration advice below. Keep the installed phone-session services alive
during development; native and disruptive qualification remain deferred.

Expected footprint: 10–14 existing Radio source files, up to three internal
files for requests, Slack rendering and storage decoding, focused tests and
direct canonical amendments. There are no new production dependencies,
processes, listeners, containers or stores. Retain the current 4 MiB metadata,
512 MiB spool and all content/retention bounds. Reuse the workspace JSON Schema
library only as a test dependency and the existing Cargo build cache.

Validate the canonical amendment before source edits. Implement conformance
and historical recovery tests, then wire/storage types, shared ingress,
workflow projection and Slack integration. Run focused tests per increment,
then formatting, workspace/all-feature tests, Clippy, trusted specification tooling and
available packaging checks on the final candidate. Report physical-platform
and native journeys independently; source tests do not accept G8R/G10/G9.

The continuation completes the earlier staged Settings boundary: new admission
uses v4 and a v2 authority stamp; historical admitted selections retain the v1
stamp encoding with current authority checks. New task submission IDs and
signed progress claims keep their original identity-domain bytes. The transient
view boundary uses the existing borrowed Rust models through one closed enum;
it does not introduce a serialized UI language or duplicate render state.
Draining output or re-registering never deletes terminal deduplication, job
identities or history watermarks.

The 2026-09-06 ordinary formatted-reply increment changes existing
slack_transport.rs, its colocated tests and the Slack guide. driver.rs may
change only to report an existing out-of-bound final truthfully through its
current failure shape; it must not pretend that incomplete output is a complete
answer. Native formatting and multipart publication reuse the existing reply,
file and retry paths. Slack owns Markdown interpretation. Add no Markdown
parser, parse tree, syntax reconstruction, dependency, HTML renderer, model
operation, field, store, process or public interface. Remove this increment's
unqualified parser implementation and its dependency entries from existing
`Cargo.toml`, `crates/spacesuit-radio/Cargo.toml` and `Cargo.lock`; this increment
owns only removal of those task-authored dependency entries in these three
files. Preserve the independent body/file delivery and truncation checks.
The owner approved the minimal native policy on 2026-09-06: send original
Markdown to Slack, split mechanically at its actual limits, permit formatting
changes across message boundaries, and show a part containing raw `<@` or `<!`
as explicitly labeled literal original text. Preserve every source character
and its order. Existing native blocks, text splitting, escaping and deterministic
part IDs implement this without a grammar or structural reconstruction. Direct
Slack Web/iPhone qualification remains open. The 65,536-character normalized
final bound remains unchanged and is a separate open completeness limit.

The 2026-09-06 notification-context increment changes only existing Radio
controller.rs, driver.rs, service.rs, hub.rs and slack_transport.rs production
code, their colocated tests and the Slack guide. A small crate-private driver snapshot
accessor checks the exact attached thread and generation before returning the
existing snapshot, with no I/O or public trait/interface change. The existing
pre-delivery callback refreshes one
bounded private field on each existing provider route from exact current
project/native-task facts. Retain only the provider conversation's five
existing bounded IDs and two boxed labels, at most 704 UTF-8 label bytes.
The conservative payload-plus-struct bound is 3 KiB per route and 24 MiB over
the existing 8,192-route ceiling, excluding allocator overhead; formatting the
reason and at most 1,000 escaped context scalars is transient. Clear or replace
the field before each batch and release it at teardown, with earlier release
permitted. It adds no map, full-binding clone, persistent field, public interface,
dependency, store, process or downstream lookup. Current labels are optional
descriptive render inputs, with no event-time snapshot or migration. The
source envelope, digest, chunk partition, message IDs, expiry, actions and
delivery/retry behavior remain unchanged.

A one-line controller prerequisite uses the existing pre-dispatch Rejection
presentation for failed attachment acquisition, which has no command ID;
the job remains Failed and its existing receipt identity, expiry and cleanup
remain unchanged.

The 2026-09-06 project-notification preference increment edits the existing Rust
Radio Hub state/authority, Mission Control projection, native Slack controls,
live policy application and focused tests. The only added durable metadata is
one private global `HubState.notification_control_revision: u64` in the existing
state file, serialized as `notificationControlRevision`; it adds no field to a
public project-route/provider interface, per-project map, token registry,
process, service, store, dependency or new evidence system. Default absent
revision fields to zero on read. A prior strict reader does not accept the new
field; older-binary rollback requires deliberate local re-registration instead
of an in-place downgrade of amended state. Normal restart preserves the
committed revision. Keep progress delivery and authoritative-event delivery
changes outside this increment.

The 2026-09-05 Home/task-navigation increment edits the existing Rust Radio
renderer, Hub projection, navigation correlations, and their focused tests.
Pending requests remain owned by existing per-thread cores; views and exact
permalinks are bounded transient render inputs. It adds no process, persistent
component, store, dependency, runtime artifact, or public interface. Existing
signed target/generation/writer fences apply. Validate the canonical amendment
before implementation, then prove attention classification, deterministic
pagination and stale recovery, Block Kit bounds, direct exact-task links, and
mobile/Web behavior. Preserve the complete requested interface acceptance
scope beyond this increment.

The direct Home Answer/Review increment extends only the existing Rust Radio
driver pending entry, shared Hub/Mission Control projection, Slack native
launcher/modal handling and focused tests. Retain already-normalized display
content transiently alongside an existing pending request and join it to
current Radio authority. Reuse existing question/inner-approval response
actions, content limits and upstream resolution; do not add public interface
types, payload persistence, outbox retention, dependencies or processes. Enforce
the eight-display/256 KiB driver bound and 16 MiB Hub aggregate bound defined
in SPEC-RADIO-003-MISSION-CONTROL with a small shared in-process counter and
allocation leases as needed; projection clones share immutable bodies.
Overflow refuses only a new display copy without eviction or request changes.
Expire each display within 24 hours of its initial in-memory admission without
removing pending metadata; also honor existing request/turn/route cleanup.
Home and modal handling never extend or reissue existing correlations, and
baseline upstream replay/recovery may still issue fresh authorized correlations.
Pass full canonical validation before source implementation. An unavailable
preview preserves pending attention and exact task recovery; it never
substitutes a summary or another request.

The owner's client-parity direction keeps task projection, attention,
pagination, command and lifecycle semantics, pending-request resolution,
authorization and notification policy in shared code. Slack-specific work is
limited to its transport identity, wire events, links, native controls,
rendering and delivery. Future Discord/Matrix adapters consume the same shared
view/intents and capabilities. Extend the existing normalized boundaries as
needed for accepted features; add neither another implementation of the rules
nor a speculative plugin/adapter framework.

- New resident process: one Rust `spacesuit-radio-hub` container/pod when Radio
  is enabled.
- Optional resident process: one Rust `spacesuit-runtime-controller`
  container only when remote lifecycle is enabled.
- Optional native process: one ordinary-user Fresh launch worker only when
  explicitly enabled; it reuses the existing executable and native launch.
- New environment process: one minimal Rust agent-session endpoint baked into
  the project image; it holds no provider/runtime credential and exposes only
  its frozen session contract.
- Stores: one bounded embedded Hub state/outbox and one bounded Controller
  journal. Existing per-environment workspace and Codex volumes remain the
  authoritative durable data.
- Internal concurrency: the same Hub process isolates its private admin/state
  owner from a live-I/O worker so blocking provider, agent-session/app-server,
  or Controller calls cannot block local lifecycle control. This adds no
  process, service, store, broker, or interface.
- Interfaces: environment session and runtime controller. Provider and Codex
  contracts remain separate existing seams.
- Dependencies: no interpreted runtime, database server, broker, cloud
  service, operator, or CRD.

These processes separate provider, workload, runtime and native preparation
authority. Existing retained lifecycle uses the Hub/Controller processes and
stores; registered Fresh additionally uses the explicitly approved native
worker and bounded local registration record above.

## Contracts and migration

- Ordinary formatted replies preserve durable envelope/job/command/presentation
  identities. Use a private versioned domain for deterministic final-reply
  provider-part IDs so changed rendering cannot reuse a prior part's
  deduplication ID for a different source slice or partition. Prefer draining old output before
  upgrading; retained output may repeat under the existing at-least-once
  guarantee. Add no persisted render-format field, store or migration.
- Project notification preferences reuse the existing private Hub state owner
  and signed correlation mechanism. Exact installation/application, registered
  owner, project/channel, current notification-control revision and selected
  closed policy are bound under a distinct purpose and existing expiry.
  Current project-only authority suffices with Radio enabled; no environment,
  app-server or Controller capability is required. The only compatibility
  change is the private persisted revision described above, with no public IFC
  or schema amendment.
- Freeze `IFC-ENVIRONMENT-RADIO-SESSION-001` before moving the driver. It
  carries stable identities/generation, bounded app-server frames,
  attachments, result drops, errors, and health; it never carries provider or
  lifecycle authority.
- Freeze `IFC-HOST-CONTROL-RUNTIME-002` v2 before exposing Fresh. Preserve
  observe/retained stop of exact registered environments and default-allow
  restart; add only registered Fresh creation and its exact cancellation/
  settlement. Native host/template registration and worker claim/completion
  use fixed local admin operations. Replacement repository, untyped ref, path, resources,
  images, mounts and session authorization remain outside remote requests.
  Preserve existing receipts, pending operations and imported environments
  across the declared state transition; do not reset retained state or deploy
  incompatible components against it. Private keys never cross this interface.
- Revise `IFC-RADIO-PROVIDER-001` additively or with a declared major version
  so provider IDs are opaque values rather than a Slack-only type.
- Do not build a permanent migration framework for the unreleased native-host
  Radio state. Locally re-register the existing test installation, while
  preserving authoritative Codex/workspace volumes. This avoids shadow support
  for the discarded topology.

## Ordered implementation

The 2026-09-04 direct Remote pairing amendment follows the bounded sequence in
`docs/project/remote-pairing-plan.md`: prove direct enrollment and code issuance,
reuse existing app-server and Slack transports, implement launch/later private
pairing, and complete available validation before merging the bounded PR.
The owner explicitly deferred phone pairing, retained phone reconnect, and
cross-client phone continuity until their intended account is available; those
acceptance cells remain unproved and do not close the final qualification gates.
It adds no resident process, store, or environment-session interface.

### 1. Canonical correction

Update architecture, module ownership, FR/SPEC/IFC/TC artifacts, threat model,
work-package graph, and gates, including the `ADR-023` app-server-authoritative
connect-at-any-time client boundary. Keep G9 release qualification intact.

### 2. Agent-session boundary

Extract the current private app-server/file wire into a small backend-neutral
protocol and Rust endpoint. Authenticate a unique environment route, validate
stable identity and generation before frames or bytes, and enforce existing
frame/file/count/path bounds. Bake the endpoint into the base image. Replace
Radio's direct Docker wire and remove its Docker-provider dependency.

### 3. Foreground Hub and installation stack

Move provider retry, health, service construction, and foreground loop out of
`spacesuit`. Add protected file-mounted credentials/content keys, explicit
state roots, single-owner fencing, a minimal Hub image, and the local
`spacesuit-system` stack. Runtime restart policy owns restart. `spacesuit`
performs bounded one-shot bootstrap/control and exits; no host management
listener is needed.
Keep private admin acceptance, validation, and durable state commits isolated
from blocking Slack, agent-session/app-server, and Runtime Controller I/O in
one Hub process. Publish committed revisions to the live worker and require an
observed-revision quiescence boundary for stop and unregister.

### 4. Multi-route and Slack Mission Control

For live Settings, amend only this WP-021 spec/plan/tasks bundle,
SPEC-RADIO-002/003 and the directly affected TC-ACC-RADIO-003 and
TC-SEC-RADIO-004 intent. FR-RADIO-010 and the accepted provider/driver
interfaces continue to define the outcome and target. Run focused schema and
trace validation while drafting and full canonical validation before source
implementation. Treat view opening/dismissal as read-only native interaction;
its transport receipt is not an acknowledgement of accepted durable work.
Every actual setting selection retains immutable ingress persistence and one
stable durable job before acknowledgement or dispatch.

Use a shared current-thread/catalog projection and provider-native rendering.
Selections apply immediately and independently, explain that they affect the
next turn, and refresh both model and effort after confirmed success. Add no
per-selection confirmation or atomic Save. Do not
infer current effort from a catalog default, publish a model turn or create a
new conversation reply merely to open/close Settings. Missing or stale current
facts remain explicit. Keep raw Slack modal objects out of core authority.

Authenticate exact current owner/provider/attachment/project/environment/
session/app-server/thread/plan/generation/fence/capability, existing expiry,
the selected live operation/value through the existing opaque-correlation
mechanism. Native normalization retains the opaque token;
resolved model/effort values are trusted internal operations. Atomically
consume revision R, persist the pending stamp and admit its stable job in the
same existing core-state commit; its resulting revision is R+1. Deduplicate
the original logical event before testing single-use state. Reject a different
event reusing the token, overflow and competing unsettled Settings operations.
Do not use turn-only pending-interaction records or require an active turn.

Use the existing dispatch path to compare the admitted stamp with current exact
core and driver-route authority, selected action/value, revision and original
expiry. The existing driver then refreshes its catalog and validates the chosen
model or effort against the current thread model before mutation; no separate
Settings dispatcher or catalog read solely to compare a historical catalog is
needed. Require the existing matching thread/settings/updated confirmation.
A failed or uncertain write
must not dispatch an uncommitted in-memory candidate; recover committed state
before accepting further Settings work and never replay an uncertain command.
Prepare native admission on a candidate core, publish it only after the existing
state write succeeds, and remove/recover the exact route service on a storage
uncertainty before its next pump. Do not keep a dirty candidate or continue
writing from an old in-memory revision after an uncertain commit.
Opening, closing and rejected input consume no revision. An accepted unchanged
choice consumes its token but is not reported as a setting change. Keep native
Slack Web/iPhone proof separate from automated checks, and retain only concise
redacted outcomes.

Open a Close-only loading view before the catalog call. Read the fresh ordered
catalog vector for model-bearing renders and drop it afterward; the driver's
lookup map is not server ordering. Reuse original launcher expiry for choices
after rendering, pagination or setting changes. Native success refreshes the
current view after durable settlement without routine chat Status or a false
delivery receipt; real mutation failure keeps the existing durable Attention
output. Legacy catalog messages remain complete inert ordered text with a Home
Settings instruction instead of raw native selectors. Preserve existing typed
text command grammar without claiming new slash-command parity.

For ordinary formatted replies, amend only FR-RADIO-002, SPEC-RADIO-002,
TC-ACC-RADIO-001, the directly affected SPEC-RADIO-003 context clause and this
WP-021 spec/plan/tasks bundle. Run focused authoring checks and full canonical
validation before source implementation. Implement native inert formatting and
mechanical splitting against actual wire/block limits, including final text
with authorized result files. Use the owner-approved native policy in
SPEC-RADIO-002: no local Markdown interpretation, permitted formatting changes
across splits, and literal original text for parts containing raw Slack control
syntax. Preserve every source character and source order, current notification
policy, exact routing and retry behavior. Publish body parts before completing
file publication, without a duplicate initial comment; mark Delivered only
after both complete without a provider truncation warning. Existing bounded
retry may continue after failure. Prove part-ID/source-partition consistency across retry
and renderer upgrades. Keep native Web/iPhone verification and the unresolved
final-text scalar limit explicit.

For current notification context, amend only SPEC-RADIO-003-MISSION-CONTROL,
TC-ACC-RADIO-003 and this WP-021 spec/plan/tasks bundle. Existing
FR-RADIO-011-NOTIFICATIONS already owns exact project/agent/reason and bounded
optional descriptive content. Run focused authoring checks, review the exact
footprint and pass full canonical validation before source implementation.
Refresh or clear context before every delivery batch, including normal,
drain, recovery and acquisition branches, using exact current route,
attachment, core/driver, session, thread and fence authority. Derive the reason
from the original presentation. Decorate only the first already-rendered
request and its existing block card or file initial comment. Preserve the
owner mention, all source chunks/IDs and existing actions. Enforce the SPEC's
raw/escaped bounds against the actual first request; optional context that
does not fit leaves original delivery unchanged and remains an unavailable or
failed full contextual-preview qualification case. Retain the remaining owner
acceptance and native-surface observations explicitly.

For routine progress, amend only FR-RADIO-011, SPEC-RADIO-002/003,
TC-ACC-RADIO-001/003 and this WP-021 bundle; pass focused authoring checks and
full canonical validation before implementation. Remove the private
controller progress buffer and its timed outbox staging while retaining exact
event validation, current event acceptance and the existing bounded driver
snapshot/Home refresh. Keep final answers, actionable requests, active-turn
controls, requested results and already durable presentations on their current
delivery path. Pinned Codex terminal notifications carry the retained final
assistant item independently of progress deltas; verify that input shape in
the existing driver tests before claiming answer preservation. Production
changes stay in Radio controller.rs; use existing colocated driver/service/Hub
tests as needed and update the Slack guide. Add no text cache, persistent
field, interface, dependency, store, process or status-card mechanism. Prove
normal and drain paths, time advancement, exact-target rejection, bounded Home
updates, terminal delivery and durable retry; record native Web/iPhone proof
separately. Preserve the existing public progress shape and timing ceiling for
already durable delivery without manufacturing new progress posts.

For project notification preferences, first review the seven directly affected
canonical artifacts and pass full canonical validation before source edits.
Render the three existing labels and saved value in project detail. Validate
actual native owner/installation identity, exact current registration and the
signed purpose/revision/selected policy before using the existing state owner's
whole-state compare-and-swap commit. On conflict reject and refresh without
replaying the old choice. Checked-increment the global revision for each actual
policy change, new project/channel registration and successful detachment,
including local administration; no-ops, duplicates, denied or failed operations
advance nothing. Commit policy/registration and counter atomically before
semantic save success; transport acknowledgement alone may precede storage.
Treat a lost reply or uncertain commit/readback as uncertain until a fresh
committed-state read establishes the value, without replay. When a stale opaque
token cannot authenticate its original project, recover through Projects and
explicit selection/refresh rather than retaining token targets.
Exhaustion fails before candidate mutation. Apply the committed policy through
the existing live provider delivery state, preserving route-service instances,
connections, writer fences, pending displays and work. Keep local policy-only
reconciliation from replacing an otherwise unchanged service. Make no
environment-session/app-server/Controller call for preference viewing or saving;
refresh Home from committed state and preserve Needs you independently of Off.
Independently requested lifecycle detail remains separate and cannot become a
notification-preference prerequisite.

The current interface increment opens Home on Needs you and exposes All work
and Projects. Derive pending attention from authoritative Radio requests,
render compact objective-based Task rows, distinguish Reply ready from Goal
complete, and retain detailed controls through progressive disclosure. Sign
complete ordering cursors; reject stale anchors/order changes. Resolve only
authorized visible conversation links on requested views, with no idle polling.

For direct Answer/Review, build the shared descriptor from exact current core
authority and available driver pending content. For several requests, Home's
Review requests opens task detail with bounded per-request buttons; preserve
the existing full signed correlations and Home row/block budget. Authenticate
native Home launchers, resolve
their signed opaque attachment/request selection and revalidate the same
current authority again on submission. Open the existing native question or
approval control with inert actual normalized text; approval reason/command
text is not a complete command/diff preview. Opening and dismissal do not
answer or consume a request. Preserve first-response-wins across official
clients and invalidate resolved/expired controls. Distinguish native request,
Radio interaction and display lifetimes: enforce the display's own 24-hour
maximum plus existing request/turn/route cleanup without deleting pending
metadata on display expiry. Join only current core authority, preserve existing
upstream replay/recovery and correlation issuance, and never replay/refill
solely to repopulate display content.

Keep one proven `RadioCore` per Codex thread. Add a small route registry and
router above it for installation/project/environment/thread/provider
attachments, ACLs, and notification policy. One Slack connection serves all
routes. Implement natural project-channel/root-thread behavior, New/Fork/
Resume/Archive/Delete, exact Codex Status, model/effort, App Home, concise
cards, notifications, and CLI/Desktop/Remote/Radio access to the same
authoritative app-server and exact thread at any time. Client presence and
disconnection are not admission inputs; upstream may retain both connections
or cleanly displace one, and a displaced client can later reconnect to the same
thread.
App-server state and exact request/turn correlations determine operation
outcomes. Remove normal pair/bind and handoff ceremony.
Drive Slack ingress from Socket Mode events rather than periodic provider
history polling; reserve history reads for bounded reconnect reconciliation.
Keep one push-driven provider connection open for the lifetime of Radio,
including when no environment is registered, so later provider events can be
accepted. When no registered environment or admitted lifecycle job remains,
schedule no history read, environment session, app-server, or Controller call.
A registered but unavailable retained environment may accept an exact inspect
event, or an eligible default-allow restart event, without idle downstream
polling.

### 5. Optional Runtime Controller and multiple environments

Move shared lifecycle logic behind the closed controller interface. Deploy the
controller only after explicit local enablement, communicating with Hub over a
private authenticated path. Register exact locally launched environments and
add generations, idempotency, ownership labels, retained stop, and
default-allow restart. Reject default-deny restart before mutation and direct
the owner to local `spacesuit launch`; `WP-023` owns its remote equivalent.
Use literal `default` for omitted session selection while adding explicit environment-instance IDs and
independent workspace/Codex volumes, SSH/session credentials, ports, networks,
and generations through local launch. The initial remote interface exposes no
new-container or override operation.
Checkpoint G's owner-approved Stop/Delete correction fences the exact route,
finishes or cancels its live worker's current bounded I/O, drops its services,
and dispatches the existing Controller operation. Runtime shutdown terminates
unfinished work without task contact or waiting for completion, approvals or
delivery. Remove automatic per-task Stop jobs/ingress, fresh native Idle proof,
and the Delete-only observation used to bypass that proof. Keep exact ownership,
durable original-request recovery, retained saved data, uncertain-command
non-replay and local worker-revision acknowledgement. Restart keeps its behavior.

Expected footprint: removals and focused regressions in existing Radio
Hub/controller/service/driver and directly unused helpers, directly affected
canonical Stop/Delete text and the existing user guide. No new production file,
wire format, process, store, dependency, timer or evidence corpus. Reuse the
owned fixture and remove it normally after live qualification. Validate before
source edits. Existing installed artifacts remain the rollback option; never
reset durable state to manufacture success.

Successful local relaunch exact-registers and revalidates the route before it
is ready. Full environment removal first completes exact owned runtime cleanup,
then generation-fenced idempotent local deregistration removes the Controller
profile, Hub route/thread/attachment/outbox/lifecycle records, bounded per-route
artifacts, and Hub-owned SSH identity. An already absent route does not excuse a
matching retained Controller inventory from cleanup.

### 6. Recovery and strong-network integration

The issue 113 correction uses the existing bounded reconnect reads to reconcile
the exact retained turn before classifying its outcome. A completed, failed or
interrupted turn returned by `thread/read` or `thread/resume` enters the same
terminal-event and durable presentation path as a live notification. A proven
still-active turn remains active, including when current authenticated runtime
observations advance. Rebase only the same stable route under unchanged
authorization; preserve job/command/turn identity and invalidate superseded
pending interactions. Missing proof remains visibly uncertain and is never
replayed. Recovery has no authority to send `turn/interrupt`.

Keep this correction in the existing Radio driver, controller and state code,
with focused tests in those modules. Expect at most 250 authored production
Rust lines changed and no public contract, persistent field, dependency,
service, store or polling loop. Validate the bounded canonical amendment before
source edits; prove terminal delivery, active continuation, no replay or
interrupt, crossed identity rejection and durable retry with deterministic
tests. Physical Mac replay remains a separate unproven observation.

Reconcile retained Codex threads with `thread/list`/`thread/read`, report
uncertain turns without replay, restore Hub routes and Controller journal, and
permit separately confirmed exact Delete through the native removal flow as
specified by the 2026-09-08 amendment below. Give each environment one isolated control network.
Normal/default-allow mode retains only explicitly configured engine authority.
Strong/default-deny mode allows model, explicit project, private Hub session,
and non-raw engine routes admitted by its effective plan, and rejects raw
host-engine access before mutation. Test provider, raw and unconfigured engine,
controller, and cross-project denial from a malicious agent.

### 7. Provider seam and handoff to WP-022

Keep ingress transport, normalized event, authorization/router, normalized
presentation, and provider output separate. Socket Mode remains the only Slack
transport here; HTTPS and Discord are later adapters. Update WP-022 to consume
Hub logical rooms without adding orchestration.

## Testing strategy

The missing-compute local-relaunch correction stays within the existing CLI
Radio/runtime recovery code and colocated tests. It reuses existing exact
Controller deregistration, Hub quiescence, native durable acknowledgement and
ordinary launch registration. No process, store, state field, public interface,
dependency or additional runtime artifact is introduced. Prove the reported
container-only removal followed by launch preserves the retained workspace
and Codex storage and restores actual readiness; record that result separately
from the remaining package qualification journeys.

- Notification-context tests cover exact current joins, missing and changed
  labels, original-event reason after status changes, every pre-delivery path,
  first-message/native-block/file-comment placement, mention/markup safety,
  raw/escaped/native limits and unchanged durable source/digest, source
  partition/IDs, expiry, metadata, actions and retry. Prove unrepresentable
  optional context neither damages delivery nor passes full contextual-preview
  qualification. Run focused Radio tests and complete package acceptance
  commands; record Slack Web/native iPhone and any unmet context cases
  separately without a guaranteed-push claim.

- Stop/Delete tests cover current authority, durable route fencing, actual
  worker I/O release and Controller dispatch with active/approval-waiting or
  archived/deleted/unavailable tasks and pending delivery. Preserve saved data,
  held-control validation, uncertain-command non-replay, original lifecycle
  recovery and conflicting admission. Test runtime failure, running/absent
  compute Delete and live Slack Stop/relaunch/Delete.

- Project preference tests cover the three choices, current saved display,
  empty/unavailable projects, disabled/unhealthy Controller and zero downstream
  calls; exact native owner/installation/registration and signed selected-policy
  checks; no-op/duplicate/concurrent changes, whole-state conflicts, A-to-B-to-A
  and reused-ID registration; absent-field legacy reads, durable restart,
  failed writes and checked counter exhaustion. Preserve other-project policy
  while allowing globally stale controls to require refresh. Prove live
  service/connection/fence/pending-request continuity and record Slack Web and
  native iPhone selection evidence separately.
- Direct Home tests cover actual question/options and supplied approval text,
  multiple-request selection, launcher and submission identity/fence/expiry
  rejection, no response on open/dismiss, official-client resolution races,
  exact content/cache boundaries, deterministic overflow, 24-hour display-only
  expiry and cleanup, and unchanged supported replay/recovery versus
  unavailable content. Prove old expired tokens stay invalid when baseline
  recovery issues a fresh authorized correlation. Prove no added durable request
  content or delivered-outbox retention; record Slack Web and native iPhone
  usability separately. Existing outer-authority approval limits remain tested.
- Contract tests cover both new IFCs, provider normalization, bounds,
  identity/generation fencing, idempotency, and typed failures.
- Existing per-thread Radio, Slack, delivery, attachment, result, Radio-lease, and
  app-server driver tests are retained rather than rewritten.
- Focused integration tests cover one Hub/two projects/many threads, two
  locally launched environments for one project, disabled/enabled Controller, Hub/Controller/
  environment failures, recovery without replay, and hostile network probes.
- Lifecycle integration stalls each external I/O boundary while proving Hub
  admin responsiveness, proves push-driven Socket Mode stays available with
  zero history/environment/agent/Controller calls after the last environment/
  profile is removed, proves zero idle downstream work for an unavailable
  retained environment, and injects crashes/retries at
  route-unavailable, worker-quiesced, Controller-unregistered, Hub-unregistered,
  SSH/artifact removal, and local-record-finalization boundaries.
- Live acceptance uses Windows 10 Docker Desktop and Slack; official CLI,
  Desktop, Remote, and Slack must each connect to the same app-server and exact
  thread without a prior-client disconnect precondition. Connect a new client
  while another is connected, accept either upstream coexistence or clean
  displacement, and prove the displaced client can reconnect and continue the
  exact thread. The journey covers current-thread visibility, ordinary turns,
  status, steer, interrupt, pending-request correlation, stale controls, and
  recovery without replay. Full macOS
  Docker Desktop/OrbStack qualification remains deferred to the owner's
  physical MacBook Pro. Kubernetes control-plane realization remains outside
  this package; WP-012's external kubeconfig journey is not a Runtime
  Controller qualification.
- Evidence is the concise command/outcome section in one WP result. No test
  product, runner, verifier, mirrored implementation, or bulk corpus is added.

## Operations and observability

- Hub status separates provider health, route health, Codex status, and
  Controller capability.
- Logs use stable redacted IDs, generations, transitions, and typed error
  codes only; no prompts, provider content, credentials, file bytes, or hidden
  reasoning.
- Hub failure cannot stop environments; Controller failure cannot stop
  existing Radio thread control; environment failure affects only its routes.
- Retained stop makes the exact route unavailable until local relaunch has
  exact-registered and revalidated it; full removal leaves no exact environment
  route/profile/artifact/SSH registration to display or dispatch.

## Rollout and rollback

The unreleased native-host service is replaced atomically during development.
Rollback restores the previous binary and locally re-registers Radio without
deleting workspace or Codex volumes. Hub/Controller image upgrades are
explicit and leave project environments running. Final release remains
blocked until all required G8R, G10, and G9 cells pass.
For the private notification-control revision addition, a prior binary's
strict state decoder cannot read amended state; preserve the existing durable
state for recovery and deliberately re-register if downgrading. Do not reset
the revision or discard it during ordinary restart with the current binary.

## Readiness checklist

- [x] Owner-approved architecture and activation are explicit.
- [x] Incompatible ADR and gate/package dependencies are identified.
- [x] New IFCs and threat-model changes validate.
- [x] Agent session removes Docker authority from Radio.
- [x] Hub and Controller images contain only the declared Rust components.
- [ ] Every required qualification journey passes with concise evidence.
- [x] All directly affected Fresh contracts and test intent pass full canonical
  validation before implementation. The owner's final source selection reuses
  the current workspace contract and requires no automatic task branch.
  Trusted preflight passed on 2026-09-06 at 91fd74ce8a4b3d58ad2549ef486cb485ed6c3900
  against 9ebcb3ab4581d9160faaabe082edbba9e976e12a (validator exit 0, 302312 ms).

## Selected-environment Delete implementation delta (2026-09-08)

The owner approved separately confirmed deletion of one selected environment.
Use IFC-HOST-CONTROL-RUNTIME-002 v3 and reuse the existing native worker, common
CLI full removal, native/provider records and Controller/Hub bounded journals.
Add no process, listener, store, dependency, source module, generic dispatcher
or alternative cleanup implementation. Delete freezes one exact registered
resource set; it does not read YAML, choose source refs, create an environment
or remove the project registration.

Expected production changes are approximately 900–1,500 lines across existing
files: core runtime_control contract/controller/store and exports; Docker
runtime_control, provider cleanup, radio_system and Controller binary; CLI fresh, radio,
extensions/operations and the existing runtime record helpers if required;
Radio hub_state, hub, runtime_controller_client, mission_control, slack and
slack_transport plus exports if required. Tests stay colocated and the existing
Slack guide documents enablement/confirmation/outcomes. Reassess a material
deviation before generating it. Canonical edits are limited to this bundle
and its direct HLR/FR/SPEC/interface/ADR/architecture/security/UC/testcase/G10
acceptance chain; retain only concise evidence in the existing WP-021 report.

1. Validate this complete v3 amendment before source implementation. Preserve
   existing v1/v2 nested requests/receipts and active claims; migration adds
   only optional bounded Delete metadata and explicit current capability.
2. Add v3-only Delete request/outcomes, native claim and completion on the
   existing pending mutation and private admin boundary. Old Fresh-only waits
   grant no Delete capability. Serialize all mutations; freeze request, host
   generation, profile and immutable resource-set fingerprint before claim.
3. Let the existing worker match exact native state under normal removal locks,
   construct the existing preview and call common full removal. Permit only
   its matching claimed Delete to pass the otherwise unchanged pending
   deregistration guard, after provider absence proof. Preserve intent until
   Controller/Hub/native cleanup completes; recover the same owned resource
   set or proven already-removed subset after crash.
   The common provider cleanup preflight freshly verifies every remaining
   recorded resource and accepts proven absence of removed components. Keep
   the original bounded completion fence in the existing terminal receipt for
   duplicate checks after registrations are removed.
4. Add separate native Slack Delete confirmation using existing signed opaque
   lifecycle scope. Revalidate current owner/capability/generations, reuse
   route fencing and worker I/O release, show pending/uncertain state and reject
   conflicting lifecycle actions. Preserve only this Delete's bounded result
   record through environment unregister, and publish Deleted only after the
   complete authoritative receipt.
5. Use meaningful contract/native cleanup and Hub/Slack regression cases for
   identity/confirmation rejection, partial effects, each durable cleanup
   boundary, duplicates and migration. Run package acceptance commands on
   Windows and Linux, build/verify matched Controller/Hub/native artifacts,
   and perform approved live Slack Delete only on the environment created by
   this task after Fresh/Reuse verification. Preserve other environments.

Rollback may use an older binary only after its readable pending operations
are settled; never discard v3 Delete intent or rewrite nested receipts.
Delete is unavailable without its current capable native waiter. Controller
or worker loss leaves exact pending cleanup visible and does not stop other
running environments. The native iPhone and deferred platform claims remain
unproved until separately observed.

### Automatic Radio setup on project launch (2026-09-10)

The owner requires zero additional Radio setup during ordinary project launch.
The owner supplies the Slack app/bot credentials, required grants and immutable
human owner identity in `spacesuit.yaml`. Slack authorization is provisioned
input; no authorization, project/channel selection, registration-code exchange,
manual registration or SSH-key operation is part of launch. The actual resolved
project is the project being launched. Explicit Radio disablement and panic
remain effective.

Launch synchronizes the configured credentials and uses `radio.slack.owner_user_id`
(the expanded internal spelling is `ownerUserId`). This optional field preserves
existing configured installations: a matching retained provider owner may supply
it for an existing registration, but a fresh installation requires the configured
identity. The owner cannot be inferred from bot identity, Git author, display
name, email or the first workspace member. Slack validates the bot/workspace;
the authenticated Socket Mode hello supplies the app identity.

The Hub automatically reuses the exact matching provider/project registration,
retains established IDs, ACLs, notification preferences and environment defaults,
and creates a private project channel when needed. Managed channel names are
bounded and deterministic from the actual project and provider installation.
An unregistered channel is adopted only with verified private/non-Connect,
app-created provenance and its exact managed identity; name collisions never
grant authority. The Hub adds the configured owner without a separate invitation
step, verifies the resulting channel and membership, and commits its immutable
channel ID before launch reports Radio Ready. Archived owned channels are restored
when the provider permits it; otherwise the same automatic replacement path
handles them as unavailable destinations. Slack currently documents that bot
tokens cannot unarchive conversations, so launch must never depend on that
operation succeeding or request a user token.
Unavailable former channels remain explicit historical destinations for retained
work; replacement channels do not rewrite accepted jobs, receipts or outbox IDs.
Conflicting records for unrelated owners/workspaces never become authority for
this project. Compatible stale registration aliases are reconciled automatically;
unused conflicting records may be retired only with proven ownership and no
retained references. No bulk reset or re-registration of admitted work exists.

Before network effects, persist one bounded setup intent for the project in the
existing Hub metadata. The existing live-I/O worker performs provider calls;
private administration and state ownership stay responsive. Persist the observed
channel before owner invitation/route completion. Reconcile a lost create reply
by the same deterministic channel and creator; a repeated launch, concurrent
request or Hub restart creates no second project channel. Retry transient failures
with bounded backoff and honor Retry-After; readiness is reported only after
verified completion. No prompt, model turn or startup message buffer is added.
The exact bot grants add `groups:read` and `groups:write` to the existing five
scopes, covering private-channel inspection, creation and invitation; an
unarchive attempt may reconcile a provider-supported restoration.
The app token remains exactly `connections:write`; no user-token grant is added.

Local launch also repairs Hub SSH identity loss. Recover the public key from a
valid retained private key when possible. When retained private material is
missing/unusable, allocate one deterministic replacement identity, preserve the
old identity until settlement and record the exact replacement in the existing
native credential journal before installing its public key in the verified owned
environment. This explicit repair path permits an exact credential successor in
the same compute generation; general same-generation credential substitution
remains rejected. Reconcile the Controller public readiness when its credential
changes, preserve process/work identities, and retire the previous credential
only after the exact Hub route and Controller public readiness have moved forward. Unsafe paths and foreign
ownership are errors, never permission to overwrite another identity.

Automatic setup introduced Hub metadata `3.0.0` for bounded pending setup and
historical channel ownership, with strict reads of `1.0.0` and `2.0.0`. The
runtime-authority correction below advances current writes to `4.0.0`. Retained provider-v3/v4
payload handling, native operation journals, limits and uncertain-work rules
remain unchanged. No new process, service, listener, dependency or data store is
introduced; the existing 4 MiB Hub metadata bound and project bound still apply.

Implementation footprint: existing configuration parser/expander and two runtime
schemas; native launch/radio/credential journal; Hub state/runtime/SSH store;
Slack transport, grant declaration and manifest; one small internal setup record
module if needed; colocated tests and directly affected docs/canonical artifacts.
Use the existing Cargo/Docker caches and keep installed phone-session services
running. Validate this amendment before production edits, then run targeted
launch/setup/recovery tests and the complete package acceptance commands.

### Provider version correction (2026-09-10)

Post-commit validation found that the prior handoff completion changed the v4
contract without increasing its version. Publish the completed boundary as v5,
with strict private reads of actual v3/v4 retained records and their original
digests and Settings stamps. Keep raw spool bytes, identifiers and expiry
unchanged. This supersedes the v4 writer references above; no workflow or
provider implementation is added. The automatic setup metadata transition
was Hub v3 with strict v1/v2 reads; the runtime-authority correction below
defines the current Hub v4 writer and retained v3 migration.

### Complete SSH launch repair (2026-09-10)

The missing-key acceptance includes the verified environment's SSH host pair.
Local launch derives its public half from a valid retained private key, or
regenerates that exact owned pair when its private material is missing or
unusable. Retained remote restart still requires its recorded host identity.
The private ensure-environment-credential request may carry the endpoint and
host public key freshly observed by the trusted runtime provider. A changed
pin allocates the same deterministic Hub credential successor; it never
silently overwrites an established pin. Native launch journals that successor,
installs its public key, reconciles Controller public readiness, and defers retirement
while the optional Controller still references the old credential. The
additional production footprint is the existing Docker SSH launch method and
its colocated tests. No new process, store or public operation is introduced.
Private enable-for-launch distinguishes first setup from explicit local
Disable/Panic; only explicit local enable clears those retained choices.

### Revalidate Radio when reusing the network controller (2026-09-11)

A healthy cached network controller must not bypass automatic Radio setup.
Before returning its existing handle, local launch synchronizes the current
project's configured Slack credentials and completes project setup, then asks
that same authenticated private controller to reconcile its environment SSH
and Radio registration through the common activation code. This request has
no credential, selector, path or provider payload. Preserve the resident
controller, its network admission and attached clients; refresh its retained
readiness record only after registration. Fresh registration still uses its
existing exact claim and completion path. Failure is visible and cannot reuse
a stale Ready record. Add one closed private control action, advancing only
that private controller protocol from 1.4 to 1.5, and reuse the existing long
operation timeout. The additional authored file is the existing native
foundation/controller.rs with colocated request-boundary tests; no new
public action, process, service, listener or store is introduced. Validate this
bounded completion before implementation and rerun the package checks.

### Single runtime authority and independent clients (2026-09-17)

The owner explicitly approved full implementation of the architecture correction
in this task. It supersedes the held counter-recovery patch. The Controller owns
runtime-management revisions; the Hub discovers capabilities and owns only its
routes/credentials/jobs; an authorized compatible client connects independently.
ADR-022 and SPEC-HOST-CONTROL-009 define the boundary and recovery behavior.
Preserve global plan freshness, exact ownership, mutation fences and pending work.

Implement in existing Controller provider/admin, native runtime/radio/launch,
provider app-server discovery and Hub state/runtime files with colocated tests.
Advance the existing native network-controller private contract to 1.6: its
Radio reconciliation now depends on Controller-owned inventory, so launch must
replace a retained 1.5 management process through its existing shutdown/start
path. Reuse the verified running app-server and retain data; old management code
must not call the removed Hub profile API. Client app-server/session contracts
do not change.
Expected footprint: roughly 12–15 production files, replacing synchronization
code with Controller reconciliation, direct discovery and derived capability
use; no new service, listener, database, dependency or retry loop. Keep the
private legacy import for retained/Fresh compatibility; add closed private reconcile/release
actions without caller profile revisions. Public runtime v3, provider
v5 and session contracts remain unchanged. Hub private state becomes v4 with
bounded read migration from v3 and no duplicate runtime inventory. The existing
Controller state retains one revision high-water mark across retirement; legacy
state defaults it from zero plus current inventory, and no tombstone registry
is added.

Use the existing protected backup/quiescence and forward-repair policy for
installed services. No transcript, credential or environment reset is permitted.
Test meaningful connection, stale-target, interrupted persistence, migration,
Fresh/Delete and credential cleanup paths, then all package acceptance commands,
matched images and copied actual failure state against the mounted engine.
Update PR #86 and the pinned native verifier; report native first/repeated launch
as unproved if this environment cannot execute the Windows host binary.

The owner's 2026-09-21 simplicity correction removes the remaining native copy
of Controller registration state in the runtime, Radio adapter and local
operation callers. Keep a minimal reader for existing operation records and
write their already-supported empty marker; introduce no new format, field,
service, dependency, interface or migration store. Preserve fresh capability
validation, exact resource ownership and the Controller's pending mutations.
Remove tests of discarded cache transitions and retain behavioral coverage for
old-record reuse, unchanged native state after profile-only observations, Fresh
completion, stop/removal and interrupted recovery. Rebuild and verify the
installed native command; unchanged Hub and Controller images need no rebuild.

## T019 retained Radio connections after a Codex update

During the December 11 local rollout, Codex 0.177.1 reported a product name
containing a space before the version slash. Under FR-RADIO-004-AGENT-DRIVER
and TC-ACC-RADIO-003, parse the server version from that product even when
Desktop connected first. Check the installed response, a single-word name
and an earlier server without paging. Verify both existing Hub routes and
their retained sessions after deployment. Preserve the existing paging
threshold and read and resume semantics during integration.
