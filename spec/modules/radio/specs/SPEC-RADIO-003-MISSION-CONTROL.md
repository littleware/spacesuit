---
id: SPEC-RADIO-003-MISSION-CONTROL
aliases: []
type: spec
title: Multi-project Radio Hub Mission Control
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-09-17'
implements:
- FR-RADIO-007-LIFECYCLE
- FR-RADIO-008-MISSION-CONTROL
- FR-RADIO-009-CONCURRENT-AGENTS
- FR-RADIO-010-CATALOG-CONTROLS
- FR-RADIO-011-NOTIFICATIONS
- NFR-PLATFORM-REL-003
- NFR-PLATFORM-SEC-003
- NFR-PLATFORM-PRIV-002
interfaces:
  provides: []
  consumes: [IFC-RADIO-PROVIDER-001, IFC-RADIO-AGENT-DRIVER-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-HOST-CONTROL-RUNTIME-002]
related_adrs: [ADR-017, ADR-020, ADR-022, ADR-023]
---

# SPEC-RADIO-003-MISSION-CONTROL: Multi-project Radio Hub Mission Control

## Overview

Provider v4 owner requests and transient views share the existing workflow
models. Registered provider kind, installation, tenant, application and owner
are checked together; shared route and authority decisions do not assume Slack.
Settings/New task native response context is adapter-owned, while signed target
selection, current authority, expiry and duplicate decisions remain Hub-owned.
Durable lifecycle results retain their real Hub job identity without fabricating
a Codex command.

WP-021 extends the installation-scoped Rust Radio Hub to route several
registered projects, environments, and Codex threads and to project their
trusted state into a mobile-first Slack App Home, project channels, and thread
conversations. It distinguishes ordinary thread operations in an existing
environment from optional remote environment lifecycle.

The Hub remains provider-facing and unprivileged. A separately provisioned
Runtime Controller alone observes or retained-stops exact environments
registered by local `spacesuit launch`, and restarts them only when they use
default-allow networking. Registered Fresh creation additionally uses the
owner-approved ordinary-user native worker and common launch through
IFC-HOST-CONTROL-RUNTIME-002 v3. No model gateway, transcript database, public
listener, SSH routing gateway, app-server patch, or interpreted runtime is
introduced.

## Public interfaces

The owner's 2026-09-05 client-parity direction reinforces the existing
provider seam. Shared Hub/Radio logic owns task state, attention, ordering,
page identity, routing, authorization, request resolution, lifecycle,
notifications and response retrieval. Adapters translate transport identity
and native controls into the same normalized intent, and render the same
bounded view/presentation data. Slack App Home/Block Kit is one realization;
future Discord or Matrix clients use their closest supported native surfaces.
Do not duplicate business rules or add a speculative adapter framework. New
normalized capabilities are versioned once at the shared boundary before any
adapter consumes them; missing native controls produce an explicit capability
limitation rather than a different workflow or broader authority.

- Provides owner-facing App Home, project/environment/thread cards, status,
  notification policy, textual controls, and fixed interactive controls through
  the provider adapter.
- Consumes `IFC-RADIO-PROVIDER-001` for provider ingress/presentation,
  `IFC-ENVIRONMENT-RADIO-SESSION-001` and
  `IFC-RADIO-AGENT-DRIVER-001` for exact environment/thread operations, and
  `IFC-HOST-CONTROL-RUNTIME-002` only for explicitly enabled lifecycle actions.

## Detailed behavior

### Create first, then send prompts (2026-09-06)

The owner clarified that Fresh prepares the environment before prompts are
submitted, and New task in a reused environment likewise prepares a blank
conversation first. Creation UI therefore contains no prompt field or hidden
prompt value. Opening/dismissing creates no work. Submission creates only the
selected environment/conversation; Ready starts no model turn. Use existing
ordinary ingress for the first later message. Do not create a placeholder
prompt, empty turn, new driver command or startup prompt spool.

New task selects one registered project, defaults to Fresh, and offers explicit
Reuse with "Shares files with existing tasks" and bounded access to the
selected environment's task list. Fresh selects an exact locally registered
host/template mapping revision. The default source choice means "Use
spacesuit.yaml at launch". Any last-reported configured ref is only an advisory
preview, not a frozen launch value. Allow an optional existing typed source override, particularly a
branch such as main, PR number, or another branch. Omission means the configured
ref in the current launch-time document, or the repository's advertised default
when that document omits one. Only the native worker reads that document at the
registered path; remote controls cannot supply a repository or runtime authority.
Registration retains the project/path/runtime mapping, not a filesystem object
identity or configuration snapshot. Reuse selects an exact currently ready environment/session
and performs no Runtime Controller request. Native selection must expose all
eligible choices under the existing 64-project, 256-environment and 4,096-task
bounds through bounded pages; a 100-option native limit cannot silently drop
targets. Display names are descriptive, never route authority.

Shared Hub logic owns authenticated selection, operation identity, progress,
root reservation and readiness. The provider adapter owns only native controls,
transport acknowledgement and presentation. A logical creation identity binds
the authenticated provider installation/application, owner, native submission
identity and fixed creation purpose. Its digest binds immutable selected
project, Fresh/Reuse mode, signed exact target/template authority and selected
typed source override or its absence.
Socket envelope identity is acknowledgement metadata, not operation identity.
Changed content under the same logical identity conflicts. Replayed admitted
operations return their committed disposition before expiry or current-route
checks could create another operation; pending work may advance only on its
original authorized target under current exact readiness/registration checks.

Persist creation metadata before acknowledging its mutating native submission;
the existing live-I/O worker then posts one task root and advances the operation.
Use the existing Hub state owner and lifecycle storage machinery, with no
content store or separate dispatcher. At most 256 outstanding creation and
lifecycle records combined are allowed. Bound one creation record to 8 KiB,
including its at-most-4-KiB Controller request and at-most-2-KiB receipt, within
the current 4 MiB Hub-state limit. It contains only stable operation/owner/
project/provider identities, immutable selection digest/authority, original
admission time, exact Controller correlation where applicable, typed progress,
and confirmed root/attachment identity. It contains no prompt, catalog copy,
credential, path, replacement repository or runtime override. Refuse capacity overflow before accepting
another creation and never evict outstanding work to fit it.

After the real provider root is returned, durably record and reuse it and its
exact attachment reservation. A crash after a successful post but before that
commit retains the existing at-least-once duplicate-root uncertainty; the
mapping does not establish exactly-once provider publication. Do not treat
an event receipt alone as evidence of a finished reservation. At settled
handoff, retain the existing bounded event receipt for duplicate detection;
ordinary attachment/thread/lifecycle records retain the resulting destination
and environment. Do not create a parallel task history or identity store.

