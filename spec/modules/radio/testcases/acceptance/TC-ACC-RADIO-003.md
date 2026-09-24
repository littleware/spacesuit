---
id: TC-ACC-RADIO-003
aliases: []
type: testcase
level: acceptance
title: Operate the multi-project Mission Control journey
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-09-24'
verifies:
- FR-HOST-CONTROL-008-RADIO
- FR-RADIO-003-AUTHORITY
- FR-RADIO-004-AGENT-DRIVER
- FR-RADIO-006-DELIVERY
- FR-RADIO-007-LIFECYCLE
- FR-RADIO-008-MISSION-CONTROL
- FR-RADIO-009-CONCURRENT-AGENTS
- FR-RADIO-010-CATALOG-CONTROLS
- FR-RADIO-011-NOTIFICATIONS
- NFR-PLATFORM-REL-003
spec_refs: [SPEC-HOST-CONTROL-001-OPERATIONS, SPEC-RADIO-001-CORE, SPEC-RADIO-003-MISSION-CONTROL]
use_case_refs: [UC-MISSION-CONTROL-001]
automated_by: ['crates/spacesuit-radio/src/hub.rs::text_lifecycle_requests_open_selection_without_admitting_a_mutation']
---

# TC-ACC-RADIO-003: Operate the multi-project Mission Control journey

## Preconditions

- WP-021's declared hard dependencies and entry gates are accepted, and the
  owner activation recorded in the work-package registry is current. G9 is a
  downstream finalization gate, not a precondition.
- One owner has locally registered at least two projects, three independent
  environments and their authenticated Radio sessions, their immutable Slack
  installation/project-channel routes, and notification
  policies `off`, `needs-attention`, and
  `needs-attention-and-completion` across the test matrix.
- Each project has a pinned official app-server; the servers intentionally
  advertise different model/effort catalogs. Native Slack desktop and iPhone
  clients plus Codex Desktop/Remote are available.

## Steps

For the owner-approved Fresh/Reuse increment, additionally prove:

- On Slack Web and native iPhone, New task defaults to Fresh and has no prompt
  field. Opening and dismissal create no root, operation or model turn. Fresh
  from a project with no environment prepares one independent clone at the
  recorded exact source, separate Codex state and unchanged
  configured authority. The same blank conversation progresses Starting to
  Ready only after native launch/admission and exact Hub session registration.
- Verify Fresh's default explicitly uses spacesuit.yaml at launch and any
  last-reported source is only a preview. Change valid configuration after
  registration and before a new launch without re-registering; verify the new
  values are used. Repeat after a failed creation when another actual launch
  is required. Edit YAML during a running session and verify that Refresh,
  reconnect and registration recovery leave its configuration unchanged;
  an actual relaunch reads the edited values. Then override
  with main, another branch and a PR number. Verify the common clone uses the
  requested source in the same repository and records the exact resolved
  commit. A configured omitted ref uses the advertised repository default.
  Branch and PR changes inside the resulting workspace follow ordinary Git.
- Becoming Ready and creating a Reuse destination invoke no model turn.
  Reuse selects the exact currently ready environment without a Controller
  call, discloses shared files and has distinct conversation history. Its
  first later ordinary owner message uses existing ingress and attaches the
  returned Codex thread. Ready before that message means an exact blank
  attachment reservation; verify no invented Codex thread ID or history.
- Native pagination reaches every eligible project/environment/task under the
  existing limits and revalidates changed selections. No 100-option truncation
  or display-name fallback is permitted. Starting, unavailable, cancelled,
  failed and wrong-generation destinations reject early messages without
  automatically executing them after readiness.
- Inject crashes before/after the Ready reply and before/after its durable
  timestamp commit. Prove its exact authenticated bot/app/root/marker and
  message time are recovered from the post receipt or one bounded read of up
  to 100 replies. No ambiguous attempt is reposted and no conflicting root edit
  occurs before reconciliation. Missing or duplicate matching metadata remains
  visibly uncertain. Retain an ordinary first reply posted after Ready but
  before Hub recovery; reject pre-Ready text and attachments through history and
  delayed live delivery after settlement/restart. Reordered post-Ready messages
  stay eligible. Prove no history recovery, ingress job, attachment acquisition,
  thread creation or turn during unconfirmed readiness. Exercise cancellation
  during an ambiguous post, late completion, and reserved metadata capacity.
  Preserve confirmed boundaries across upgrade; recover an old root-edit
  attempt with a coarse same-second timestamp only by exact authenticated
  marker/editor proof, then persist its resolution before a fresh-session reply
  or pending cancellation cleanup. Never treat that edit time as a new cutoff.
  Verify one real Slack Ready reply and the first later ordinary message on
  the native qualification venue.
