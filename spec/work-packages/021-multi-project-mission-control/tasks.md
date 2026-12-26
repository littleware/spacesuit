---
type: feature-tasks
feature_id: '021'
title: Radio control plane and multi-project Mission Control
status: review
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-10-14'
plan_ref: spec/work-packages/021-multi-project-mission-control/plan.md
---

# Tasks: Radio control plane and multi-project Mission Control

## T019 bounded Slack gap recovery

1. Validate the amended contract at the existing entry gate.
2. Capture the actual wire bounds across pages and a process restart. Include
   a later outage, empty windows, duplicate delivery and live input after
   cutover. Simulate an HTTP 429 and measure requests from sibling routes
   and the replacement process on both sides of the deadline.
3. Qualify with a real Slack outage on a disposable Project A chat, compare
   ordered native and Slack inputs and measure prompt and catch-up latency.
   Run package acceptance, merge, build from main and verify the deployed Hub.

## T019 Slack follow-up ordering

1. Validate the amended package, provider and driver contracts in this checkout.
2. Exercise busy, idle, explicit queue, stale target, retry and restart paths.
   Verify a later-turn queue entry never blocks immediate input to the active turn.
3. On an installed Project A qualification chat, post a status question through
   Slack during active work and compare its position with the final report in
   Slack and Desktop. Check one native user item in the original turn. Inspect
   an explicitly queued Slack item in the native pending list, exercise Desktop
   edits/removal, and verify later-turn execution of the retained item.

## T019 long-thread qualification

1. Validate the amended current checkout against the trusted main revision.
2. Implement incremental Slack recovery, current-question lookup, active-turn
   reads and confirmed-prefix compaction. Prove empty/overlapping pages,
   retry and restart ordering, loss detection, old attachments and concurrent
   answers with deterministic tests.
3. On an isolated long task thread, place distinguishable owner inputs before
   and during catch-up. Restart the Hub while recovery is incomplete. Verify
   both arrive once in native order, a second chat remains responsive and no
   completed output is reposted. Record the qualifying page count and restart.
4. Open more than eight questions concurrently. Check the ninth card, Home
   selection, option, write-in, Desktop resolution, stale submission and
   unaffected siblings. Exercise expiration and blocking recovery separately.
   Record actual client coverage and deployed image identity.

**T019 concurrent replies (2026-12-04).** The owner accepts distinct overlapping
Desktop and Slack answers as consecutive user messages. Verify both recorded
native items are projected once in order, the exact question closes once,
and a retry or an already-stale form produces no additional message.
Complete the long-thread Slack/Desktop qualification on the installed Codex
protocol. The December 3 upstream release hold is superseded.

On an active task, queue ordinary native notifications ahead of a Desktop
answer. Exercise bounded driver work per route, verify the individual Slack
card edit and measure its delay from native acceptance. Use the installed
Desktop controls for the live submission.

**T007/T013 issue 113 replay (2026-09-22):** Correct same-route recovery of a
proven dispatched turn across refreshed plan/driver observations. Test retained
active work, terminal delivery, repeated recovery, crossed targets and refusal
to transfer other waiting work to changed authority. Replay the local Slack
completion and record the exact candidate and remaining unproved Mac behavior.

## T004 Slack progress preference (2026-11-19)

1. Validate this amendment in the implementation checkout.
2. Add the registered owner's independent Slack progress selection and apply it
   to live and recovered conversations using the existing delivery checkpoint.
3. Verify both registration defaults, saved choices, owner and stale controls,
   project isolation, reconnect without backlog, complete long answers and
   preservation of already staged output. Run the Radio and workspace checks.
4. Show a Desktop prompt, progress update, question and final answer in the
   Slack handbook. Explain which ones mention the owner, where to change
   project and channel settings, and how to quiet a followed thread. Verify
   the handbook links and the examples at phone and desktop widths.

## T004 full conversation delivery (2026-11-16)

- Validate the owner-authorized amendment in the same source checkout.
- Implement native user/assistant message normalization, ordered durable delivery,
  exact input-echo suppression, lossless text splitting and recovery under the
  updated driver/provider contracts. Keep lifecycle authority unchanged.
- Prove Desktop/CLI/Remote-source input, every commentary/final reply, reconnect,
  duplicates, identical text with distinct IDs, crossed identity rejection,
  failed delivery ordering, old-state reads and compaction-only completion.
- Review, merge, build/install merged source and compare native and Slack text
  in a real synthetic conversation. Report actual platform observations.


### T001 - Ratify boundaries contracts and eligible package
- Depends on: []
- Impacts:
  - Requirements: [FR-ENVIRONMENT-005-RADIO-SESSION, FR-HOST-CONTROL-004-DURABILITY, FR-HOST-CONTROL-008-RADIO, FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, FR-RADIO-002-SLACK-SOCKET, FR-RADIO-007-LIFECYCLE, FR-RADIO-008-MISSION-CONTROL, FR-RADIO-009-CONCURRENT-AGENTS]
  - Specs: [SPEC-ENVIRONMENT-005-RADIO-SESSION, SPEC-HOST-CONTROL-001-OPERATIONS, SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER, SPEC-RADIO-001-CORE, SPEC-RADIO-002-SLACK, SPEC-RADIO-003-MISSION-CONTROL]
  - Interfaces: [IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-RADIO-PROVIDER-001]
  - Tests: [TC-ACC-HOST-CONTROL-001, TC-ACC-RADIO-003, TC-CON-ENVIRONMENT-002, TC-CON-HOST-CONTROL-001, TC-CON-HOST-CONTROL-002, TC-INT-RADIO-001]
- Steps:
  1. Apply ADR-022 and ADR-023, ownership, threat, interface, work-package,
     and gate amendments.
  2. Validate schema, traces, coverage, interfaces, and package readiness.
- Definition of done:
  - The package is eligible and every new authority seam has one provider, contract, and test intent.

### T002 - Implement the authenticated agent-session boundary

Issue 113's owner-authorized correction retains an explicitly offered one-time
command approval when the native request also offers an optional persistent
execution rule. Send only `accept` for the exact pending request. Preserve
additional-permission/network-expansion denial, unchanged outer authority and
single-use resolution. TC-CON-RADIO-001 and TC-SEC-RADIO-001 cover acceptance,
rule-only denial and consumed-request replay; the physical result is recorded
in the WP-014 issue 113 report without claiming a newly qualified runtime cell.

- Depends on: [T001]
- Impacts:
  - Requirements: [FR-ENVIRONMENT-005-RADIO-SESSION, FR-RADIO-003-AUTHORITY, FR-RADIO-004-AGENT-DRIVER, FR-RADIO-005-ATTACHMENTS]
  - Specs: [SPEC-ENVIRONMENT-005-RADIO-SESSION, SPEC-RADIO-001-CORE]
  - Interfaces: [IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-RADIO-AGENT-DRIVER-001]
  - Tests: [TC-CON-ENVIRONMENT-002, TC-SEC-RADIO-004]
- Steps:
  1. Add the bounded Rust endpoint/client and stable identity/generation handshake.
  2. Move app-server frames and bounded attachment/result operations behind it.
  3. Bake it into the image and remove Radio's Docker-provider dependency.
- Definition of done:
  - The Hub controls the exact environment through the session contract while
    retaining no engine authority; the environment keeps only the engine
    authority admitted by its effective project configuration and network
    mode.