For Fresh, submit the exact registered creation to the optional Controller,
which reserves capacity and allocates one stable environment. The native worker
reads current `spacesuit.yaml` at each actual launch or relaunch, including a
retry that launches again, and uses the
existing configured-source/typed-ref selection and common clone flow;
the existing resolved workspace record identifies its exact source commit.
Running sessions keep their applied configuration. Refresh, reconnect and
registration recovery do not apply file edits or relaunch a running session.
The clone uses that specified source. Later Git/GitHub workflows inside the
workspace manage branches and PRs. Show Starting and meaningful
reported stages without percentages. Controller launch completion alone is not
Radio Ready: the Hub must independently verify the matching project/environment,
current generations, plan, restricted session, accepted app-server compatibility
and committed registration. Then use the existing provider attachment reservation
and show Ready for the first message. A Starting root must not enter default
environment selection or route an early message elsewhere. Early input receives
not-ready guidance and is never silently buffered for future execution.

Readiness has one immutable provider-time input boundary. The owner's
2026-09-08 amendment posts one Ready reply in the creation's conversation,
with an exact deterministic native marker and client-message identity bound
to its creation and root. Before posting, verify the current authenticated
session and an unused reservation, and durably record the attempted reply.
Confirm the exact bot/app/root/marker and the reply's own message timestamp
from its authenticated post receipt or one bounded read of up to 100 replies.
The timestamp must follow root creation; an edit timestamp is not an input
boundary. Missing, malformed, crossed or duplicate matching messages cannot
establish Ready. Atomically retain the confirmed timestamp on the existing
attachment and confirm the creation before ordinary admission. The root may
then be updated to Ready through its existing progress delivery.
This adds only a typed ready-delivery disposition on the existing creation
record and an immutable optional input-after timestamp on the existing
attachment, each bounded to 64 serialized bytes, within the existing total
state bound. Reserve their required capacity before the Ready reply. There is
no prompt buffer, new store, process or driver operation.

Before a confirmed boundary, open the reserved service only to authenticate
and validate compatibility; do not recover provider history, ingest work or
acquire attachments. Once confirmed, normal history retains its actual root
or message watermark and separately excludes timestamps at or before the
immutable boundary before normalization. Apply that same boundary to delayed
live messages before classification or acquisition. Later valid reordered
messages remain eligible; the moving history watermark is not this cutoff.
Keep the boundary when the first real thread is attached and after creation
settlement or Hub restart.

An ambiguous Ready reply permits exact bounded readback only. Absence is not
proof that an attempted post cannot finish later; do not repost it. Only a
typed definitive provider rejection can permit another reply attempt.
Until the timestamp is durably known, input may already be post-Ready: leave
it unacknowledged under existing provider retry instead of falsely rejecting
it or keeping a local prompt buffer. Freeze conflicting root updates,
including Cancel/unavailable progress, until that publication is reconciled. A cancel
request closes admission immediately and remains visibly pending/uncertain in
Home; retain the unused reservation until publication reconciliation permits
the boundary commit and exact cancellation cleanup. A retained Ready state
alone is never fresh session evidence. On upgrade, retain confirmed boundaries
unchanged. A persisted attempt from the previous root-edit protocol remains
distinct from an attempted reply. First read back its exact bot/app/root marker
and editing bot to prove the old edit completed, without using its coarse edit
timestamp as a cutoff. Persist that resolution before permitting a fresh-session
Ready reply or pending cancellation cleanup. An unresolved old edit is never
silently reinterpreted as an attempted reply or discarded.

Retry/cancel target the same creation and environment under current owner
authority. Retry first reconciles exact recorded resources and never allocates
another environment to conceal partial state. Cancellation prevents further
startup at supported safe points and starts no model turn. A dispatched or
partially realized launch cannot be called absent or safely cancelled until
the native/Controller reconciliation proves its state; retain explicit partial
or uncertain progress and an exact recovery action. Cancellation grants no
purge. Once the environment is Ready, existing task interrupt/retained Stop
and separately confirmed Delete environment semantics apply.

### Existing task and lifecycle behavior

The owner-directed 2026-09-04 Remote amendment uses the existing app-server's
persistent `remoteControl/enable` and `remoteControl/pairing/start` APIs.
The first interactive `spacesuit launch` offers pairing after readiness;
declining does not enable Remote. Noninteractive launch never prompts.
`spacesuit launch --pair` requests pairing explicitly; `spacesuit remote pair`
operates later against an existing project/session. Ordinary startup
restores Codex-owned enrollment rather than creating a second server or store.
Slack `@Spacesuit /remote pair` checks the configured project principal and
exact attachment owner, then returns the code and upstream expiry only through
a requester-only ephemeral reply. Codes never enter prompts, ordinary channel
messages, durable Hub state/outbox, logs, or diagnostics. History reconciliation
skips this control and duplicate live delivery is suppressed. Bounded Remote
I/O must not block Slack reception or private Hub administration. Code expiry,
authentication failure, API absence, denied network access, and private reply
failure are visible failures; none triggers a public reply containing a code.
The feature adds no cross-client lock and relies on upstream turn arbitration.
Default ChatGPT strong-mode routes already admit the relay and refresh origins.
When a custom model does not admit the relay origin, the owner declares its
exact HTTPS/WSS destination through existing network egress configuration
before launch. Pairing never widens a running network policy or opens public
ingress. Later native commands borrow the existing admission rather than
starting, restarting, or silently changing its controller.

1. Local registration maps one immutable provider installation/channel ID to
   one project ID, accepted plan, eligible running environments, an optional
   explicit default environment, owner ACL, and notification policy. Provider
   names or content cannot create, select, or broaden a project registration.
2. The Hub maintains an installation routing table from provider channel/root/
   thread identities to one project/environment/Codex-thread attachment. Each
   per-thread core retains its own fenced Radio writer, queues, pending requests,
   staging, outbox, and reconciliation state. One project's failure or content
   cannot select another route.
3. A normal owner root message starts one Codex thread in the project's default
   ready environment when unambiguous; otherwise a fixed environment chooser
   is shown. Replies resume that exact thread. New, Fork, Resume, Archive, and
   Delete map to the corresponding documented app-server operation and do not
   require the Runtime Controller. If no route is ready, show exact
   unavailability and schedule no environment-session/app-server operation or
   Controller capability probe/mutation.
4. Several threads in one environment are labeled as sharing one mutable
   workspace and Codex store. Mission Control does not present them as isolated
   parallel writers. An isolated parallel agent uses an environment created by
   local `spacesuit launch` or registered Fresh through that same launch flow,
   with its own workspace, Codex volume, credentials,
   network, generation, and SSH endpoint.