- Duplicate modal deliveries retain one operation and immutable digest.
  Exercise interruption before/after durable admission, root publication,
  confirmed root mapping, Controller reservation/claim/completion and Hub route
  readiness. Verify exact mapping reuse, no second environment or uncertain
  model replay, and explicit at-least-once uncertainty before the root receipt
  commit. Changed selections under the same identity conflict.
- Verify Starting counts against capacity before provisioning. Exercise full
  bounds, stopped retained storage, worker absence/revocation, crossed project
  or runtime authority and configuration drift after operation selection,
  default-allow and strong-mode launch, safe failure, exact retry and cancel
  before/after native dispatch. Partial state remains owned and visible;
  cancellation purges no files. Confirm local admin and health remain
  responsive during the bounded worker wait and blocking launch I/O.
- Inspect retained records: at most 256 creation/lifecycle records combined,
  each creation at most 8 KiB within the existing 4 MiB Hub-state bound; no
  prompt or new content spool exists for creation. Compare ordinary first-
  message job/deduplication and recovery with the existing contract. Keep
  deterministic tests, prototype checks and actual native observations distinct.

1. Open App Home with pending questions, approvals, failures, unavailable
   sessions, active turns, and completed replies across two projects. Verify
   Needs you is initial, pending requests override Working, and policy off
   does not hide attention. Use All work and Projects to compare every task,
   project, environment, count, activity, health, and policy with authoritative
   Hub/core/app-server state. Exercise more tasks than one page, equal activity
   timestamps, duplicate display names, deleted anchors, and activity/state
   changes between pages; prove deterministic order and explicit stale-page
   recovery without target substitution. Verify Reply ready does not assert
   goal completion.
2. Open each visible task directly in its native provider conversation in one
   tap on Slack Web and native iPhone. Verify unavailable permalinks produce
   an honest detail/recovery action, and link retrieval is bounded to a
   requested visible page with no idle polling. Drill into projects and task
   details; verify every link and control targets the
   exact immutable Slack installation/channel/conversation/provider attachment,
   project, environment generation, app-server, Codex thread, and Radio writer fence.
3. Start two concurrent agents in one project on distinct owned writable
   targets and one agent in another project. Run substantive turns together
   and probe files, credentials, services, outputs, Hub state, Slack
   messages, and cleanup for crossing.