### T003 - Extract the singleton foreground Hub
- Depends on: [T002]
- Impacts:
  - Requirements: [FR-HOST-CONTROL-008-RADIO, FR-RADIO-002-SLACK-SOCKET, FR-RADIO-007-LIFECYCLE]
  - Specs: [SPEC-RADIO-001-CORE, SPEC-RADIO-002-SLACK]
  - Interfaces: [IFC-RADIO-PROVIDER-001, IFC-ENVIRONMENT-RADIO-SESSION-001]
  - Tests: [TC-INT-RADIO-001, TC-SEC-RADIO-004]
- Steps:
  1. Add the foreground Hub binary, protected file secrets, explicit roots, and installation stack/image.
  2. Move resident service logic out of `spacesuit`; remove OS login autostart.
  3. Make CLI Hub operations one-shot and verify no resident provider relay remains; the separately opted-in Fresh launch worker owns only registered native preparation.
  4. Isolate local administration and durable state ownership from blocking
     provider, agent-session/app-server, and Controller I/O inside the same Hub
     process; keep one push-driven Socket Mode connection available while Radio
     runs and perform no history or local downstream work when no environment/
     profile exists.
- Definition of done:
  - One unprivileged Hub container runs Radio and has no engine or project
    mount; its admin path remains bounded under stalled external I/O without a
    new service or store.

### T004 - Add multi-route Slack threads and Mission Control
- Depends on: [T003]
- Impacts:
  - Requirements: [FR-RADIO-008-MISSION-CONTROL, FR-RADIO-009-CONCURRENT-AGENTS, FR-RADIO-010-CATALOG-CONTROLS, FR-RADIO-011-NOTIFICATIONS]
  - Specs: [SPEC-RADIO-003-MISSION-CONTROL]
  - Interfaces: [IFC-RADIO-PROVIDER-001, IFC-RADIO-AGENT-DRIVER-001]
  - Tests: [TC-ACC-RADIO-003, TC-CON-RADIO-003, TC-SEC-RADIO-004]
- Steps:
  1. Add one route registry around unchanged per-thread cores and migrate the test binding by re-registration.
  2. Implement natural project-channel/thread routing and complete Codex thread/status/catalog controls.
  3. Add App Home, concise cards, notifications, and a connect-at-any-time
     journey in which CLI, Desktop, Remote, and Radio reach the same app-server
     and exact thread without a prior disconnect. Connect a new client while
     another is connected, accept either upstream coexistence or clean
     displacement, then prove reconnect and exact-thread continuation. Also
     prove current-thread visibility, ordinary turns, status, steer, interrupt,
     pending-request correlation, stale-control rejection, and recovery without
     replay. Do not use client presence as an admission condition.
- Definition of done:
  - One Slack connection controls two projects and several exact threads without crossing.

#### T004 provider v4 continuation (2026-09-10)

- Correct IFC-RADIO-PROVIDER-001/schema and the directly affected Radio design
  and test intent; validate before implementation under the existing gates.
- Preserve all current work and owner-view operations, strict generic identity
  and transport capabilities, signed control provenance and native UI parity.
- Implement explicit legacy storage decoding/current writes and preserve every
  durable identity, uncertain outcome, deduplication entry and watermark.
- Prove TC-CON-RADIO-001/003 and TC-SEC-RADIO-004 conformance, migration,
  cross-target/replay rejection and lifecycle interruption with focused tests.
- Complete T006/T007's available automated and packaging checks; record native
  and physical-platform qualification as separate outstanding acceptance.