5. Mission Control exposes New task with Fresh as the default and explicit
   Reuse, following the creation-before-prompt behavior below. Retained stop
   appears only when the Hub has a current authenticated
   Controller capability and the exact selected environment has a current
   local-launch registration. Restart additionally appears only when that exact
   capability declares `restartSupported=true`; the v1 Controller reports this
   only for eligible default-allow environments. Default-deny restart remains
   local until deferred WP-023. The
   Hub sends only the closed Controller
   request. A missing, stale, or disabled capability fails before runtime
   mutation and never falls back to a shared environment.
   Accepting remote retained Stop durably marks the exact route unavailable
   and starts only the bounded drain specified below. The Hub automatically
   interrupts its exact active targets, drains authoritative settlement and
   required presentations, and proves every route worker/service quiescent
   before sending the Controller request. Sending an interrupt is not evidence
   of quiescence; unconfirmed settlement is visibly pending or failed.
   A successful local relaunch exact-registers the current
   realization and revalidates session/app-server/generation readiness before
   controls or agent work return.
6. Reconcile Hub routes with documented `project/list`, `thread/list`,
   `thread/read`, `thread/status/changed`, `turn/started`,
   `turn/plan/updated`, pending server requests, and `turn/completed` data.
   Provider history is only a projection. Unknown or uncertain state is shown
   as stale or interrupted and is never reconstructed by replaying a turn.
7. App Home opens to Your work with Needs you selected and explicit All work
   and Projects navigation. An active task means one Codex thread and its exact
   provider conversation. Before its first prompt, a blank destination is an
   existing provider attachment reservation and is displayed as Ready for a
   first message, never as an invented Codex thread/history. Creation progress
   uses bounded existing Hub lifecycle storage and adds no task registry.
   Needs you includes current pending
   questions/approvals, failed work, and unavailable work regardless of project
   notification policy. Read pending requests from the existing per-thread
   Radio core; they override an active-turn Working label. All work orders
   attention tasks first, active tasks next, then other tasks, using descending
   authoritative activity time and immutable project/thread IDs as tie breakers.
   Bounded signed pagination preserves the full ordering key and rejects a
   stale anchor or changed ordering instead of skipping or retargeting work.
   Projects leads to existing project/environment detail. Compact task rows
   show objective/title, project/environment, state, a relevant bounded update,
   and activity age; raw IDs and operational inventories belong in detail.
   Completed turns read Reply ready unless an independent authoritative goal
   event proves Goal complete. A direct Open task link reaches the exact
   native provider conversation; resolve only the bounded visible authorized
   targets on a requested view and perform no background permalink polling.
   A missing link has a truthful detail/recovery action. Task detail keeps
   exact status, model/effort, Stop current turn, and infrequent controls.
   Pagination, selects, and modals stay within provider limits. Every action
   carries a signed opaque correlation to its exact immutable target and
   applicable current authority. Task/environment actions include generation,
   capability revision and Radio writer fence; project notification controls
   use the project-only authority and revision defined below.
8. The Status action invokes the documented Codex status operation for the
   selected thread/environment. Hub transport, provider, session, Controller,
   and enforcement health appear in separately labeled operational detail and
   never replace Codex status.
9. Model and effort controls refresh the live `model/list` result from the exact
   app-server, preserve server ordering, and apply a validated selection only
   to the documented subsequent-turn setting. Stale or unknown selections fail
   visibly.
10. A build/update contract extracts the complete built-in command enum,
    aliases, inline-argument, and availability facts from the pinned Codex
    source and compares it with a reviewed disposition table. Every supported
    slash command has an explicit native operation or documented client-only
    result. Catalog drift blocks compatibility; commands are not blindly
    forwarded.
11. The Hub requests concise objective/progress/blocker/outcome/next-step
    summaries through bounded developer instructions and consumes only
    documented app-server output/events. Controller/app-server facts determine
    state. Descriptive content is escaped, bounded, and optional; hidden
    reasoning is neither requested nor reconstructed.
12. Every authoritative state change schedules an App Home refresh. Only a
    policy-selected question, approval, failure, waiting decision, or completion
    event creates a notification-eligible presentation. Policy is independently
    configurable per project. Existing durable provider delivery, deduplication,
    coalescing, and retry rules apply. Routine progress updates the existing
    bounded driver task snapshot and coalesced Home view; the Radio controller
    validates and accepts its exact current event without staging a new
    conversation presentation. Do not buffer progress text for later thread
    posts. Preserve terminal answers and actionable/owner-requested output,
    along with active-turn controls. Previously durable progress envelopes keep
    their original delivery identity, expiry and retry behavior. No new status
    card, text cache, store or public interface is introduced.
13. On Hub restart, immutable project routes and app-server state rebuild the
    projection. On environment compute replacement, the same retained workspace
    and Codex volumes plus advanced environment generation allow the exact
    thread to resume. Ambiguous or missing state remains explicitly degraded
   with no cross-project fallback.
14. Official CLI, Desktop, Remote, and provider control may read, resume, and
    use the same authoritative Codex thread without a Spacesuit-required prior
    disconnect or client-ownership lock. A new connection is not blocked by an
    attached client, active turn, or pending request. The app-server may retain
    several subscriptions or cleanly replace an existing connection; every
    remaining or later reconnected surface continues the exact same thread.
    The app-server remains authoritative for one active turn and the first
    accepted response to each pending request. A `serverRequest/resolved` event
    invalidates every remaining Radio interaction for it. Radio-local writer fencing still
    protects Hub commands, events, and interactions, but Spacesuit neither
    enumerates nor evicts official clients and cannot exclude them or prevent a
    later reconnect. No surface creates a mirrored Spacesuit transcript.
15. Full local environment removal, unlike retained stop, cascades after exact
    runtime cleanup through its Controller registration, Hub route/thread/
    attachment/outbox/lifecycle records and bounded per-route artifacts, and
    Hub-owned SSH identity. Each stage is idempotent and fenced by current
    recorded generations. Route absence still removes a matching retained
    Controller inventory. Project/provider registrations, notification policy,
    unrelated routes, Hub/Controller workloads, and existing stores remain.

### Live task Settings

This bounded T004 increment implements the existing model/effort behavior and
signed selection authority. It adds private projection and per-thread admission
metadata within the existing Hub, Radio core and driver. The accepted provider
v4 contract remains unchanged; this intermediate implementation does not qualify
aggregate provider conformance. Existing resolved model/effort arguments and
retained ingress compatibility shapes are internal implementation data, not a
claim that those shapes satisfy the v4 provider boundary.