4. Send normal prompts, applicable textual commands, button equivalents,
   exact Codex status, model/effort changes, steer, interrupt, and a literal
   slash-looking prompt. Verify status is the documented Codex result for the
   selected thread while Hub/provider/session/Controller health is separately
   labeled.
   Textual Stop/Restart opens selection guidance without admitting lifecycle
   or model work. Message and app-mention representations and transport retries
   of the same logical message reuse one notice identity; a distinct owner
   message has its own identity. Acknowledge each transport delivery separately
   and retain the existing provider-delivery uncertainty.
   Open native Settings for exact ready threads with and without an active
   turn. Compare displayed current model/effort with authoritative settings and
   choices with each server's live ordered catalog, including hidden/removed
   models, different effort lists, explicit unset effort and unavailable current
   values. Verify no default is mislabeled as current and no unavailable route
   performs downstream work or selects another target. Test native option,
   label, token and block limits with explicit unavailable/refresh results.
   Verify Loading opens before the bounded catalog read. Navigate 100-model
   pages through the 1,000-model bound; use upstream ordering different from ID
   order and retain it on open, page, confirmed change and an actual externally
   observed setting change. Repeated identical semantic state, including while
   pending, must not update the view merely because tokens changed. Legacy
   ListModels renders the complete ordered inert text and Home Settings guidance.
   Select model and effort independently; verify the subsequent-turn meaning,
   immediate native action, Close and absence of extra confirmation/Submit/Save.
   Opening/closing alone changes
   nothing. Delay confirmation and show pending; after matching confirmation,
   verify both current values and effort options refresh for only the selected
   thread. Include model changes that preserve effort or select a native default,
   and reject an old native effort selection after a native model change consumes
   its revision. No turn is
   started or interrupted to change settings, and no Controller call occurs.
   Confirm successful native changes update only the modal/current view, with
   no routine chat Status, staged success presentation or fabricated delivery
   receipt. Real mutation failures retain existing durable Attention/failure
   output. Read-only opening/page/catalog-refresh failures before admission show
   unavailable and create no mutation job; later failures preserve the admitted
   job. Verify one transient view target within its 931-byte field bound and no
   retained catalog/raw view/trigger. Close/reopen replacement, authority change,
   original expiry, inaccessible view and restart release it; closing leaves
   admitted work intact. Refresh and pagination cannot extend the launcher's
   original expiry or revive any old choice.
   Accept a current unchanged selection and report unchanged, then replay its
   delivery. Lose an acknowledgement, race a second native or textual Settings
   submission while the native job is pending, and refuse a native submission
   while an earlier textual setting job is unsettled. Restart before dispatch
   and after an uncertain update. Verify one stable job, one consumed revision
   and at most one pending stamp; same-event retries return the original disposition and
   another event cannot reuse its token. Preserve pending/uncertain outcomes
   until committed recovery or authoritative confirmation resolves them.
   Exercise selected-option removal/incompatibility and authority drift between
   opening, admission and dispatch; unrelated catalog changes that leave the
   chosen option valid; failed/uncertain writes; maximum revision; and legacy state with
   absent Settings metadata. Verify no stale dispatch, dirty-candidate dispatch,
   replay, counter wrap/reset or false success. Terminal settlement clears only
   the stamp and preserves job/deduplication identities and consumed authority.
   Record actual Slack Web and native iPhone Settings behavior separately from
   automated validation; this increment does not qualify aggregate provider v4
   conformance.
5. Produce progress, question, eligible approval, blocked, failure, and
   completion events under each notification policy. Verify App Home always
   updates and only selected events publish notification-eligible messages.
   Drive repeated native agent-message deltas through the accepted exact turn;
   verify bounded Home text changes and no new progress outbox record or
   provider conversation post is created, including after time advances and
   during environment drain. Reject a stale or cross-turn progress event before
   accepting its effect. Deliver the authoritative terminal answer and pending
   requests normally, preserving ordered retry. Recover an already durable
   progress envelope with its original identity and expiry; do not rewrite or
   drop it. Qualify the absence of repeated replies separately on Slack Web and
   native iPhone; no test implies a delivered mobile push.
   For selected question, approval, failure and completion presentations,
   verify current project/task labels and the reason from the original
   presentation appear once in the first message and its existing native
   block card, with the owner mention once and unchanged response controls.
   Verify the same context reaches a file result's existing initial comment.
   Refresh context before every normal, drain/Stop, recovered-outbox and
   attachment-acquisition delivery batch. Change a title or task status while
   an event is pending: current labels may refresh, but the reason still
   describes the original event. Missing labels are explicitly unavailable;
   cross-project/attachment/session/thread/generation/fence drift cannot use
   another route's context or expose raw identifiers.
   Exercise 80/96-scalar label and 240-raw/1,000-escaped-scalar context bounds,
   Unicode, truncation, mention/markup injection and native block limits.
   Compare original serialized envelopes/digests, source chunks/message IDs,
   expiry, metadata and action payloads across refresh, retry and recovery.
   Include an already-rendered first request near or beyond the 40,000-character
   native bound after escaping. If optional context cannot fit, original
   delivery must remain unchanged; record this contextual-preview case as
   unavailable or failed, not a passing full-context fallback. Preserve the
   owner's remaining full-context qualification requirement. Record Slack Web
   and native iPhone contextual-preview observations separately from tests and
   provider publication; do not infer delivered mobile push.
   In project detail, use the registered owner's native control to select Off,
   Needs attention, and Attention and completion. Verify the initial default,
   exact saved value, durable success and project-local eligibility under each
   choice; Needs you must still contain authoritative attention when Off.
   Repeat preference viewing and saving for a registered project with no
   environment/task, unavailable environments, and a disabled or unhealthy
   Runtime Controller. Prove zero environment-session/app-server/Controller
   calls for this operation and no broader target fallback.
   Change policy while a route has active work, queued delivery and pending
   request displays. Verify existing delivery rules, route-service identity,
   app-server connection, writer fence, pending requests and display eligibility
   remain intact, without reconnect, interruption or replay. Restart the Hub
   and verify the saved policy and notification-control revision are restored.
   Read prior state without the private revision field and verify a zero
   default; do not claim an older binary can read newly amended state.
   Exercise a valid unchanged selection, repeated successful-change delivery,
   policy A-to-B-to-A, detach/re-registration under the same IDs and a change to
   another project while a control is open. Verify checked global revision
   advancement only for actual committed changes/new registrations/detachments,
   explicit refresh for stale controls and unchanged other-project policy.
   Inject durable-write failure and revision exhaustion at policy change,
   registration and detachment. Prove no partial change, wrap/reset or false
   saved result; duplicate/no-op/failed operations advance no revision.
   Lose a commit reply or readback and verify an explicit uncertain outcome
   until a fresh committed-state read establishes the saved policy, with no
   replay of the old choice. If a stale opaque token cannot authenticate its
   original target, verify Projects offers explicit selection/refresh without
   claiming to recover that target. Observe zero downstream calls from the
   preference operation separately from independently requested lifecycle detail.