Implementation and the available automated/packaging checks are complete. The
[implementation validation](handoff.md#implementation-validation-2026-09-10)
records changed files, exact commands, retained-state evidence and remaining
native qualification. This does not accept the broader T006/T007 gate cells.

#### T004 current Home and task-navigation amendment (2026-09-05)

- Validate the bounded FR-RADIO-008/SPEC-RADIO-003/TC-ACC-RADIO-003 amendment
  under the existing accepted WP-021 entry gates before runtime edits.
- Project existing pending requests into truthful attention states; implement
  Needs you, All work, Projects, compact Task rows, and Reply ready labels.
- Preserve exact targets through deterministic priority/activity pagination,
  including stale ordering rejection; expose direct authorized conversation
  links and progressive task/project/environment detail.
- Run focused Radio tests for attention, ordering, stale controls, Block Kit
  bounds and missing links, then the package acceptance commands. Record native
  iPhone and Slack Web proof separately; do not infer native proof from tests.

#### T004 direct Home Answer/Review amendment (2026-09-05)

- Validate the explicit transient-content bounds and overflow behavior in
  SPEC-RADIO-003-MISSION-CONTROL, then run full canonical validation before
  source implementation under the existing WP-021 entry gates.
- Retain normalized request display content transiently in the existing driver
  pending entry and project it with exact current Radio authority. Add native
  Home Answer/Review and explicit selection among multiple pending requests,
  using only existing normalized question/inner-approval response actions.
- Validate exact owner, provider attachment, target, request, plan, generation,
  writer fence, capability and Radio interaction expiry at opening and
  submission. Preserve upstream first-response-wins and existing inner-approval
  limits; opening or
  dismissing a modal must not answer or consume a pending request.
- Prove actual text/options, honest reason/command-only approval presentation,
  stale/forged/cross-target controls, resolution races, Radio interaction
  expiry, cache bounds and 24-hour display expiry from its own initial
  in-memory admission. Display expiry removes no pending metadata. Home,
  modal handling and display reconstruction cannot extend or reissue existing
  correlations; baseline authorized upstream replay/recovery and fresh
  correlation issuance remain unchanged, with old expired tokens invalid.
  Prove deterministic overflow, teardown and supported replay without replay
  or refill solely for display content. Missing content must preserve attention
  and exact-task recovery without persistent display data,
  provider-history reconstruction or longer outbox retention.
- Run focused Radio tests, then required acceptance commands. Record Slack
  Web and native iPhone evidence separately and keep unevidenced cells open.

#### T004 project notification preference amendment (2026-09-06)

- Review the bounded FR-RADIO-011/SPEC-RADIO-003/TC-ACC-RADIO-003/
  TC-SEC-RADIO-004 and WP-021 spec/plan/tasks amendment, run focused schema and
  trace checks while drafting, then pass full canonical validation before
  source implementation under existing WP-021 entry gates.
- Expose Off, Needs attention and Attention and completion with the saved
  value in project detail. Authenticate the current installation's registered
  owner while Radio is enabled; bind exact project/channel authority, selected
  closed policy, purpose, existing expiry and current notification-control
  revision. No environment/task/Controller readiness or downstream call is
  required, and Off never hides Needs you attention.
- Add only one private persisted global u64 notification-control revision to
  existing Hub state. Checked-increment for actual policy changes, new
  project/channel registrations and successful detachments, including local
  administration. Use the existing state owner's whole-state compare-and-swap
  to commit the policy/registration and revision atomically before semantic
  success; conflicts reject and refresh without replay. No-ops, duplicates and
  failures advance nothing; revision exhaustion fails without partial mutation.
  An uncertain commit/reply/readback requires a fresh committed-state read,
  never replay. Recover unauthenticated stale opaque targets through explicit
  Projects selection/refresh without a token-target registry.
- Apply committed policy to live delivery state without replacing route
  services, reconnecting the app-server, changing writer fences, dropping
  pending-request displays or interrupting/replaying work. Preserve that
  behavior for policy-only local administration as well. Keep all existing
  progress and authoritative-event delivery requirements unchanged.
- Prove exact native authorization, tampered/expired/wrong-purpose selections,
  all three values, empty/unavailable routes, no downstream calls, service and
  pending-work continuity, no-op/duplicate/conflict cases, A-to-B-to-A,
  same-ID detach/re-registration, other-project policy isolation, atomic-write
  failure and u64 exhaustion. Verify legacy state defaults the missing field to
  zero and normal restart restores the committed policy/revision; explicitly
  record that an older strict binary cannot read the amended state in place.
- Run focused Radio tests and the required package acceptance commands after
  implementation. Record Slack Web and native iPhone proof separately and
  retain only concise redacted outcomes. No new public interface, store,
  service, dependency, per-project revision map or token registry is added.

#### T004 routine progress presentation amendment (2026-09-06; superseded for completed messages on 2026-11-16)

- Amend only FR-RADIO-011, SPEC-RADIO-002/003, TC-ACC-RADIO-001/003 and the
  existing WP-021 spec/plan/tasks. Run focused schema/trace checks while
  drafting and full canonical validation before implementation under the
  existing accepted WP-021 entry gates.
- Remove private controller progress buffering and timed outbox staging.
  Continue validating and accepting exact current driver events, updating
  bounded Home snapshots and retaining final/actionable output, active-turn
  controls and explicit owner-requested results. Deliver previously durable
  progress with its original identity, expiry and retry rules; do not reset
  or migrate delivery state.
- Use only controller.rs production changes, existing colocated tests in
  driver/controller/service/Hub as needed and the Slack guide. Add no public
  interface, field, text cache, dependency, store, process or replacement
  status card. Prove native final-answer input independently from progress,
  bounded Home updates, no new progress outbox/posts after repeated events or
  elapsed time, normal/drain paths, exact-target rejection and durable retry.
- Run focused Radio tests and complete package acceptance commands; retain
  only concise outcomes. Slack Web and native iPhone behavior remains a
  separate required observation, without a guaranteed-push claim.

#### T004 current descriptive notification context amendment (2026-09-06)

- Amend only SPEC-RADIO-003-MISSION-CONTROL, TC-ACC-RADIO-003 and this WP-021
  spec/plan/tasks bundle under FR-RADIO-011-NOTIFICATIONS. Review the bounded
  footprint, run focused schema/trace checks and pass full canonical validation
  before source implementation under the existing accepted entry gates.
- Change only existing Radio controller.rs, driver.rs, service.rs, hub.rs and
  slack_transport.rs production code, colocated tests and the Slack guide.
  Refresh or clear one
  bounded private context field before every normal, drain, recovered and
  acquisition delivery batch using exact current project/attachment and
  core/driver/session/thread/generation/fence authority. Use available current
  project/task labels and the original presentation's reason; missing labels
  are explicit. Add no context map, stored field, public interface, dependency,
  store, process or downstream lookup.
- Apply the SPEC's raw/escaped context bounds only after unchanged source
  chunking. Decorate the first request, its existing block card and existing
  file initial comment without extra messages, duplicate owner mentions,
  altered action payloads or changed upload semantics. If context cannot fit,
  retain the original delivery and record full contextual-preview qualification
  as unavailable or failed for that case; do not truncate/reflow source or
  treat this as full owner-goal completion.
- Prove exact joins and every delivery path, missing/changed/injected labels,
  original-event reason, native bounds and unchanged serialized envelope,
  digest, chunk partition/IDs, metadata, expiry, actions and retry behavior.
  Run focused Radio tests and complete package acceptance commands. Keep
  native Slack Web/iPhone observations and unmet context cases separate from
  automated or provider-publication results; retain only concise evidence.

#### T004 ordinary formatted replies amendment (2026-09-06)

- Amend only WP-021 spec/plan/tasks, FR-RADIO-002, SPEC-RADIO-002,
  TC-ACC-RADIO-001 and the directly affected SPEC-RADIO-003 context clause.
  Run focused schema/trace checks and full canonical validation before source
  edits under the existing accepted entry gates.
- Use existing slack_transport.rs, colocated tests and the Slack guide to
  deliver supported original final text in the normal conversation with native
  headings/lists/code/tables/links and authorized images/files. Split only at
  native limits, preserve every source character and order, and allow multipart text
  with existing verified attachments. Preserve inert content, mention/unfurl
  suppression, exact targets and delivery recovery. Add no reader, summary
  operation, arbitrary image acquisition, field, store or interface. Delegate
  Markdown interpretation to Slack; add no parser or syntax reconstruction.
  Remove this increment's unqualified parser implementation, its dedicated
  tests and dependency entries from the workspace/Radio manifests and lockfile;
  preserve independent delivery fixes and tests. Implement the minimal native
  policy explicitly approved by the owner on 2026-09-06: prefer paragraph,
  line or whitespace boundaries in the latter half of a fitting part and
  otherwise use a Unicode boundary, with no trimming or reconstruction.
  Formatting spanning messages may change. Show a part containing raw `<@`
  or `<!` as explicitly labeled original plain text in bounded native sections;
  other parts pass unchanged to native Markdown. Verify ordinary native
  formatting, the literal-control exception regardless of Markdown context,
  source completeness and order, and all actual Markdown, section and escaped
  fallback-text limits. Keep native Web/iPhone observations distinct from tests.
- Keep the 65,536-character final-text bound as a separate unresolved limit.
  Touch driver.rs only if its existing out-of-bound rejection can become
  truthful through the current failure shape; never label discarded text as a
  complete answer. Prove actual escaped wire/block bounds and retain the
  current file count/size/authority limits.
- Keep durable envelope/job/command/presentation IDs unchanged. Use distinct
  deterministic provider-part IDs for changed rendering, never a reused
  deduplication ID for a different source slice or partition. Prefer old-outbox drain before upgrade;
  retained delivery may repeat under the existing at-least-once guarantee.
  Publish body parts before files complete, with no duplicate initial comment;
  mark Delivered only after both complete without provider truncation. Test
  rate-limit/retry, truncation warnings and restart; bounded retry may continue.
  Run package acceptance commands and record Slack Web/native iPhone proof
  separately without closing unproved completeness cells.

#### T004 live Settings amendment (2026-09-06)

- Implement the existing requested Settings behavior within this package after
  focused amendment of WP-021 spec/plan/tasks, SPEC-RADIO-002/003 and
  TC-ACC-RADIO-003/TC-SEC-RADIO-004, focused schema/trace checks and full
  canonical validation. At this earlier Settings increment, keep provider-v4
  conformance unfinished;
  do not make global identity conversion or retained-payload migration a
  prerequisite, and do not weaken the accepted interfaces.
- Use the existing shared live catalog/current-thread projection and native
  modal surfaces. Show actual model and effort, preserve catalog order, apply
  selections independently through existing operations, explain next-turn
  behavior and offer Close. Opening/dismissal is read-only; mutation still
  requires durable admission. Missing, pending or uncertain facts are explicit.
- Normalize genuine native selections as opaque correlations and resolve them
  through shared exact current authority. Add only the plan's checked
  per-thread revision and single bounded pending authorization record to the
  existing snapshot. Commit consumption, stamp and stable job atomically;
  deduplicate original logical events before single-use rejection. Reject
  forged/stale/reused tokens, overflow and competing unsettled Settings jobs.
  Do not require an active turn or introduce a token registry.
- Revalidate the frozen authorization and current catalog before dispatch,
  preserve original identities and uncertain-operation recovery, and report
  success only after the driver's matching settings confirmation. Refresh both
  selectors after a model change. Clear pending authorization only at terminal
  settlement while retaining existing job/deduplication records.
- Verify idle-thread operation, actual current effort, ordered catalogs,
  native option/view bounds, unsupported and stale choices, every exact target,
  unchanged choices, same-event retries, competing/replayed events, lost
  acknowledgement, restart, failed/uncertain commit and revision exhaustion.
  Use existing colocated tests and the guide, run complete package acceptance
  commands, and record native Slack Web/iPhone journeys separately.

#### T004 desktop qualification continuation (2026-09-24)

- Reproduce the observed duplicate textual Stop guidance and apply the bounded
  logical-notice-identity correction in the plan. Validate the direct amendment
  before source; extend the existing regression for message/app-mention
  duplication, transport retry and distinct logical messages. Keep the view
  action free of lifecycle or model work and preserve provider uncertainty.
- Qualify actual idle and active Settings changes, confirmed current values,
  read-only open/close, reopen after recovery and subsequent-turn behavior.
  Exercise ordinary native formatting, exact multipart source and verified
  files through the existing reply path; use current deterministic regressions
  for race, expiry, failure and delivery cutpoints. Retain concise outcomes and
  remove the owned environment. Physical mobile remains owner-deferred F.

**Progress (2026-09-24):** Live idle/active mutations, subsequent-turn selection,
formatted replies, files, literal fallback, multipart delivery and the duplicate
lifecycle-notice correction pass in the desktop venue. The bounded evidence and
two interrupted follow-ups are recorded in the package result. E remains open
on the reproduced session-capacity boundary and missing recovery from a proven
native command ID; the proposed protocol amendment awaits owner direction.

### T005 - Add optional Runtime Controller and multiple environments

- Depends on: [T004]
- Impacts:
  - Requirements: [FR-HOST-CONTROL-004-DURABILITY, FR-HOST-CONTROL-008-RADIO, FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, FR-RADIO-007-LIFECYCLE, FR-RADIO-009-CONCURRENT-AGENTS]
  - Specs: [SPEC-HOST-CONTROL-001-OPERATIONS, SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER, SPEC-RADIO-001-CORE, SPEC-RADIO-003-MISSION-CONTROL]
  - Interfaces: [IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002]
  - Tests: [TC-ACC-HOST-CONTROL-001, TC-ACC-RADIO-003, TC-CON-HOST-CONTROL-001, TC-CON-HOST-CONTROL-002]
- Steps:
  1. Extract the closed Controller service with exact local environment registration, fencing, and retained lifecycle.
  2. Implement observe and retained stop of exact registered owned containers,
     plus restart for default-allow containers. Reject default-deny restart,
     missing compute, and every unregistered creation or override field before mutation;
     `WP-023` owns remote default-deny restart.
  3. Add explicit environment-instance IDs and independent state/network/session resources through local launch; register only their public route metadata for Hub control.
  4. Hide lifecycle actions unless the Controller advertises authority.
  5. Make stop persist exact-route unavailability and prove Hub worker
     quiescence before runtime mutation. Implement the bounded remote-Stop
     amendment below to interrupt exact active work automatically, drain
     authoritative settlement and hold other work. Make relaunch
     exact-register and revalidate readiness before reopening the route.
  6. Make full local environment removal idempotently and generation-fenced
     remove its exact Controller profile, Hub route/records/artifacts, and
     Hub-owned SSH identity, including a route-absent retained profile, before
     finalizing the inert local lifecycle record.
- Definition of done:
  - Disabled mode grants no Runtime Controller authority; the Hub has no engine
    authority in either mode, agent environments retain only the authority
    admitted by their effective project configuration and network mode, and
    enabled mode controls locally registered existing environments and
    separately opted-in registered Fresh creation. Remote restart is limited to
    default-allow; default-deny restart fails closed and remains local until
    WP-023. Retained stop and full removal have distinct, exact, retry-safe
    outcomes.

#### T005 retained lifecycle

T018 supersedes the former per-task Stop interruption and settlement mechanism.
Retain exact lifecycle authority, original-request recovery, route fencing and
actual live-worker I/O release. Stop/Delete terminate unfinished work through
the runtime; task status/history and provider delivery cannot block teardown.

### T006 - Prove recovery and strong-network separation

The owner-directed issue 113 correction must reconcile the authoritative exact
retained turn before reporting uncertainty. Deliver its terminal text/error
through normal durable output, or retain its proven active state across a
connection/runtime observation change. Recovery must not send an interrupt.
Preserve stable route and authorization checks, invalidate superseded pending
interactions, and retain the existing uncertainty path only where the result
cannot be proven. Use the existing driver/controller/state modules and
TC-INT-RADIO-001; add no runtime component, stored field or public interface.

- Depends on: [T005]
- Impacts:
  - Requirements: [FR-RADIO-007-LIFECYCLE, FR-RADIO-009-CONCURRENT-AGENTS, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
  - Specs: [SPEC-RADIO-001-CORE, SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER]
  - Interfaces: [IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-HOST-CONTROL-RUNTIME-002]
  - Tests: [TC-INT-RADIO-001, TC-SEC-RADIO-004]
- Steps:
  1. Reconcile exact retained threads and uncertain turns without replay.
  2. Restore Hub routes and Controller journal across independent failures.
  3. Prove strong mode rejects raw host-engine access before mutation and prove
     provider, unconfigured engine, controller, and cross-project denial from
     hostile agents.
- Definition of done:
  - Failure and strong-network journeys preserve their declared capability and blast-radius invariants.

### T007 - Qualify the complete control plane and submit gates

The [September 24 lifecycle verification](../../reports/work-packages/WP-021/result.md#lifecycle-interruption-and-retry-verification-2026-09-24)
completes checkpoint B's specified interruption/retry boundaries using existing
public operations, live Slack and durable-store regressions. Record the exact
installed artifacts and distinguish native caller interruption from Hub process
loss. The [empty-Hub and absent-route verification](../../reports/work-packages/WP-021/result.md#empty-hub-and-absent-route-verification-2026-09-24)
completes checkpoint C's live ingress/relaunch/removal sequence alongside the
existing counted idle-I/O regression. Fresh, Settings, mobile and archived/
deleted-task acceptance remain separate open cells; these results do not
complete T007 or its aggregate gates.

The 2026-09-23 issue 113 diagnosis established a native Unix Hub test-readiness
race. In `unix_admin_round_trip_health_shutdown_and_permissions`, wait for a
successful ready status before the first mutation, retaining the existing
100-attempt/10-ms budget and all subsequent assertions. Unexpected errors or
server exit fail the test. This is a test-only TC-INT-RADIO-001 correction;
qualify the committed source with the existing native Mac acceptance command.

The owner-directed PR 119 review integrates the physically exercised OrbStack
discovery and T002 approval corrections under this existing control-plane
qualification. TC-ACC-BACKEND-DOCKER-001 checks the selected runtime using the
corroborated community-engine/OrbStack identity and still rejects mismatched
products. The changes remain in the existing provider/driver functions and add
no component, dependency, interface or durable state. Validate the integrated
head before merge and retain the historical Mac evidence in the WP-014 issue
113 report; do not treat that evidence as a replay of later main changes or as
closure of the remaining Mac failures and manual cells.

- Depends on: [T006]
- Impacts:
  - Requirements: [HLR-PLATFORM-008, FR-ENVIRONMENT-005-RADIO-SESSION, FR-HOST-CONTROL-004-DURABILITY, FR-HOST-CONTROL-008-RADIO, FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, FR-RADIO-002-SLACK-SOCKET, FR-RADIO-007-LIFECYCLE, FR-RADIO-008-MISSION-CONTROL, FR-RADIO-009-CONCURRENT-AGENTS, FR-RADIO-010-CATALOG-CONTROLS, FR-RADIO-011-NOTIFICATIONS, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
  - Specs: [SPEC-ENVIRONMENT-005-RADIO-SESSION, SPEC-HOST-CONTROL-001-OPERATIONS, SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER, SPEC-RADIO-001-CORE, SPEC-RADIO-002-SLACK, SPEC-RADIO-003-MISSION-CONTROL]
  - Interfaces: [IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-HOST-CONTROL-RUNTIME-002, IFC-RADIO-PROVIDER-001, IFC-RADIO-AGENT-DRIVER-001]
  - Tests: [TC-ACC-HOST-CONTROL-001, TC-ACC-RADIO-003, TC-CON-ENVIRONMENT-002, TC-CON-HOST-CONTROL-001, TC-CON-HOST-CONTROL-002, TC-CON-RADIO-003, TC-INT-RADIO-001, TC-SEC-RADIO-004]
- Steps:
  1. Run every qualification journey from the approved architecture plan on
     its required venue, including uncoordinated cross-client connection,
     reconnect, app-server-authoritative arbitration, isolated Hub admin under
     blocked external I/O, push-driven idle behavior, stop/quiesce/relaunch,
     and both route-present and route-absent full-removal retries.
  2. Run workspace tests, lint, formatting, specification tooling, security, secret, packaging, and image checks.
  3. Record one concise WP-021 result and submit corrected G8R and G10 contributions.
- Definition of done:
  - Every required journey is directly evidenced and no claim exceeds its proof.

The 2026-09-18 release prequalification correction keeps lifecycle admission
helpers compiled for Unix production and for unit tests on every host. Their
production caller is Unix-only; Windows must pass the existing strict Clippy
command without broad warning suppression. This changes one existing Rust
source file and adds no runtime behavior, interface, state, dependency, process
or test harness. Run the existing lifecycle admission tests on Windows and
Linux, then the package's workspace, formatting and strict Clippy checks.

The [Slack text-file qualification](../../reports/work-packages/WP-021/result.md#slack-text-file-qualification-2026-09-18)
records the file-mode normalization correction and successful live acquisition.
End-to-end attachment dispatch remains blocked by repeated staging of an
already-published environment file. Its contract/version decision and recovery
qualification remain outstanding; this result does not complete T007.

### T008 - Direct Codex Remote pairing and retained phone access
- Depends on: [T007]
- Impacts:
  - Requirements: [FR-RADIO-009-CONCURRENT-AGENTS]
  - Specs: [SPEC-RADIO-003-MISSION-CONTROL]
  - Interfaces: [IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-RADIO-PROVIDER-001]
  - Tests: [TC-ACC-RADIO-003]
- Steps:
  1. Prove the shipped app-server's direct enrollment and code issuance;
     retain actual phone pairing as owner-deferred acceptance (2026-09-04).
  2. Add launch-time and later CLI pairing plus authorized private Slack code delivery.
  3. Prove retained restart, later phone reconnect, exact-thread client switching,
     required strong-network egress, code privacy, and replay/authorization rejection.
  4. Complete available validation and open and merge the bounded PR with the
     owner-deferred phone acceptance cells explicitly marked unproved.
- Definition of done:
  - The owner can pair at launch or later through Slack and control the same
    environment from the phone without Desktop running; concise evidence covers
    successful return after restart with retained Codex state.

### T009 - Registered Fresh creation and blank New task destinations
- Depends on: [T005]
- Impacts:
  - Requirements: [HLR-PLATFORM-008, FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, FR-RADIO-003-AUTHORITY, FR-RADIO-009-CONCURRENT-AGENTS]
  - Specs: [SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER, SPEC-RADIO-003-MISSION-CONTROL]
  - Interfaces: [IFC-HOST-CONTROL-RUNTIME-002]
  - Tests: [TC-CON-HOST-CONTROL-002, TC-ACC-RADIO-003, TC-SEC-RADIO-004]
- Steps:
  1. Finish the exact registered host/template, Controller v2 and native worker
     amendments. The worker has owner approval. Each actual Fresh launch or
     relaunch, including a retry that launches again, reads
     current spacesuit.yaml at its registered project path; registration does
     not freeze that file or its filesystem directory identity. Fresh clones
     the launch-time configured or explicitly overridden source through existing workspace behavior; ordinary Git
     manages later branches/PRs. Pass full canonical validation before
     source implementation and do not infer authorization from drafting.
  2. Add the bounded native worker, protected local registration, fixed private
     wait/claim/completion and exact matching import settlement. Reuse common
     launch and existing native environment records, including unchanged
     strong-network admission. Keep local admin responsive while waiting or
     launching. Preserve existing retained registrations/receipts on upgrade.
  3. Add shared New task creation metadata and native Fresh/Reuse controls.
     No creation prompt or startup prompt spool exists. A blank conversation
     uses its exact attachment reservation and waits for ordinary first input
     after verified readiness. Persist the exact Ready reply disposition
     and immutable provider message timestamp on existing records; filter both
     history and delayed live input before normalization. Reconcile ambiguous
     posts before any conflicting root update or cancellation cleanup. Preserve
     confirmed boundaries and reconcile old root-edit attempts distinctly
     before a fresh-session reply or exact cancellation cleanup. Cover
     all existing selection bounds with pages.
  4. Preserve one creation/environment and exact owned workspace through retry,
     cancellation and uncertain recovery. A running session retains its
     applied values during Refresh, reconnect and registration recovery;
     an actual new launch uses current YAML. Reserve capacity before effects, reject ownership drift and
     unknown authority, and never purge partial resources or fall back to Reuse.
  5. Prove no creation-time model turn, ordinary first-message durability,
     worker/Hub/Controller restart, duplicate/conflicting controls, readiness,
     capacity, shared-files disclosure and exact cleanup ownership. Run focused
     tests then all package acceptance commands and image/package checks.
     Record native Slack Web/iPhone behavior separately from source/prototype.
- Definition of done:
  - The owner creates the environment or blank task first and sends prompts
    only after Ready. Fresh uses one independently owned clone of its selected source and
    Codex state through ordinary launch; Reuse uses only its selected ready
    environment without Controller authority. Every required acceptance cell
    has direct evidence, with no hidden prompt buffer or unproved fallback.

The 2026-09-20 interrupted-creation increment in
`spec/reports/work-packages/WP-021/result.md` records checkpoint and attempt
recovery, native Windows completion, and Slack Web Ready/first-input behavior.
The complete T009 acceptance matrix remains open.

The [September 24 Fresh verification](../../reports/work-packages/WP-021/result.md#fresh-retry-and-cancellation-verification-2026-09-24)
adds live failure/retry with current YAML, Ready/first input, early-input
rejection and cancellation after native dispatch. The subsequent PR-source
default-deny launch reaches Ready and answers its first message. The shallow
non-default branch defect is repaired in the existing Docker initializer under
FR-WORKSPACE-002-REFS and SPEC-WORKSPACE-001-MANAGED. TC-ACC-WORKSPACE-001's existing
SSH acquisition regression demonstrates real Git/Docker failure before the
repair and success after it. The rebuilt CLI retries the original Slack creation
through Ready and first input on attempt 3, preserving exact source and creation
identity. Explicit main and omitted-ref source cells also pass. All owned test
environments are removed and the original template restored. This completes D's
desktop cells; physical mobile is owner-deferred F. No package gate is accepted
by this increment.

### T010 - Separately confirmed selected-environment Delete
- Depends on: [T005]
- Impacts:
  - Requirements: [HLR-PLATFORM-008, FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, FR-RADIO-007-LIFECYCLE, FR-RADIO-008-MISSION-CONTROL]
  - Specs: [SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER, SPEC-RADIO-001-CORE, SPEC-RADIO-003-MISSION-CONTROL]
  - Interfaces: [IFC-HOST-CONTROL-RUNTIME-002]
  - Tests: [TC-CON-HOST-CONTROL-002, TC-ACC-RADIO-003, TC-SEC-RADIO-004]
- Steps:
  1. Record the owner's 2026-09-08 selected-environment decision and finish the
     directly affected v3 contract/security/acceptance amendment. Pass full
     canonical validation under existing accepted entry gates before source.
  2. Add explicit Delete capability, closed v3 request/outcomes and one original
     host claim in the existing pending journal. Preserve v1/v2 replay and let
     only the v3 native waiter accept Delete.
  3. Reuse native exact locks, frozen resource preview and full removal.
     Reconcile partial effects and exact Controller/Hub/native deregistration
     without replacing resources, losing the pending intent or widening scope.
  4. Add separately confirmed exact Slack Delete and reuse strict active-turn
     interruption/drain. Preserve pending/final result delivery through owned
     route removal and reject stale/unconfirmed/conflicting actions.
  5. Run focused meaningful tests, complete package acceptance, and matched
     artifact builds. Prove the approved real Slack deletion of the task-owned
     test environment while preserving project and other environments; record
     deferred native/platform cells as unproved.
- Definition of done:
  - One selected environment's full owned data/runtime/registrations are absent
    before Deleted; confirmation cancellation has no effects, duplicate/crash
    recovery preserves one deletion, and other environments/project state remain.

### T011 - Automatic project Radio setup and credential repair
- Depends on: [T004]
- Impacts:
  - Requirements: [FR-RADIO-001-BINDING, FR-RADIO-002-SLACK-SOCKET, FR-HOST-CONTROL-008-RADIO]
  - Specs: [SPEC-RADIO-001-CORE, SPEC-RADIO-002-SLACK, SPEC-HOST-CONTROL-001-OPERATIONS, SPEC-CONFIGURATION-POLICY-001-PLAN]
  - Interfaces: [IFC-RADIO-PROVIDER-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-CONFIGURATION-POLICY-PLAN-001]
  - Tests: [TC-CON-RADIO-001, TC-ACC-RADIO-003, TC-SEC-RADIO-004]
- Steps:
  1. Validate the owner's configured-identity, zero-interaction launch amendment.
  2. Add owner identity configuration and the exact private-channel grant set.
  3. Reconcile provider/project setup through bounded durable Hub state and its
     existing live worker; automatically reuse/create and invite, then verify Ready.
  4. Repair retained SSH material through the exact existing credential journal
     and generation-fenced registration, preserving work and unrelated resources.
  5. Test real local request/response paths, interrupted and repeated setup,
     historical metadata, missing keys, conflicts, native bounds and private
     admin responsiveness; run complete acceptance and packaging checks.
- Definition of done:
  - Normal launch with the supplied valid configuration requires no additional
    action, converges on one owned channel and ready route, and preserves retained
    work through the tested failures. Native qualification is reported separately.


T011 implementation and available automated/packaging checks are complete.
[Automatic launch validation](handoff.md#automatic-launch-validation-2026-09-11)
records exact commands, recovery coverage, fixture provenance and native/live
claims that remain unproved. This does not accept the broader release gates.

### T012 - Isolate Controller connections from lifecycle execution
- Depends on: [T005, T011]
- Impacts:
  - Requirements: [FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, NFR-PLATFORM-REL-003]
  - Specs: [SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER]
  - Interfaces: [IFC-HOST-CONTROL-RUNTIME-002]
  - Tests: [TC-CON-HOST-CONTROL-002]
- Steps:
  1. Record the reproduced service-lock contention and validate the owner's
     bounded independent-connection amendment before implementation.
  2. Separate bounded connection handling and committed health/quota reads
     from one queued state owner, preserving exact completion and wait leases.
  3. Prove blocked provider/recovery and slow-client isolation, delayed real
     completion, lease expiry/disconnect, overload and owner-failure behavior.
  4. Run package acceptance, build the matching Controller candidate, and
     repeat native Windows launch before declaring PR #86 merge-ready.
- Definition of done:
  - Recovery and Docker work cannot cause connection contention failures;
    registration acknowledges only its actual result, and live wait authority
    expires independently. Native qualification remains explicit until passed.

### T013 - One runtime authority and independent client connections
- Depends on: [T005, T011, T012]
- Impacts:
  - Requirements: [FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, FR-RADIO-007-LIFECYCLE, NFR-PLATFORM-REL-003]
  - Specs: [SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER, SPEC-RADIO-003-MISSION-CONTROL]
  - Interfaces: [IFC-HOST-CONTROL-RUNTIME-002]
  - Tests: [TC-CON-HOST-CONTROL-002]
- Steps:
  1. Amend ADR-022 and direct contracts for the owner-approved authority change;
     pass full canonical validation before implementation.
  2. Let the Controller reconcile exact owned environment inputs and allocate
     internal revisions; recover interrupted imports without native counters.
  3. Discover existing app-server connections directly; retain lifecycle safety
     only when actually starting, replacing or deleting runtime resources.
  4. Remove Hub runtime registration, use fresh exact capabilities, and migrate
     retained state while preserving jobs, requests, credentials and work.
  5. Prove recovery and client behavior, run complete checks and mounted-engine
     probes, update the PR and native verifier with remaining claims explicit.
- Definition of done:
  - Connections and handover require only exact endpoint/authentication/API
    compatibility. Runtime lifecycle has one authority; ordinary reconciliation
    needs no user repair, synchronized counter or duplicate Hub profile.
    Required native and broader release qualification remains explicit.

T013 implementation and available automated, packaging and mounted-engine checks
are complete. [Runtime authority validation](handoff.md#one-runtime-authority-and-independent-clients-2026-09-17)
records the migration, recovery and direct API connection evidence. The
[native Windows result](handoff.md#native-windows-launch-passed-2026-09-18)
now passes first/repeated launch; broader release gates are not accepted by
these tests.

**Physical-Mac generation correction (2026-09-21):** The 2/4 Controller versus
1/5 native/runtime observation exposed remaining counter synchronization in
T013. Reconcile independently stale native, Hub and Controller observations
against exact owned resources and the live process. Add the corresponding
TC-CON-HOST-CONTROL-002 regressions and retain original mutation targets. This
corrects the existing independent-client contract; it adds no service, store,
dependency or public interface.
Include the final Hub route-publication boundary: verified observations may
correct its retained runtime counters in either direction while its own route
revision, project identity, pending lifecycle and cleanup checks remain.
Preserve conversation identities and prove durable, idempotent registration.

**Owner-directed simplicity correction (2026-09-21):** Remove the native
Controller-registration cache and its duplicate import/cleanup bookkeeping.
Current operations already resolve Controller authority directly. Retain only
the existing serialized empty marker for earlier readers, consume old hints
without using them, and preserve actual runtime observations and mutation
targets. Prove that a profile-revision-only change causes no native write and
that stored environments, Fresh completion and exact deletion remain usable.

**Active-client qualification correction (2026-09-20):** A second native
`launch --connect` interrupted a running Radio turn without replacing compute
or its app-server. An idle repeated launch also changed only the plan fingerprint
and Radio route revision. The older client then failed its clean exit because
compatibility recording required an unchanged full state snapshot. Validate the
bounded package/test-intent amendment, reuse only a freshly verified unchanged
realization, and merge compatibility evidence only into matching current state.
Prove genuine input/lifecycle changes still take the guarded path. Complete the
same active-turn and overlapping-client replay before claiming this cell passed.

The correction and bounded replay now pass: unchanged launch with and without
connection preserves the active turn, and overlapping clients exit cleanly.
[Active client continuity evidence](../../reports/work-packages/WP-021/result.md#active-native-client-continuity-2026-09-20-to-2026-09-21-utc)
records the exact candidate, full Windows/Linux checks, live observations and
restoration. Broader client, lifecycle and release qualification remains open.

The 2026-09-18 native run passed MSVC compilation and Hub installation, then
failed at the native installation lock before Controller installation or either
launch. Its verification tooling correction is complete under the existing
acceptance intent: it preserves the source candidate, captures bounded current
lock/process observations, restores pre-backup service state on every backup
exit, and tests partial-stop, copy, restoration and post-backup installation
failures. Protected backups remain intact and unproved Windows observations
remain explicit. Do not add speculative product retries or treat a later
uncontended success as identification of this failure's owner.
The subsequent instrumented run passed on the unchanged product candidate,
including Controller installation and both launches. The original lock holder
remains unidentified. The owner closed
[issue #93](https://github.com/spacesuitdev/spacesuit/issues/93) because its cause
cannot be established retrospectively; no product correction is claimed. The
[merge-readiness review](handoff.md#merge-readiness-review-2026-09-18) records
the satisfied PR checks and the remaining release qualification separately.

The subsequent hardened-candidate launch exposed a missing successful
Controller `Released` response in the native adapter. The bounded T013
correction, regression tests, native replay and remaining Fresh recovery
failure are recorded in
[Controller release response qualification](../../reports/work-packages/WP-021/controller-release-response-2026-09-18.md).

### T014 - Qualify the hardened Hub runtime environment
- Depends on: [T013]
- Impacts:
  - Requirements: [FR-ENVIRONMENT-005-RADIO-SESSION, FR-RADIO-007-LIFECYCLE, NFR-PLATFORM-SEC-003]
  - Specs: [SPEC-ENVIRONMENT-005-RADIO-SESSION, SPEC-RADIO-001-CORE]
  - Interfaces: [IFC-ENVIRONMENT-RADIO-SESSION-001]
  - Tests: [TC-CON-ENVIRONMENT-002, TC-ACC-RADIO-003, TC-SEC-RADIO-004]
- Steps:
  1. Validate the bounded correction for the reproduced native image mismatch.
  2. Accept the single image-owned CA variable and prove all other environment
     deviations remain rejected through the existing Hub identity tests.
  3. Replace and recover the native Hub using its local hardened image; prove
     recorded project connections recover, then replay the affected journeys.
- Definition of done:
  - The approved image passes exact runtime verification and connection
    recovery without admitting arbitrary variables or weakening authority.
    Remaining release failures stay explicit.

### T015 - Recover verified inbound attachment staging
- Depends on: [T002, T007, T014]
- Impacts:
  - Requirements: [FR-ENVIRONMENT-005-RADIO-SESSION, FR-RADIO-005-ATTACHMENTS, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003]
  - Specs: [SPEC-ENVIRONMENT-005-RADIO-SESSION, SPEC-RADIO-001-CORE]
  - Interfaces: [IFC-ENVIRONMENT-RADIO-SESSION-001]
  - Tests: [TC-CON-ENVIRONMENT-002, TC-ACC-RADIO-001, TC-SEC-RADIO-003]
- Steps:
  1. Validate the owner-authorized session v2 contract and migration amendment.
  2. Verify and reuse exact owned inbox content across fresh requests and
     reconnects; reject altered or unsafe files without destructive cleanup.
  3. Prove visible permanent failure, safe transport recovery and matched-version
     upgrade/rollback while retaining work and preventing duplicate turns.
  4. Run complete checks and local image scans, then finish live inbound-file
     acceptance and record concise evidence before marking PR #106 ready.
- Definition of done:
  - A real Slack attachment reaches one agent turn with verified content;
    repeated staging and Hub recovery preserve that behavior. Unsafe files and
    incompatible peers fail closed and visibly; broader release gates remain open.

T015's implementation and available local qualification pass. The
[clean artifact qualification](../../reports/work-packages/WP-021/result.md#clean-artifact-and-live-migration-qualification-2026-09-20-utc)
records 988 Windows and 1,083 Linux tests, strict Clippy, local image scans,
visible settlement of the original expired input, and exact live file delivery
before and after Hub restart. Clean build targets supersede the earlier stale
shared-target results. Native interrupted-image recovery and coordinated
matched-peer rollback/re-upgrade preserve the owned workspace, history and
same-thread continuation without duplicate turns. Public enable passed after
an observed competing operation released the installation lock; no automatic
contention-recovery claim is made. PR #106 can proceed to review. Physical
platforms, the broader lifecycle/client matrix and release-artifact gates
remain open.

### T016 - Isolate unavailable conversation recovery
- Depends on: [T002, T007, T015]
- Impacts:
  - Requirements: [FR-RADIO-004-AGENT-DRIVER, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003]
  - Specs: [SPEC-RADIO-001-CORE]
  - Interfaces: [IFC-RADIO-AGENT-DRIVER-001]
  - Tests: [TC-INT-RADIO-001, TC-ACC-RADIO-001]
- Steps:
  1. Validate the bounded failure-isolation amendment before source changes.
  2. Retain conversation failure context for exact valid read/resume rejections
     without changing the public error code or weakening session protections.
  3. Prove failed-task retention, visible unavailability and successful other/new
     work, including Hub recovery and malformed/uncorrelated-response cases.
  4. Run complete package checks and matched local live qualification; record
     the missing historical rollout and other unproved release cells honestly.
- Definition of done:
  - An unavailable conversation cannot make a healthy environment unreachable;
    its original identity and work remain preserved and visibly unavailable.
    Other/new conversations complete real work without replay or replacement.

**Status (2026-09-20):** Implementation, complete Windows/Linux automated checks
and live Slack isolation before/after Hub restart pass for the local development
candidate. Restoring the original history and prior matched peers preserves
the retained data and native readiness. The existing result report records
the exact source revisions and evidence. Canonical review validation and PR
completion remain pending; broader package and release gates remain open.

### T017 - Preserve replies across long sessions and lost acceptance

- Depends on: [T002, T004, T006]
- Impacts:
  - Requirements: [FR-ENVIRONMENT-005-RADIO-SESSION, FR-RADIO-004-AGENT-DRIVER, FR-RADIO-005-ATTACHMENTS, FR-RADIO-006-DELIVERY, NFR-PLATFORM-REL-003]
  - Specs: [SPEC-ENVIRONMENT-005-RADIO-SESSION, SPEC-RADIO-001-CORE]
  - Interfaces: [IFC-ENVIRONMENT-RADIO-SESSION-001]
  - Tests: [TC-CON-ENVIRONMENT-002, TC-INT-RADIO-001]
- Steps:
  1. Validate the owner-approved v3 sequential/latest-response contract and
     exact native command-ID recovery before source changes.
  2. Simplify existing session retention and remove cumulative retirement.
  3. Recover proven unacknowledged turns and their owned result files without
     dispatch replay; test absent/ambiguous/crossed proof and repeated recovery.
  4. Build and qualify matching local Hub/base/project images, long Slack
     exchanges, preserved data and wrong-version/rollback behavior; clean up
     owned resources and complete repository checks.
- Definition of done:
  - Successful traffic cannot prevent a later reply read. Proven native work
    reaches normal durable delivery, and uncertain work is never rerun.
    Record concise evidence and close checkpoint E only after live qualification.


**T017 status (2026-09-24):** Source, Windows/Linux checks, real long-session
replies, matched-peer upgrade/rollback, active Hub-restart reply/file delivery,
and same-task file/permission retention across environment relaunch pass.
PR 140 repairs the current official Codex updater prerequisite. The
[current-Codex result](../../reports/work-packages/WP-021/result.md#current-codex-socket-and-permission-recovery-2026-09-24)
records exact artifacts, the saved-profile compatibility boundary and the
single fixture retained for G. PR 141 is merged; final trusted review passes,
and the consolidated hosted Mac run passes 1,138 tests on each architecture.
T017/checkpoint E's bounded behavior and review are complete. G and owner-
deferred physical mobile remain separate; no aggregate gate is accepted.

### T018 - Stop and delete without waiting for task completion

- Depends on: [T007, T017]
- Impacts:
  - Requirements: [FR-RADIO-007-LIFECYCLE, FR-HOST-CONTROL-009-RUNTIME-CONTROLLER, NFR-PLATFORM-REL-003]
  - Specs: [SPEC-RADIO-001-CORE, SPEC-RADIO-003-MISSION-CONTROL, SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER]
  - Interfaces: [IFC-HOST-CONTROL-RUNTIME-002]
  - Tests: [TC-ACC-RADIO-003, TC-CON-HOST-CONTROL-002]
- Steps:
  1. Validate the owner-approved teardown amendment.
  2. Remove per-task Stop barriers, preserving current authority, actual worker
     I/O release and durable recovery.
  3. Test active/retired/unavailable tasks, provider outage, authority, retained
     relaunch and selected Delete; complete package acceptance checks.
  4. Qualify live Stop/relaunch/Delete on the owned fixture and remove it;
     record concise evidence and complete review.
- Definition of done:
  - Stop/Delete reaches runtime shutdown without awaiting task completion or
    delivery. Stop retains saved data, Delete cleanup converges and unrelated
    work remains intact. No uncertain command is replayed.

**T018 status (2026-09-24):** Implementation, Windows/Linux checks, both hosted
Mac jobs and live archived/active Stop, retained relaunch and native full
removal pass. The [teardown result](../../reports/work-packages/WP-021/result.md#stop-and-delete-teardown-verification-2026-09-24)
records exact source/artifacts, deterministic remote Delete coverage and
cleanup. Final trusted review and merge remain pending. The separately
observed Codex updater quiescence defect belongs to WP-006 T008; physical
mobile and aggregate gates remain outside this result.

### T019 continuation — async questions in Spacesuit and Desktop

1. Validate the owner-approved driver and provider amendment under the existing
   T019 gates.
2. Implement typed question observation, selected/custom answers, authoritative
   reconciliation, and retirement of the exact provider card.
3. Test stale, crossed, duplicate and recovered observations, long choices,
   multiple questions, and existing blocking question behavior. Run formatting,
   workspace tests, strict Clippy and full trusted specification tooling validation.
4. In disposable work, answer once by selecting an option and once with original
   text in Slack. Inspect the same Desktop chat for the corresponding answers,
   continued work and closed question. Answer from Desktop and inspect Slack
   closure. Record the actual clients and any unobserved step in the WP result.

The November 27 implementation passed the local workspace and the four-turn
Slack Web and macOS Desktop qualification. See the
[async question result](../../reports/work-packages/WP-021/result.md#asynchronous-question-round-trip-2026-11-27).

### T019 - Enable and qualify native structured questions (issue 180)
- Depends on: [T001, T004]
- Impacts:
  - Requirements: [FR-CONFIGURATION-POLICY-001-CONFIG, FR-RADIO-004-AGENT-DRIVER, FR-RADIO-011-NOTIFICATIONS]
  - Specs: [SPEC-CONFIGURATION-POLICY-001-PLAN, SPEC-CODEX-002-CONTROL, SPEC-RADIO-002-SLACK]
  - Interfaces: [IFC-CODEX-SESSION-001, IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001]
  - Tests: [TC-CON-CONFIGURATION-POLICY-001, TC-CON-RADIO-001, TC-ACC-RADIO-001, TC-ACC-RADIO-003]
- Steps:
  1. Qualify actual upstream Default-mode requests, answers, feature configuration
     and retained-task permissions; validate this bounded canonical amendment.
  2. Implement feature defaults, ordinary driver negotiation, versioned question
     details and native Slack controls/strict answers with existing authority.
  3. Test retained-state compatibility, malformed/secret and stale/replayed inputs,
     exact first-response wins, notification policies and eligible approvals.
  4. Run complete local package checks and prove real Slack Web and physical-phone
     answer/continuation. Record publication, mention and observed push separately.
- Definition of done:
  - Real questions work through ordinary registration and same-task continuation;
    unsupported-only, modal-only or unobserved phone results cannot close issue 180.
  - Concise result records exact commands, outcomes and every unproven claim.

**T019 status (2026-10-08):** Implementation, full Windows/Linux package checks,
native Default-mode qualification, and live Slack thread/App Home questions,
custom answers, notification policies and eligible approval pass. The owner
confirmed the physical-phone answer and Slack push. The
[issue-180 result](../../reports/work-packages/WP-021/result.md#native-default-mode-questions-issue-180-2026-10-08)
records source/artifacts, commands, retained-state compatibility and distinct
publication/mention/push observations. Final trusted review is recorded with
the pull request. Aggregate G8R/G10 and unobserved desktop push remain unclaimed.

### T020 - Harness-neutral Slack question form title
- Depends on: [T019]
- Impacts:
  - Requirements: [FR-RADIO-002-SLACK-SOCKET]
  - Specs: [SPEC-RADIO-002-SLACK]
  - Interfaces: []
  - Tests: [TC-CON-RADIO-001]
- Steps:
  1. Title the question form opened from a task thread or App Home
     `Answer questions`, the same as the thread button.
  2. Assert the title in the question-form test and run
     `cargo test -p spacesuit-radio`.
- Definition of done:
  - The question form names no harness and the radio crate's tests pass.

### T021 - Harness-neutral Slack approval and steer forms
- Depends on: [T020]
- Impacts:
  - Requirements: [FR-RADIO-002-SLACK-SOCKET, FR-RADIO-008-MISSION-CONTROL]
  - Specs: [SPEC-RADIO-002-SLACK, SPEC-RADIO-003-MISSION-CONTROL]
  - Interfaces: []
  - Tests: [TC-CON-RADIO-001, TC-ACC-RADIO-003]
- Steps:
  1. Title the approval review form `Review request` and the steer form opened
     from a task thread or App Home `Steer agent`.
  2. State in the approval form and the Slack guide that the agent supplied
     the request text, and recompute the public `contentRevision`.
  3. Assert the titles and the approval guidance in the approval, thread steer
     and App Home steer form tests and run `cargo test -p spacesuit-radio`.
- Definition of done:
  - No Slack form title or approval guidance names a harness, the guide
    matches the form, and the radio crate's tests pass.