- Task detail opens native Settings for the exact attached thread. Show its
  Loading view before the bounded fresh read, then show authoritatively
  confirmed model and effort and the live `model/list` catalog. Preserve server
  ordering, visible model eligibility and each model's
  supported effort order. Explicitly absent effort is not set; missing or
  unverifiable current values are unavailable. Never substitute a catalog
  default or remembered value for the current setting. If the current model
  cannot establish an eligible effort list, show effort selection unavailable.
  Page at most 100 models at a time within the existing 1,000-model driver bound.
  Open, page navigation and a confirmed or externally observed setting change
  use the fresh ordered vector returned by the driver read, not key order from
  its cached lookup map. Pending refresh needs only actual current values and
  the existing job disposition. Compare semantic view state excluding random
  token bytes before updating, so new correlations alone cannot cause repeated
  view updates.
- Model and effort selections apply independently through the existing typed
  operations to subsequent turns. Explain this in the view and provide Close;
  each selector sends its native block action immediately, with no extra
  confirmation, Submit or combined Save. Opening or closing the view starts no
  turn, changes no setting and consumes no selection. Show a submitted change
  as pending until the existing documented setting update and matching
  `thread/settings/updated` confirmation establish its outcome. After model
  confirmation, refresh both current values and rebuild effort options: the
  existing driver operation may also change effort. A receipt or closed view
  is not setting-update success. Native Settings success refreshes the modal or
  current view after durable terminal settlement and creates no routine chat
  Status or fabricated delivery receipt. Preserve existing durable Attention/
  failure output for a real mutation failure. Read-only opening, paging or
  catalog-refresh failure before admission shows unavailable and creates no
  mutation job. After admission, existing pending/failure rules preserve the
  original job. Legacy ListModels output renders its complete ordered catalog
  as inert current chunked text with an instruction to open Home Settings;
  replace raw native selectors without adding outbox context. Existing typed
  model/effort text operations retain their behavior; this increment does not
  qualify unfinished textual grammar or provider v4 conformance.
- Shared logic authenticates the actual provider installation/application and
  registered owner, resolves the signed launcher to its exact provider
  conversation/attachment and project, and requires Radio enabled and the
  current attached thread's route ready. Validate environment and app-server
  identity/generations, session, thread/generation, plan, writer fence and
  current provider/driver capability. Check applicable authority at opening,
  submission and dispatch. Existing thread-setting operation eligibility
  applies without requiring an active turn; no Runtime Controller capability
  or lifecycle call is required. Unavailable routes expose a truthful result
  before downstream work and never select another target.
- The adapter carries only the actual Hub-authored opaque selection from the
  native interaction to shared authorization. Bind a distinct Settings purpose,
  closed model-or-effort action, selected live option, applicable exact authority,
  current Settings revision and existing expiry. Resolve finite choices from current
  authorized catalog data. Provider field names, raw option IDs, labels,
  model output and caller-supplied routing confer no authority. Reject stale,
  forged, expired, unsupported and cross-purpose selections without converting
  them into prompts or textual commands.
- Retain at most one private transient Settings view target on each existing
  Hub route service: native view ID (at most 256 ASCII characters), view hash
  (1..256 UTF-8 bytes, no control characters), original authenticated 83-ASCII-
  character route token and its original expiry, page index `u8` in 0..9, one
  existing `Digest` (71 ASCII characters), and optional existing job ID (at
  most 256 ASCII characters). These bounded fields total at most 931 retained
  bytes, excluding struct/allocation overhead. Retain no catalog, raw view JSON,
  trigger, persistent native view identity or separate view registry. Drop the
  target on close, replacement by reopening, authority/route/fence change,
  original expiry, restart or inaccessible view. Closing never cancels its job.
  Every rendered selection remains bounded by the original authenticated
  launcher's expiry, including refresh and pagination; do not automatically
  renew it. Fresh opening requires a new currently authenticated launcher.
- Persist one private checked `u64` Settings revision and at most one pending
  Settings authorization stamp, at most 1 KiB serialized, in each existing Radio
  core snapshot. The stamp contains only its existing stable job ID (at most
  256 ASCII characters), consumed revision, original signed opaque token
  (at most 150 ASCII
  characters), and one existing SHA-256 `Digest` (`sha256:` plus 64 hex digits,
  71 ASCII characters) of an unambiguous,
  domain-separated encoding of exact current core/driver route authority,
  thread generation, provider/driver capability revision and selected action/
  value. Core and driver bindings provide the existing immutable identities,
  including session identity and connection generation. Keep digest inputs
  transient; store no copied
  identity tuple, catalog, setting values or separate token registry. Existing
  ingress carries the resolved operation arguments. Native labels, tokens,
  selects and view blocks retain their independent provider bounds.
- Serialize logical-event deduplication and admission through the existing
  per-route state owner. After authenticating provider/owner provenance, the
  same logical key/digest returns the original stable job before re-evaluating
  selection expiry, revision or catalog; this does not authorize dispatch
  again. Changed content remains a hard conflict. For a fresh valid selection
  at revision R, checked-increment to R+1 and atomically commit that revision,
  the authorized job and its stamp
  with consumed revision R in the existing durable state before acknowledgement
  or dispatch. Admit no native selection while any prior native or textual
  model/effort job remains unsettled. A new event reusing the token is stale.
  While the stamp's job is outstanding, reject competing model/effort submissions
  with pending/refresh guidance, including existing textual forms. Opening,
  closing and rejection advance nothing. The counter tracks native token
  consumption only; ordinary
  textual operations and observed official-client updates do not advance it.
  An admitted current no-op consumes its token and reports the confirmed
  unchanged setting rather than a change.
- Before a pending Settings job dispatches, require its exact stamp/job
  association, core revision R+1, original unexpired token and a matching
  authority/action digest in the existing command dispatch path. The retained
  token was authenticated at admission; a bounded decoder checks its original
  expiry without renewing it. Preserve current Hub route eligibility and core/
  driver binding checks. The existing model/effort driver operation refreshes
  its live catalog and validates the selected option before mutation. Do not
  add a separate dispatcher or periodic catalog reads for pending authority.
  These independent operations do not freeze the whole catalog or all prior
  setting values: effort must be supported by the thread's current model.
  Authority drift, expiry or an unavailable selected option fails this job
  without rebasing its target or choice. After
  dispatch, preserve existing command identity, confirmation and uncertain
  outcome rules; do not replay an uncertain update. Clear the stamp only in
  the job's durable terminal settlement, retaining its job and logical-event
  deduplication identities and the advanced revision.