6. Inspect every compact task row on Slack iPhone and Slack Web. Verify the
   objective, project/environment, state, relevant update and activity age,
   with operational details and infrequent controls available by drill-down.
   Verify the bounded summary,
   progressive disclosure, controls, and response flow remain usable without
   raw diffs, logs, debug lifecycle messages, or hidden reasoning.
   From Home, open Answer for an eligible question and verify the actual
   normalized question text/options in the native form; submit an answer and
   prove the selected app-server request receives that normalized response.
   Open Review for an eligible inner approval, inspect its supplied request
   text, then exercise explicit Approve and Deny. Include reason-only and
   command-only normalized text and verify neither is falsely advertised as a
   complete command/diff preview. Dismiss each type of modal and prove opening
   or dismissal alone sends no response and consumes no pending request.
   Add several pending requests to one task and use Home's Review requests to
   open task detail, then select one bounded per-request Answer/Review button.
   Verify identical text or reordered requests cannot substitute a target,
   full signed correlations fit the existing button bound, and Home retains
   its current row/block budget and controls.
   Recheck owner, provider attachment, project, environment/session/app-server,
   generation, thread, turn, request kind/identity, plan, Radio writer fence,
   capability and expiry at both launcher and submission. Tamper with each
   applicable identity or change it between stages and prove rejection before
   dispatch. Verify forged model-authored controls remain inert.
   Resolve a request through an official client before Home opening and again
   while a modal is open; submit competing and duplicate responses and prove
   upstream first-response-wins, with stale Home/modal/message controls
   invalidated. Expire a Radio interaction while its native request remains
   pending and prove Home rendering, modal handling, display reconstruction
   and a replayed launcher neither extend nor reissue the existing correlation.
   Preserve baseline upstream replay/recovery and duplicate suppression: a
   fresh correlation issued by existing authorized recovery can serve the
   still-pending native request, while every old expired token stays invalid.
   No replay or refill is initiated solely for display content. Verify outer-
   authority-widening inner approvals remain denied by the existing boundary.
   Exercise exact provider/content/cache boundaries and one-over-bound input,
   including eight retained displays, 256 KiB charged per driver and 16 MiB
   aggregate across several drivers. Verify UTF-8 strings and allocated
   question/option vector storage are charged, immutable projection clones do
   not duplicate retained bodies, and charge is released only after the final
   retained reference drops. At the 24-hour deadline from a display's own
   initial in-memory admission, prove the display is removed while pending
   metadata and native request authority are unchanged. Home reads, modal opens,
   descriptor clones and duplicate in-memory request events cannot reset this
   deadline. Test absent content, request removal, turn cleanup, route/driver
   teardown and Hub restart.
   Existing supported request replay/recovery may admit content joined only to
   current core authority, including a fresh baseline-authorized correlation;
   otherwise Home shows truthful pending attention, explicit unavailable
   content and exact-task recovery. Verify
   deterministic overflow refuses only the new display copy, preserves pending
   metadata/events/response behavior and existing displays without truncation
   or eviction, releases content according to the specification, and creates
   no durable display-content record, provider-history reconstruction or
   delivered-outbox retention.
7. Restart the Hub and one app-server/environment session, disconnect/reconnect Slack,
   remove provider history, and replay stale/duplicate events and controls.
   Verify reconstruction, explicit degraded state, and idempotency.
8. Pair a phone directly with an environment at launch. With Desktop closed,
   use Codex Remote to send and observe a real turn. Request another pairing
   code from the authorized owner's existing Slack attachment after launch;
   verify requester-only delivery, upstream expiry, and no code in agent or
   durable Hub output. Verify an unauthorized user and a replayed pairing
   command cause no upstream pairing request. Restart the environment with its
   retained Codex state and prove the paired phone returns without re-pairing.
   Verify required relay egress in strong mode with unrelated access denied.
   Register Desktop through its authenticated loopback SSH endpoint as well.
   While an official client remains attached, connect Radio or another official
   client to the same exact thread and verify Spacesuit imposes no prior-
   disconnect, client-ownership, idle, or no-pending-request precondition. Accept
   either upstream co-subscription or clean displacement. For co-subscription,
   verify shared authoritative thread events, one active turn across client
   input and exact controls, and first-response-wins pending-request resolution.
   For displacement, reconnect the displaced client and verify it resumes the
   same thread and accepted state on the same app-server process. Reject only a
   changed process or generation, wrong thread, stale turn or request, stale
   Radio fence, or stale signed correlation before mutation; never reject
   client presence or reconnect itself. Make no claim that Spacesuit can
   enumerate, evict, exclude, or prevent reconnect by official clients.
   Include ordinary repeated native launch with unchanged inputs, both with and
   without `--connect`, during an active Radio turn. Verify the accepted plan,
   route, environment and app-server identities remain unchanged and the turn
   completes without interruption or replay. Let overlapping native clients
   exit successfully in either order; preserve the current compatibility
   observation without reverting unrelated state. Change the selected image,
   configuration/projection inputs or lifecycle identity and verify normal
   activation or stale-state rejection still applies before mutation.
   Prove the Hub uses only `IFC-ENVIRONMENT-RADIO-SESSION-001` for Radio thread
   control and performs no direct Docker/backend exec/attach; no Slack
   pair/bind ceremony participates in any route.
9. Retained-stop one exact environment through Mission Control with active
   turns, queued work, Authorized targeted controls and attachment-pending
   work on its existing attached threads. Prove the route becomes unavailable
   before any automatic interrupt, and the exact admitted Stop automatically
   admits at most one durable Interrupt Radio job per attachment. Freeze the
   first authoritative current active target observed after admission using
   the existing optional Radio job ID, turn reference/generation, app-server
   process generation and Radio writer fence; prove a later turn cannot be
   substituted within that Stop. Verify current core/driver route and Hub
   lifecycle profile/environment authority before dispatch.
   Crash or reconnect before dispatch and after it is durably Dispatched;
   preserve the same command/target, never replay an uncertain dispatch, and
   never derive replay authority from the replacement connection's binding.
   Include exact orphan ingress left before Radio-job persistence; preserve
   its original scope/digest/expiry and fail expired or mismatched recovery
   instead of purging it through generic ingress reconciliation and creating
   a fresh automatic attempt.
   Delay or lose the acknowledgement and independently delay authoritative
   settlement. A successful interrupt without settlement stays Stop pending;
   an exact authoritative read can prove settlement even if the acknowledgement
   was lost. Rejection or an unconfirmed attempt may durably fail; show the
   failure and permit a fresh currently authorized owner Stop while keeping
   ordinary work fenced. While pending, show Stop pending and hide/reject a
   duplicate Stop or conflicting Restart, including an older signed control.
   Prove the private drain path holds queued, other Authorized and
   attachment-pending jobs unchanged, starts no new/queued turn, and performs
   no route-service provider history/ingress poll or attachment acquisition.
   Process authoritative terminal and pending-request-resolution events and
   required result/presentation effects through the existing durable outbox
   boundary, retaining normal provider policy, ordering and delivery retries.
   Before Controller compute mutation, require fresh exact native thread reads
   with strict Idle and no in-progress turn, synchronized current
   attachment/route/core state, no active turn or pending native request and no
   dispatched/running/cancel-requested Radio work, and the live worker
   quiescence boundary. Inject cached Idle, NotLoaded, a locally
   synthesized terminal event, missing core/connection, failed read and changed
   generation/fence; none may satisfy that proof. Sending or acknowledging an
   interrupt alone also cannot claim quiescence or saved state.
   After exact relaunch, test held targeted-control dispatch against changed
   turn, app-server process generation and Radio fence, plus current
   core/driver-route mismatches. Compare every persisted target field and
   validate the exact current route before I/O; reject stale work instead of
   rebinding it. Prove Restart, generic unavailability and local recovery
   acquire no automatic interrupt, and unrelated routes continue normally.
   Let the admitted lifecycle finish or fail. Leave the retained environment
   unavailable and Socket Mode idle, then prove zero
   history/environment-session/app-server/Controller work
   while its provider connection can still receive inspect or an eligible
   default-allow restart. Fully
   remove the last environment/profile and prove provider ingress remains
   available while history and all local downstream call counts stay zero.
   Relaunch locally and prove exact registration/revalidation precedes
   readiness and resumption; `spacesuit` exits after each local operation.