- A confirmed failed state write leaves committed authority unchanged. An
  uncertain write, acknowledgement or readback remains visibly uncertain until
  fresh committed-state recovery establishes the original job's disposition.
  Never dispatch a dirty candidate, restore an old revision or replay the
  selection merely because a reply was lost. Restart restores revision and
  pending stamp together and revalidates an undispatched job before I/O.
  Default missing legacy revision/stamp fields to zero/absent without changing
  existing job, deduplication, route or delivery state. Revision exhaustion
  fails closed before partial admission and never wraps or resets. Existing
  strict older binaries cannot read the amended private snapshot; do not claim
  in-place downgrade support or reset retained authority to enable it.

### Remote retained Stop drain

The bounded 2026-09-06 amendment implements the owner's explicit Stop choice
through the existing pending `HubLifecycleJob`, per-attachment Radio jobs and
native `interrupt-turn` command. It adds no public interface, stored field,
schema, store, process or Controller authority. Generic route unavailability,
Restart, local stop and recovery are not automatic interrupt authorization.

- Admit only the current registered owner's exact remote Stop or separately
  confirmed v3 Delete against the
  existing provider/project, route, environment and app-server generations,
  plan and Controller capability. Preserve that lifecycle identity throughout
  drain and recovery. Fence the route unavailable before any automatic
  interrupt, and revalidate current authority before each mutation. An
  unavailable route can admit a fresh authorized Stop after a terminal failed
  Stop without reopening ordinary work.
- For each existing exact attachment, freeze the first authoritative current
  active-turn target observed after Stop admission. Use that attachment and
  lifecycle-job identity to admit at most one existing durable Interrupt Radio
  job. Freeze its existing `TargetedControl` fields: optional Radio job ID,
  turn reference/generation, app-server process generation and Radio writer
  fence. Compare those fields with the current active turn before dispatch;
  also validate the exact current core/driver route, session, environment,
  app-server, thread, plan and generations, and the Hub's admitted lifecycle
  profile/environment authority. Persist command identity and dispatch
  disposition before upstream I/O. No later turn can replace that target.
  If the thread is already authoritatively idle, no interrupt is needed.
- Recover the same durable command and target after a Hub or session
  reconnect. Keep generic ingress reconciliation out of this Stop recovery
  path. Before recreating a Radio job, inspect any exact retained orphan
  ingress and apply its original scope, digest and existing admission/expiry
  bounds; an expired or mismatched record fails the attempt and cannot be
  discarded to admit a fresh automatic interrupt. A command recorded
  Dispatched with an uncertain outcome is never
  automatically replayed, reset to Authorized, or replaced by another
  automatic interrupt within that Stop. Existing jobs do not persist the
  original full driver connection binding; recovery must not reconstruct
  interrupt authority by substituting the new connection's binding.
  Reconciliation may still establish authoritative settlement without an
  interrupt acknowledgement. A rejected
  or unconfirmed attempt may close through the existing durable lifecycle
  failure path; preserve the unavailable route and expose the failure so a
  fresh owner Stop can admit a new attempt.
- While this Stop is pending, use only the private exact-route recovery/drain
  path: reconcile current thread state, poll authoritative events, dispatch
  this Stop's interrupt and process terminal effects and the existing outbox.
  Hold ordinary queued jobs, other Authorized controls and attachment-pending
  jobs unchanged; do not start a new or queued turn, dispatch another held
  control, poll provider history/ingress through the route service, or perform
  attachment acquisition. The installation provider connection and unrelated
  routes continue under their existing rules. Before any held targeted
  control later dispatches, compare all its persisted `TargetedControl` fields
  with the current active target and validate exact current core/driver
  route, session, app-server, thread, generation, plan and writer-fence
  authority. These are existing per-command target and current route facts,
  not a new historical per-job session/connection/plan snapshot. Stale work
  fails before I/O and is never rebound to a new turn.
- Before compute mutation, successfully read each exact current upstream
  thread and require strict native Idle with no `inProgress` turn. Synchronize
  the current attachment/route and core, drain authoritative events and
  pending-request resolution, and process terminal result/presentation effects
  through the existing durable outbox boundary. Require the core's active
  turn, pending requests and dispatched/running/cancel-requested work to be
  settled, then acknowledge the live worker boundary and drop the drained
  route services. Held queued, Authorized and attachment-pending jobs are not
  active work. Provider delivery retains its existing policy, ordering,
  acknowledgement and retry rules; durable delivery-pending is not claimed as
  delivered.
- Cached core emptiness, a Mission Control Idle projection, native NotLoaded,
  service absence, a locally synthesized terminal event, an interrupt send or
  its acknowledgement alone cannot establish quiescence. Missing core or
  connection, failed exact read, changed generation/fence, pending native
  request or a later observed active turn invalidates the proof. Do not infer
  upstream settlement by clearing local state. A successful interrupt whose
  settlement is not yet authoritative remains visibly pending under existing
  bounds, without a new settlement timer or automatic retry. No Controller
  mutation occurs while the required proof remains absent.
- Project/environment detail derives `Stop pending` transiently from the
  exact pending Stop lifecycle job. Hide Stop and Restart while it is pending,
  and reject duplicate or conflicting admission even from an older control.
  After terminal failure, show the failure and a fresh Stop when current
  authority permits it. After the lifecycle finishes or fails, suspend its
  drain and all idle downstream work; readiness still requires exact local
  relaunch/revalidation. Neither this display nor a Controller lease supplies
  local stop authority or exclusion of official clients.

### Current descriptive notification context

The bounded 2026-09-06 context amendment implements the existing exact-project,
agent and reason notification requirement through private render inputs. It
does not add a public interface, event-time label snapshot or durable record.

- Immediately before every provider delivery batch, including normal,
  environment-drain/Stop, recovery and attachment-acquisition paths, refresh or
  clear the existing route's private descriptive context. Use only the exact
  current registered project and provider attachment joined to the current
  core/driver target, session, app-server, Codex thread, plan, generations and
  writer fence. No similar-name, prior-route or cross-target fallback is valid.
  Reuse current in-memory facts without new provider/history/downstream reads.
- Display the current registered project name and native task objective, or
  its available title when objective is absent. These are optional descriptive
  labels, not authority or claims about labels at the original event time.
  Missing labels are explicitly unavailable; never invent a title or replace
  it with an opaque ID. Derive the reason from the original outbound
  presentation, not from current task status that may have changed during
  retry. Labels cannot select a target, classify an event or author a control.