## Expected results

- Aggregate and drill-down state match trusted facts, Hub-authored actions never cross, and
  concurrent writers remain independently owned.
- Attention, ordering, pagination and exact action targets are computed from
  provider-neutral shared data before Slack rendering. Adapter tests prove
  native control normalization and presentation without duplicating those
  rules. Future provider qualification reuses the same behavior cases and
  records explicit native-surface capability differences.
- Text, visual controls, model/effort selection, steer, interrupt, and literal
  prompts have exact selected-agent semantics.
- Settings shows confirmed current values and live ordered choices, supports an
  idle attached thread, and applies independent selections only through existing
  subsequent-turn operations. Durable single-use admission and confirmation
  distinguish pending, unchanged, changed, failed and uncertain outcomes without
  replacing routes, starting a turn or claiming provider conformance.
- Notification publication matches each project policy; mobile push delivery
  remains an explicitly upstream-owned best-effort observation.
- Available notification context is current inert descriptive content joined
  to the exact route; its reason describes the original presentation. Source
  content, delivery partition/identity, actions and retry semantics remain
  unchanged. An unrepresentable context preserves delivery but leaves that
  full contextual-preview qualification case explicitly unmet.
- Project detail exposes all three fixed notification choices to the current
  registered owner independently of environment, task and Controller health.
  Policy and its global control revision commit together before save success,
  survive restart and reject stale or repeated changes without restarting
  route services or hiding Needs you attention. Another project's saved policy
  never changes as a consequence of refreshing a globally stale control.
- Home Answer/Review presents the selected actual normalized request and uses
  only existing response actions. Launching, closing and provider receipt are
  not request acceptance; exact current authority is checked twice, and only
  the app-server's accepted response resolves it. Missing content is explicit
  and never changes pending authority, attention or provider retention.
  Display expiry is independent of native request and Radio interaction
  lifetime; Home creates no correlation renewal or recovery-policy change.
- Restart and provider gaps do not change immutable routes/provider attachments
  or make Slack authoritative.
- A new client is admitted without a Spacesuit-required disconnect. Upstream
  may retain both subscriptions or cleanly displace one; reconnect continues
  the same Codex thread and app-server process. Co-subscribed clients share the
  authoritative thread, one active turn, and first-response pending-request
  resolution. Radio-local fencing does not establish cross-client exclusion.
- Remote project selection works without a Spacesuit Remote UI, SSH gateway,
  public port, or per-agent SSH allocation.
- Retained stop, unavailable idle state, and local relaunch preserve exact
  route/generation ownership: only an exact authorized admitted lifecycle
  operation may finish against its unavailable route; terminal failed Stop
  permits a fresh authorized owner Stop, and only exact local
  revalidation makes the route ready again.