- Bound project and task labels to 80 and 96 Unicode scalar values respectively,
  including an ellipsis when truncated. The complete context, including fixed
  labels, reason and separators, is at most 240 Unicode scalar values before
  escaping and 1,000 after Slack escaping. Retain at most one private context
  field per existing provider route: its exact provider conversation and two
  boxed label strings. The five conversation IDs use their existing 256-byte
  bounds; labels retain at most 704 UTF-8 bytes together. Cap payload plus
  struct storage at 3 KiB per route and 24 MiB across the existing 8,192-route
  bound, excluding allocator overhead. Clear or replace the field before each
  batch and release it at route teardown; earlier release is permitted. Build
  the event reason and escaped context transiently. Never retain a full binding
  clone, request/response bodies or an additional context map. At presentation,
  require the complete provider conversation to match the outbound envelope.
- First render the source presentation under SPEC-RADIO-002-SLACK, including
  its ordinary formatted-reply rules. Context decoration preserves that
  renderer's chunk partition and deterministic message IDs. The formatted-reply
  upgrade preserves durable identities and uses a distinct provider-part ID
  domain for changed rendering as specified there. Add inert context only to the first
  already-rendered request, preserving the authorized owner mention exactly
  once at the beginning and every existing control/correlation value. When
  that request already has blocks, also add bounded plain-text context within
  native block limits; never introduce context-only blocks to a plain-text
  reply. For ordinary formatted final replies with files, context belongs to
  the first body message and file completion adds no duplicate initial comment.
  Other file-result presentations retain their existing comment behavior.
- Include context only when the actual escaped first-request text, owner
  mention and context fit Slack's 40,000-character bound. If optional context
  cannot be represented within a native text/block bound, preserve the original
  delivery without truncating, repartitioning or rejecting its source. Record
  that contextual-preview case as unavailable or failed qualification, never
  as full contextual-preview success. This does not waive the remaining full
  context or native-surface acceptance required by the owner.
- Preserve the original serialized pending envelope, content digest, delivery
  and presentation identities, expiry, chunk partition, retry ordering,
  notification policy/metadata and action payloads. A label refresh can change
  only this optional current description; it cannot rewrite durable source
  content, discard pending work, reopen a route or change Stop settlement.

### Project notification preference controls

The bounded 2026-09-06 amendment exposes the existing project notification
policy in project detail through fixed native controls. Shared Hub code owns
the closed selection, authorization, revision check and state transition;
Slack normalizes native identity and renders the current value and controls.
This uses the existing private Hub administration/state path and adds no
public provider action, interface version, project-route wire field, store,
service, token registry or per-project revision map.

- Offer exactly Off (`off`), Needs attention (`needs-attention`), and Attention
  and completion (`needs-attention-and-completion`); preserve the existing
  default of Attention and completion. Keep the current saved value visible.
  Selection changes notification eligibility only. It never changes event
  classification, the Needs you filter, or pending-request authority.
- With Radio enabled for the current installation, render and admit this
  project preference even when the project has no environment or task, its
  environments are unavailable, or the Runtime
  Controller is disabled or unhealthy. Authenticate the native Home surface
  and actual registered owner, then resolve the exact current provider
  registration, provider kind, installation/workspace/application, project and
  registered channel/conversation with its owner ACL. No environment readiness,
  app-server, thread/turn, session, Controller capability or Radio writer lease
  is an authority input for this project-only operation. The preference render
  or save operation schedules no downstream environment-session, app-server or
  Controller call. Independently requested lifecycle detail retains its
  existing behavior and is never a prerequisite for the preference.
- Use the existing Hub signed opaque correlation mechanism with a distinct
  project-notification purpose. Bind the exact current identities above, the
  current notification-control revision, the selected closed policy value,
  and the existing expiry. Native field names, display names, free-form text,
  model content and caller-supplied routing confer no authority. Check provider
  identity, owner ACL, purpose, expiry, signature, current registration,
  revision and policy before mutation. If a separate launcher/form is used,
  validate at opening and again on selection/submission. Do not reinterpret a
  rejected action as a prompt or another control.
- Persist one private `HubState.notification_control_revision: u64`, serialized
  as `notificationControlRevision` in the existing Hub state. Initialize it to
  zero for new state and default a missing field to zero when reading existing
  state. Preserve the existing state version; this is a private additive
  read-compatibility change, not a public schema. A prior binary that rejects
  unknown fields cannot read the amended state; rollback to that binary
  requires deliberate local re-registration and does not preserve old control
  validity. Normal restart restores the persisted revision and never resets it.
- Advance this single counter with checked addition for every actual project
  policy change, successful new project/channel registration and successful
  project detachment, including changes through local administration. An
  unchanged policy, duplicate registration/detachment, rejected operation or
  failed commit advances nothing. Check revision capacity before mutating
  either registration or policy; exhaustion fails closed without wrapping,
  resetting or partially applying the operation. Because the counter is
  global, a successful change can stale another project's open preference
  control; refreshing it is sufficient and its saved policy remains unchanged.
  A-to-B-to-A policy changes and same-ID detach/re-registration therefore
  cannot revive old controls.
- Serialize authority/revision checking and the candidate state change through
  the existing Hub state owner's whole-state compare-and-swap path. Reject a
  state conflict and refresh current state without replaying the old selection.
  Commit the selected policy or registration change and advanced counter
  atomically in the existing durable state before
  publishing the new state or reporting semantic success. A confirmed failed
  commit preserves prior committed state and reports an unsaved result. If
  commit, reply or readback is uncertain, report that uncertainty and refresh
  from a fresh committed-state read before showing a saved value; do not claim
  failure or replay the selection solely because its reply was lost. Provider
  transport acknowledgement may precede storage and is never policy-save
  success; a saved confirmation/current-policy label must reflect the committed
  value. A valid current unchanged selection is a no-op; a duplicate of a
  successful change
  is stale and cannot increment or mutate again. Stale controls never rebase
  the selection; when the original target cannot be authenticated from the
  opaque token, show current Projects with explicit project selection/refresh.
  Detached targets remain unavailable. Do not add retained token targets or
  another registry to recover a stale opaque selection.
- Apply the committed policy to the existing live route delivery state and
  refresh Mission Control without rebuilding route services, reconnecting the
  app-server, changing writer fences, dropping transient pending displays,
  interrupting a turn or replaying work. Existing provider delivery ordering,
  retry and pending-event rules remain in force. This increment does not
  change progress publication or expand authoritative-event delivery behavior.

### Direct Home pending-request controls

The bounded Home Answer/Review amendment reuses existing driver server-request
events, Radio pending-request authority, normalized
`request-user-input-response` and `inner-approval-response` actions, and native
question/approval presentation. It adds only a private shared projection and
provider-specific launch/render handling; no public interface or schema changes.