- Remote Stop uses one frozen durable interrupt attempt per exact
  attachment/lifecycle job, holds other work and remains visibly pending until
  authoritative settlement or a visible terminal failure. Compute cannot stop
  before strict fresh upstream idle/no-in-progress proof, synchronized
  route/core state and completed worker drain. Reconnect cannot replay
  uncertain dispatch, and later held targeted controls fail before I/O when
  their persisted target or current core/driver route is stale. Pending Stop
  excludes another Stop/Restart; terminal failure permits a fresh owner Stop
  without granting general unavailable-route dispatch authority.

## Test data

- Unicode/long/identical display names; more cards than one App Home page;
  model and command drift; stale actions; duplicated/reordered events; summary
  injection; Hub/session/app-server/provider failures; three policy values; and
  the Windows 10 Docker Desktop host cell required by the active phase. Full
  Apple Silicon/Intel macOS Docker Desktop/OrbStack qualification is deferred
  to the owner's physical MacBook Pro.
- Empty/unavailable registered projects, active route/pending-request sentinels,
  legacy Hub state without the control revision, reused registration IDs,
  policy/revision transition schedules, failed-write injection and maximum-u64
  revision state for the bounded preference checks.
- Heterogeneous live Settings catalogs, unset/unavailable current effort,
  provider-boundary values, confirmation delays and pending Settings snapshots
  with duplicate, option/authority drift, restart, failed-write and
  exhausted-revision schedules.

## Evidence / observability

- Redacted project/agent/Radio-lease/port graph, catalog digests, action and
  client-admission, displacement/reconnect, active-turn, and first-response traces,
  state comparisons, notification decisions/publication receipts, mobile
  screenshots without user content, restart traces, and cross-target spies,
  including route-unavailable commit, Hub worker-quiescence, zero-downstream-
  call, exact-revalidation, and ephemeral-launcher observations.
- Use synthetic question/approval content for Home rendering and boundary
  evidence. Retain only concise outcomes for selection, authority, expiry,
  replay and content-release checks; exclude real request/response bodies.
- Retain concise redacted preference outcomes and commit/revision comparisons,
  zero-downstream-call and no-restart observations, and Slack Web/native iPhone
  selection evidence separately. Exclude real identifiers and signed tokens.
- Retain concise Settings catalog/confirmation and job/revision outcomes plus
  separate Slack Web/native iPhone observations. Use synthetic choices and
  exclude original opaque tokens, raw provider bodies and user content.

## Selected-environment Delete acceptance (2026-09-08)

With two owned environments in one project, open Delete for one exact
environment and inspect the separate permanent workspace/Codex-history
confirmation. Cancel once and prove zero effects. Confirm a fresh valid control;
prove exact owner/capability/generation checks, visible pending state, no
conflicting lifecycle admission, exact active-turn interruption and strict
authoritative quiescence before cleanup. No cached status or local state
clearing can substitute.

Exercise native full removal and assert absence of the selected environment's
owned runtime/storage, native record, Controller profile, Hub route/threads/
attachments/SSH artifacts. Preserve its bounded Delete result delivery until
the final receipt reaches Slack, then settle it. Other environment data and the
project/channel/notification registrations remain. Duplicate delivery and
Hub/Controller/worker restart preserve one deletion. Partial cleanup is visibly
uncertain; it never produces Deleted or a replacement environment.

Record deterministic results and the approved native Slack Web deletion of a
task-created test environment separately. Native iPhone and unavailable host
qualification remain explicitly unproved until observed. Retain only exact
commands and concise counted outcomes, not user content or resource dumps.

## Zero-interaction project launch (2026-09-10)

From the actual configured project, run ordinary `spacesuit launch` with supplied
Slack app/bot credentials, channel-management grants and `owner_user_id`.
Require automatic Hub readiness, one private project channel, owner membership,
provider/project/environment registration and working ordinary Slack conversation,
with no further authorization, selection, registration code, setup command or SSH
operation. Repeat with existing registration aliases, interrupted create/invite
responses, Hub restart, archived/missing channels and missing retained key files.
Repeat launch and concurrent attempts; require one channel and preserved work.
Separate automated loopback/native source evidence from real Slack Web/iPhone and
physical-platform qualification; do not infer the latter from a startup smoke test.


For the automatic-launch continuation, include a retained healthy network
controller: rotate the configured token or remove retained SSH material,
relaunch the same project, and verify actual repaired Radio registration before
Ready without replacing that controller. Reject credential/target fields in
its closed private reconciliation request. Record native journey proof separately.