- Keep already-normalized question fields/options or approval display text
  transiently with the existing driver pending-request entry. Join that
  content to the existing Radio core correlation by the exact request kind,
  request identity and target; display content never establishes eligibility.
  A private shared Home descriptor carries bounded inert display content and
  exact opaque request selection to the adapter. Do not add durable request
  copies for Home or put request bodies in route metadata, logs, diagnostics or
  evidence, and do not retain delivered outbox content for Home. Existing
  per-value, question, option, provider-view and frame limits still apply.
- Retain at most eight complete pending-request displays and 256 KiB
  (262,144 bytes) of charged display allocation per native driver, with a
  combined 16 MiB (16,777,216 bytes) ceiling across the Hub's driver instances.
  Charge the UTF-8 byte lengths of all retained approval/question strings,
  question identifiers and options, plus allocated question/option vector
  storage (capacity multiplied by entry size). Check all three limits before
  retaining a display. Attach content lazily to the existing pending entry;
  shared immutable bodies and byte leases may keep projection clones from
  allocating duplicate retained bodies or releasing their charge prematurely.
  A small shared in-process counter enforces the Hub ceiling without a global
  content registry, new store, service, public interface or runtime setting.
- When any limit would be exceeded, refuse only the new display copy. Preserve
  the original pending-request metadata, digest, target, response eligibility
  and emitted event unchanged, and expose display unavailable with exact Open
  task/detail recovery. Never evict an existing display, truncate content to
  fit, fail or discard the request, or replay/refill a request solely to obtain
  display content. Release charged allocation when its final retained body
  reference is dropped. Provider delivery and outbox retention are unchanged.
- With one eligible request, Answer opens its existing native question form,
  including actual available question text and options. Review opens an inert
  view of the available normalized approval text with explicit Approve/Deny
  controls using the existing accepted response semantics. The current
  normalized approval text may be the reason or the command; label it as
  supplied request text, not a complete command/diff or wider authority preview.
  Opening or dismissing either view sends no upstream response and does not
  consume the underlying pending request.
- With several pending requests, Home offers Review requests to open task
  detail with bounded per-request Answer/Review buttons that distinguish kind
  and available inert text. Keep the existing Home row/block budget and full
  signed opaque button correlations; do not shorten request tokens into a new
  registry or force them into smaller select-option values. Never pick the
  first, newest or similarly named request implicitly. All resulting views
  remain bound to the chosen immutable request and task.
- For a Home launcher, authenticate the provider installation/application and
  actual owner on the native Home surface. Resolve the signed opaque selection
  into its registered channel/conversation/provider attachment and apply shared
  current authority checks; Home's lack of a message-thread envelope does not
  permit caller-supplied routing or bypass attachment authorization. Check
  exact project, environment generation, session/app-server, Codex thread,
  turn, request kind/identity, plan, Radio writer fence, provider capability,
  Radio interaction expiry and pending disposition before opening. Repeat these
  checks on modal submission before admitting the existing normalized response
  action for driver dispatch.
- Native pending requests and Radio interaction correlations have separate
  lifetimes. Home rendering, modal handling and display reconstruction join
  only current core authority; they never extend or reissue an existing
  correlation. A modal uses the current exact request correlation and its
  expiry. Preserve existing upstream pending-request replay, duplicate
  suppression, recovery and correlation-issuance rules. Baseline-authorized
  replay may issue a fresh correlation for a still-pending native request;
  that is not renewal of an old token, and old expired tokens remain invalid.
  Reject forged, expired, resolved, wrong-kind, cross-target and stale controls
  before dispatch, without reinterpreting them as prompts or answering another
  request. Validate question identifiers/options and approval decisions using
  existing normalized response rules; existing rejection of inner approvals
  that widen outer authority remains unchanged.
- Preserve app-server first-response-wins arbitration. An official-client
  answer or authoritative `serverRequest/resolved` invalidates all remaining
  Home, modal and message controls for the same request. Turn settlement,
  request removal, generation change or route invalidation also removes the
  associated transient display eligibility. Concurrent responses are reported
  according to the upstream result and never claimed accepted from a modal
  close or provider receipt alone.
- Each retained display expires no later than 24 hours from its own initial
  in-memory admission. Home reads, modal opens, descriptor clones and duplicate
  in-memory request events do not reset that deadline. Display expiry removes
  the display only, never pending-request metadata or native request authority.
  Existing request removal, turn cleanup and route/driver teardown also clear
  retained content. Existing supported request replay during recovery may
  admit display content under the same bounds, joined only to current core
  authority; do not change the baseline replay/correlation behavior or
  initiate replay/refill to populate the display. If replay cannot establish
  current content, or content is absent, display-expired or over bound, retain
  truthful attention and show content unavailable with exact Open task/detail
  recovery. Do not reconstruct it from provider history, an old summary, a
  delivered outbox entry or a new store.
- Keep payload text inert in fixed Hub-authored templates. Question text,
  approval reasons, commands, options and display names cannot select routing,
  author controls or confer authority. Shared logic owns request selection and
  eligibility; Slack only normalizes Home/modal identity and renders native
  controls. Other providers retain the same workflow through qualified native
  surfaces or an explicit capability limitation.

## Data contracts

- `ProjectRoute`: project, accepted plan, provider channel, owner ACL,
  notification policy, eligible/default environments, and revision.
- `EnvironmentRoute`: runtime, environment, generation, app-server, session,
  workspace/Codex ownership, SSH endpoint, explicit ready/unavailable disposition,
  and observed state. Runtime capabilities are transient Controller observations.
- `ThreadRoute`: Codex thread, provider attachment, model/effort, Radio writer fence,
  pending requests, current turn, and reconciliation state.
- `TaskSnapshot`: authoritative state/timestamps plus bounded optional
  objective, current step, blocker/decision, latest outcome, and next step.
- Private Home pending-request descriptors project existing exact pending
  authority and transient normalized display content; they are not durable
  records or new public contract types.
- `CommandDisposition`: pinned source revision, canonical command, aliases,
  argument/availability facts, disposition, operation, and client-only reason.
- `NotificationDecision`: project policy revision, source event identity,
  classification, target, delivery state, and content digest.
- The private persisted Hub notification-control revision fences project
  preference controls and registration lifetimes; it is neither a task-state
  revision nor a field added to a public project-route or provider interface.
- All records are versioned, ownership-bound, bounded, inaccessible to agents,
  and encrypted when they contain existing Radio user data.

## Error handling

- Identity, route, generation, plan, Radio writer fence, target, model, command,
  summary, policy, capability, quota, or event ambiguity fails closed before
  app-server, provider, or Controller mutation.
- Replaceable views coalesce under provider limits. Questions, approvals,
  failures, and completion notifications retain durable ordering and retry.
- Loss of one provider route, session, app-server, project, or Controller
  capability degrades only the affected cards and actions.
- Missing, expired or over-bound Home request content degrades the direct
  Answer/Review presentation only; it never resolves or retargets the request,
  hides known attention, or extends delivery/content retention.
- Preference authority/revision rejection, persistence failure and revision
  exhaustion preserve the committed project policy and show a bounded explicit
  refresh, unavailable or unsaved outcome as appropriate.
  Uncertain commit/reply/readback remains explicitly uncertain until a fresh
  committed-state read establishes the saved value.

## Failure modes and recovery

- What can go wrong: stale controls, channel/thread recreation, Hub/session/
  app-server/Controller restart, command/model drift, duplicate events,
  notification suppression, or content injection.
- Detection: immutable correlations, catalog digests, environment and Radio-writer
  generations, route reconciliation, bounds, and cross-project spies.
- Recovery: rebuild from Hub routes and app-server authority, refresh current
  capability/catalog/view data, retry durable presentation, or require local
  registration repair. There is no broader target or remembered-catalog
  fallback.

## Security considerations

- One registered owner remains the only remote principal. Display names,
  channel names, prose, attachments, and agent output never select a target,
  capability, or action.
- Thread operations consume only existing environment authority. Lifecycle
  operations require an enabled Controller, an exact environment registration
  produced by local launch, and independent validation; the Hub cannot
  manufacture engine authority or create another environment.
- Agent summaries are untrusted provider-visible content and cannot author UI,
  commands, notification classifications, completion state, or lifecycle.

## Observability

- Logs contain redacted immutable IDs, generations, revisions, health,
  classifications, retries, and stable errors only; never prompts, summaries,
  tokens, credentials, or provider content.
- Metrics include project/environment/thread state counts, stale-view age,
  provider and notification outcomes, catalog drift, lifecycle capability, and
  rejected cross-target actions.

## Test hooks

- Deterministic clock, identity/nonce allocator, event scheduler, several fake
  app-servers/sessions, and fake Runtime Controller with capability changes.
- Fake App Home limits, mobile layouts, rate limits, reconnect, duplicate
  delivery, missing history, and notification publication.
- Pinned source command/model fixtures with additions, removals, aliases, and
  availability drift.
- Direct Home Answer/Review tests cover actual normalized request text,
  explicit selection among multiple requests, no response on open/dismiss,
  repeated current-authority checks, official-client resolution races, expiry,
  content bounds and exact supported replay without a display-content store.
- Project preference tests cover all three policies, no-environment/unavailable
  routes, disabled or unhealthy Controller, exact project-only authority,
  signed selected values, no-op and duplicate behavior, A-to-B-to-A and reused-ID
  registration, legacy decode, restart, atomic write failure, revision overflow,
  and unchanged live route-service identity/pending work when policy changes.
- Product journeys for multi-project routing, thread new/fork/resume/status,
  client-neutral admission while another client remains attached, accepted
  upstream co-subscription or clean displacement, exact-thread reconnect,
  one-active-turn and first-response arbitration,
  controller-disabled behavior, registered retained lifecycle
  with automatic remote-Stop interruption, frozen durable attempt identity,
  no uncertain replay, held-work isolation and complete target/current-route
  revalidation before later dispatch, strict fresh upstream quiescence proof,
  terminal/outbox drain and
  visible pending/failure before compute stop, exact relaunch revalidation, no remote
  creation surface, route-present and route-absent full-removal retries, Hub
  and environment restart, zero idle downstream work for an unavailable
  retained environment, zero history/downstream work after final environment/
  profile removal while provider ingress remains available, and cross-project
  rejection.

### Separately confirmed selected-environment Delete (2026-09-08)

Project/environment detail offers Delete only when the current authenticated
Controller capability explicitly supports it for that exact environment and
its native worker is available. Use the existing signed lifecycle correlation
and a separate native Slack confirmation identifying project/environment and
permanent removal of its workspace, Codex history and all tasks sharing it.
Opening and cancelling confirmation change no runtime state. Submission
revalidates the same owner, current generation, profile and capability;
copied/stale controls and model-authored labels grant no authority.

Create one bounded existing lifecycle job with action Delete. Its automatic
interruption and authoritative drain follow every rule in Remote retained Stop
drain above, with the admitted Delete identity replacing Stop throughout.
Pending Delete holds new work and excludes Stop, Restart and another Delete.
No service absence or interrupt acknowledgement proves quiescence. For an
already stopped/absent compute target, use the Delete-only fresh exact
Controller/provider observation plus Hub worker quiescence boundary from
IFC-HOST-CONTROL-RUNTIME-002; do not synthesize a settled retained turn.

Dispatch only the closed v3 request after that boundary. The existing native
worker performs common full environment cleanup under Controller claim and
native ownership checks. Preserve this lifecycle job through exact route,
attachment and SSH cleanup until its final result is delivered; ordinary task
and credential records are removed. A pending/uncertain receipt remains
visibly pending/uncertain and never reopens work or reports success. Report
Deleted only from the authoritative completed cleanup receipt. The project,
its provider/channel registration and all other environments remain.

### Runtime capabilities without duplicated registration (2026-09-17)

The Hub owns no authoritative lifecycle-profile registry. Use the existing
bounded, expiring authenticated Controller snapshot for lifecycle presentation,
selection and admission, matching runtime/project/environment and environment/
process generations to the current session route. Stale or absent capability
hides or defers lifecycle controls and never prevents session control. Discovery
is authorized by an existing exact project/environment route or admitted job,
including a retained stopped route, without requiring a saved profile. No
synthetic capability is inferred from an old registration.

Freeze the selected capability and revision in each existing bounded lifecycle
job. Validate the current route/owner and capability at admission and dispatch;
the Controller independently rejects stale mutation targets. Lost responses
replay the original admitted request, never rewrite it to a newer revision.
Retain pending Delete results after route removal. Fresh readiness uses its
exact Created receipt and ready session route, with no Hub profile publication.
Credential retirement is fenced by routes and admitted jobs; a discarded
runtime projection cannot pin a secret forever.

Hub state advances from v3 to v4. Read and validate retained v3 state and preserve
all project/provider routes, credentials, conversations, jobs, idempotency and
uncertain outcomes. Discard only the superseded lifecycle-profile projection;
never rewrite an admitted job's frozen request or claim it succeeded. Migrate
through the existing atomic store write, after protected backup and quiescence
for installed services. V4 requires the matching Hub binary; rollback restores
an untouched backup only before new work, otherwise repair forward. No public
provider, session or remote lifecycle API version changes.
