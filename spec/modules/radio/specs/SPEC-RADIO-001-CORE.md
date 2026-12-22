---
id: SPEC-RADIO-001-CORE
aliases: []
type: spec
title: Radio Hub routing, authority, delivery, and recovery core
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-10-09'
implements:
- FR-RADIO-001-BINDING
- FR-RADIO-003-AUTHORITY
- FR-RADIO-004-AGENT-DRIVER
- FR-RADIO-005-ATTACHMENTS
- FR-RADIO-006-DELIVERY
- FR-RADIO-007-LIFECYCLE
- NFR-PLATFORM-PRIV-002
- NFR-PLATFORM-REL-003
- NFR-PLATFORM-SEC-003
interfaces:
  provides: []
  consumes: [IFC-RADIO-PROVIDER-001, IFC-RADIO-AGENT-DRIVER-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-CONFIGURATION-POLICY-PLAN-001]
related_adrs: [ADR-004, ADR-012, ADR-013, ADR-017, ADR-022, ADR-023]
---

# SPEC-RADIO-001-CORE: Radio Hub routing, authority, delivery, and recovery core

## Native conversation delivery (2026-11-16)

Consume the driver's normalized completed conversation items independently of
turn-control events. Require the exact bound native thread. Hash native thread,
turn, item and lossless text-part identities for stable provider delivery IDs.
The existing journal retains only those IDs/content digests; the existing
outbox retains pending bodies. Commit delivery checkpoints with staged output,
recover orphan metadata, and order retries by the saved message sequence.
Native client IDs matching Radio jobs suppress input echoes. An explicit
queue request is separate from the eventual native user message. Project
that message in its turn with the text retained by Codex, including edits.
An entire assistant commentary item first observed with Slack progress off
receives its ordinary durable part checkpoints without enqueuing a provider
post. All parts of a final answer are delivered. The existing digest and
sequence rules also apply to hidden parts on replay.
Successful terminal control settles work independently of text delivery;
compaction is not a reply. Preserve failures, actionable requests, result files,
existing quotas and closed authority boundaries.


### Continuous delivery checkpoint

Confirm contiguous native output using ordered identity and content digests.
Keep uncertain and outstanding obligations individually recoverable in the
existing private state. Adopt current-format old checkpoints only after
verification and commit their replacement atomically. A delayed notification
cannot cause previously confirmed output to be posted again. Slack input
receipt identity and native output confirmation are independent.

## Overview

This specification defines the provider-neutral Radio state machines in the
installation-scoped Radio Hub. The Hub owns provider connections, immutable
project/channel/thread routing, authorization, bounded durable delivery,
attachment handling, notifications, and one fenced execution core per Codex
thread for Radio-local commands, events, and interactions. It reaches each
running environment only through the authenticated
bounded agent-session interface.

One private administration/state-owner loop remains independent of a separate
live-I/O worker inside that Hub process. Provider, agent-session/app-server,
and Runtime Controller calls never execute on or block the administration
loop. The two paths coordinate only through bounded revisioned state
reads/commits and worker-quiescence acknowledgement; no new service or store is
introduced.

The Hub is an unprivileged Rust container. It has no engine socket,
runtime-management credential, project workspace,
general shell, model endpoint credential, or public listener while Socket Mode
is used. Codex storage remains authoritative for threads; provider messages are
a human-visible projection.

## Public interfaces

Provider live and stored envelopes use strict current v5 decoding. Radio and
attachment snapshots use v2 and Hub snapshots use 4.0.0. Historical conversion
and rollback are excluded by the owner-approved WP-024 amendment. Current-format
restart recovery preserves spool identities, encryption and original outbox
digests. Pending Settings retains its original revision/token/authority and is
checked against current semantic authority before dispatch. Internal lifecycle
interruption is admitted only by the exact Hub lifecycle path and cannot be
supplied on the provider wire. Unsupported records fail without rewriting work.

- Consumes normalized provider events and delivery results through
  `IFC-RADIO-PROVIDER-001`.
- Consumes normalized Codex commands and events through
  `IFC-RADIO-AGENT-DRIVER-001` carried by
  `IFC-ENVIRONMENT-RADIO-SESSION-001`.
- Consumes immutable registered project, provider, environment, and accepted
  plan records. Provider content never enters a general host-control surface.

## Detailed behavior

1. Treat omission as disabled. A disabled or ancestor-suppressed Radio subtree
   resolves no provider credential, Hub, route, spool, staging, session, or
   driver effect. Remote lifecycle enablement is independent.
2. Run one foreground Hub per installation under container restart
   policy. Acquire one exclusive writer fence for the installation state before
   opening provider connections. A second Hub cannot serve the same store.
   `spacesuit` may ensure, inspect, or stop the Hub and then exits. Serve the
   private admin socket and serialize durable state on the administration path;
   run potentially blocking provider, environment-session/app-server, and
   Controller I/O on the isolated live worker. External-I/O results commit
   only against the state revision they observed, and conflicts reconcile
   instead of overwriting a newer administrative change.
3. Automatically register the provider installation and immutable project
   channel during local launch from its configured identity and credentials.
   The local launch is the explicit owner action; no additional user step occurs. The record contains stable provider,
   project, accepted-plan, eligible-environment, default-environment, owner,
   ACL, and notification-policy identities. Provider names and content cannot
   create or broaden it.
4. Route identities follow
   `ProjectId -> EnvironmentId + EnvironmentGeneration -> CodexThreadId -> ProviderAttachmentId`.
   A new natural-language root message in a registered project channel selects
   one eligible ready environment, starts one Codex thread through its exact
   agent session, and atomically creates one attachment to the returned opaque
   thread reference. Replies continue only that thread. Container/runtime IDs
   remain observations, never identity. New Radio tasks select Codex's built-in
   full-access permission profile so Codex can preserve that same selection
   across app-server restarts. Resuming a task does not override its saved
   native permission profile, including a restrictive selection from another
   client. Do not infer or silently assign a profile to legacy tasks that lack
   one. With a registered but unavailable
   retained environment, report the exact unavailable state and open no agent
   session, app-server poll, or unsolicited Controller probe/mutation; Socket
   Mode may remain connected so the owner can inspect it or, for default-allow
   networking, restart it. An exact admitted lifecycle operation may finish or
   recover against its own fenced route, and a terminal failed remote Stop may
   receive a fresh authorized owner Stop without reopening ordinary work.
   Unavailability itself grants no lifecycle authority. With no registered
   environment or retained lifecycle
   profile, keep the push-driven provider connection available but perform no
   history read, agent-session, app-server, or Controller call.
5. Validate each provider envelope twice: the adapter verifies provider
   authenticity and shape; the Hub router independently verifies installation,
   channel, owner, attachment, project, environment generation, plan, action,
   and current target state. No provider field selects an app-server, runtime,
   generation, Radio writer fence, or broader authority.
6. Admit only the current closed action set: ordinary message, exact Codex
   status, new, fork, resume, archive, delete, model, effort, steer, interrupt,
   named Radio-job cancellation, native approval response, and qualified
   request-user-input response. The provider adapter may select a mutating
   action only through a Hub-authored signed interaction or the exact accepted
   textual command form. Quoted commands, arbitrary prose, model output,
   reactions, edits, filenames, and attachment bytes remain inert input.
7. Persist one immutable ingress record and stable Radio job ID before
   acknowledging a live delivery. Acquire and validate attachments
   asynchronously and emit a complete normalized envelope only when all
   accepted bytes are staged. Uniquely key a logical event by provider
   installation, conversation, and logical message ID: same digest is a
   duplicate; changed content is a hard conflict. Delivery IDs remain provider
   retry identities only.
   Before dispatch, restore transient attachment mappings through verified
   session v2 restaging from the retained descriptors and private bytes.
   Transport-only failure leaves the job pending for ordinary recovery.
   Permanent staging rejection records a terminal failed job and its existing
   durable failure presentation before releasing ingress; it never dispatches
   text alone or removes the rejected environment entry. A crash cannot leave
   a terminal failure without a recoverable presentation.
8. Use one private authenticated agent session for each environment. The Hub
   supplies the trusted expected project/environment/app-server/generation
   identity and uses only bounded app-server frame and attachment/result
   operations. The endpoint does not start a substitute app-server, expose a
   shell, or accept lifecycle requests. No direct Docker exec, engine socket,
   sidecar provider relay, or second app-server participates.
9. Serialize Radio-local commands, events, and interactions for each writable
    Codex thread under one fenced Radio lease. During an active turn, ordinary owner text steers its exact generation.
    Explicitly queued text goes directly to the native shared pending list. Admit an official-client or Radio read/resume against the
    exact thread without requiring another client to disconnect, without a
    client-ownership lock, and without waiting for an active turn or pending
    request to finish. The authoritative app-server may keep several clients
    subscribed or cleanly replace an existing connection. Every remaining or
    later reconnected client continues the same exact thread. The app-server
    owns the thread's one active turn and arbitrates turn input, steer, and
    interrupt across all current connections. The Radio lease does not
    represent an official-client connection, and Spacesuit does not claim to
    enumerate, evict, exclude, or prevent reconnect of official clients. Reject
    invalid provider authentication or signed correlation before dispatch.
    Cached environment or process observations do not reject commands on an
    authenticated connection. The connected app-server resolves actual thread,
    turn and request targets; client presence or age is not a conflict.
10. Preserve each blocking native app-server request as one pending request
     bound to the exact project, environment generation, thread, turn, plan,
     Radio writer fence, and expiry. Only Hub-authored fixed UI with a signed opaque
     single-use correlation can answer it through Radio; official clients may
     answer it through the upstream surface. The first valid response accepted
     by the app-server is authoritative. On its `serverRequest/resolved` event,
     invalidate every remaining Hub interaction for that exact request. A
     subsequent or racing response cannot cause a second app-server effect.
     Before forwarding an inner approval, revalidate that it adds no
     configuration, runtime, lifecycle, host, destructive, or other outer
     authority.
11. Store immutable routes, ACLs, notification policy, delivery IDs,
    deduplication records, Radio leases, watermarks, bounded in-flight correlations,
    and outbox state in private transactional `hub-state`. Store adapter-private
    ingress and normalized content in independently encrypted TTL-bound spool
    records, with attachment bytes in owned staging. These scopes are user data,
    not logs, diagnostics, telemetry, or gate evidence.
12. Freeze the existing bounds: 65,536 Unicode characters per normalized text;
    10 files, 100 MiB per file, and 250 MiB aggregate per inbound or result set;
    100 queued jobs; 512 MiB spool content per attachment route; 24-hour job,
    ingress, and staging retention; seven-day pending-outbound retention; and at
    least five seconds between replaceable progress posts. Enforce ceilings
    before provider reconnect or dispatch after downtime.
13. Generate one random 256-bit Hub content key on first enablement and store it
    only in a Hub-mounted owner-controlled secret file. Encrypt each spool
    record independently with XChaCha20-Poly1305, a fresh 192-bit nonce, and
    authenticated schema/scope/installation/route/record identity. Missing or
    corrupt key material fails closed and is never regenerated over retained
    ciphertext. Destructive uninstall revokes provider credentials, destroys
    the key, then removes only owned state; no storage-media secure-erase claim
    is made.
14. Use the work progression `received -> ingress-persisted ->
    {attachment-pending ->} normalized -> authorized -> queued -> dispatched ->
    running -> succeeded | failed | interrupted`, with exact cancellation and
    expiry branches. Provider presentation separately progresses through
    `delivery-pending -> delivered | delivery-failed`. Agent completion and
    provider delivery remain distinct.
15. On Hub or session restart, reconcile stable route, job and command outcomes
    against the connected app-server's authoritative thread state. Environment
    and process generation agreement is not a dispatch condition.
    Provider delivery is at least once; internal dispatch is idempotent and
    causes at most one Codex turn. Never claim end-to-end exactly once and never
    replay an uncertain active turn automatically. Reconcile the exact retained
    turn from authoritative read/resume results before classifying uncertainty:
    deliver a proven terminal outcome through ordinary durable presentation,
    and preserve a proven active turn under the same stable route and unchanged
    authorization. Advancing runtime observations alone does not establish a
    failed or interrupted turn. Invalidate superseded pending interactions;
    recovery itself never sends an interrupt.
    Refreshed plan, driver or lifecycle observations do not revoke connected
    command authority, including queued and attachment-pending work. Apply
    current authentication and effective permissions when dispatching; equality
    with cached observations is not a permission check. Recover already-
    dispatched work and its result without replay; uncertainty still requires
    authoritative outcome reconciliation.
    If a dispatched start/continuation lacks a saved turn reference, an exact
    `userMessage.clientId` matching its durable command ID in one unique turn
    of the already-retained native thread proves that turn's ownership. Recover
    its active or terminal state through the existing accepted/terminal events,
    without sending the command again. Missing, ambiguous or crossed proof
    stays uncertain; never adopt a turn merely because it is newest. Reconstruct
    the exact job's transient result-drop mapping from its existing derived
    identity before collecting recovered files. This creates no new durable state.
16. Download inbound provider files only in the Hub with provider credentials.
    Pin hosts and redirects, stream through existing limits, sniff media type,
    normalize metadata, assign random owned names, hash bytes, prohibit
    extraction/execution, and transfer only the resulting bounded bytes through
    the exact environment session. Provider file IDs, bearer URLs, credentials,
    and arbitrary destinations never cross that boundary.
17. For results, prepare one fixed owned result-drop root for the exact Radio
    job through the session. After terminal turn state, accept only stable direct
    regular files within count/size/aggregate/expiry/no-link bounds and deliver
    them only to the attached provider conversation. Model or provider content
    never selects a source path.
18. Render all model and repository output as inert provider content. Suppress
    unfurling and mass mentions. Only fixed Hub-authored templates can contain
    actions; model-authored controls, identifiers, or blocks are never accepted.
19. The optional Runtime Controller is not part of ordinary thread dispatch.
    When a separately authorized lifecycle control is selected, Mission Control
    may call only `IFC-HOST-CONTROL-RUNTIME-002`; the Controller independently
    enforces registration, generations, ownership, quotas, and bounded
    overrides. Hub failure affects Radio only; Controller failure affects
    lifecycle mutation only.
20. Apply ADR-013 to both backends. Controller/engine observation loss preserves
    ordinary authorized work, chat, steer, interrupt and authenticated reconnect
    to the same independently protected admitted boot through reachable transports.
    Keep its plan, credentials and authority fixed; block new boots, credential
    delivery and authority changes. Unknown/replaced identity or observed protection
    drift closes mutating admission for the affected route; drift cuts traffic and
    halts compute. Restored observation recovers automatically without restarting
    the agent or replaying uncertain commands.
    One provider, project, session, environment, or route failure never weakens
    another environment or blocks ordinary official-client operation.
    A valid correlated upstream error for exact `thread/read` or
    `thread/resume` is a conversation recovery failure, not evidence that the
    shared environment session is unreachable. Retain `RAD_DRIVER_SESSION`
    and keep its bounded failure scope inside the Hub; preserve the task's
    reference, journal and uncertainty, report its unavailability on owner
    inspection/use, and leave other tasks/new work eligible. Do not reconstruct
    missing history, substitute a thread, or infer failure scope from upstream
    message text. Only a structurally valid error for the exact request receives
    this scope. Malformed responses, transport loss and runtime identity or
    enforcement failures keep their current protections.
21. Retained Stop and separately confirmed Delete first commit exact route
    unavailability. Before compute mutation the live Hub worker finishes or
    cancels its current bounded I/O and drops that route's services. Local
    administration acknowledges the observed revision; remote lifecycle
    dispatch runs on that same worker after release. Do not read/resume tasks,
    dispatch per-task interrupts or require native Idle, task completion,
    pending-request resolution or provider delivery. Normal runtime shutdown
    terminates remaining work, including work from other clients. Retained Stop
    preserves saved files/history and durable Radio state without claiming
    unfinished work completed or replaying uncertain commands. Held targeted
    controls still require exact current target, route, generation and
    writer-fence validation before dispatch. Archived, deleted and unavailable
    tasks cannot block teardown. After lifecycle completion/failure the fenced
    route performs no idle downstream work. Local relaunch revalidates current
    runtime readiness before making the route available.
22. Full environment removal, initiated locally or through separately confirmed
    v3 Delete, runs only after exact owned runtime cleanup.
    It generation-fenced and idempotently removes the target environment's
    route, threads, provider attachments, outbox/lifecycle records, per-route
    state/staging/content-key artifacts, Hub-owned SSH identity, and retained
    lifecycle profile. Provider/project registrations, notification policy,
    project-channel event deduplication, unrelated routes, and installation
    stores remain. A route-absent request still removes a matching retained
    profile and derived exact SSH identity; stale or crossed generations fail
    without mutation.

## Data contracts

- `HubInstallation`: immutable installation/provider identity, exclusive writer
  generation, credential handles, state version, and health.
- `ProjectRoute`: project, plan, provider channel, eligible/default environment,
  owner ACL, notification policy, and revision.
- `EnvironmentRoute`: exact ready/unavailable disposition plus project,
  environment, route/environment/app-server generations, session credential,
  plan, and driver compatibility; unavailability is durable until exact local
  revalidation or removal.
- `ThreadRoute`: project/environment/app-server generations, opaque Codex
  thread reference, provider attachment, Radio writer fence, and
  reconciliation state.
- `RadioJob`: stable ingress identity, TTL, sequence, spool/staging state, and
  optional command identity created only after authorization.
- `PendingServerRequest`: signed opaque correlation to the exact owner, route,
  thread, turn, request, plan, fence, expiry, and allowed response.
- `RadioDelivery`: separate agent-terminal and provider-delivery state with
  stable presentation identities and retry disposition.

## Error handling

- Stable `RAD_*` codes distinguish disabled, identity, route, authority,
  Radio lease, stale turn or request, queue,
  expiry, session, driver, attachment, provider, controller,
  reconciliation-gap, and delivery failures.
- Retry is bounded and preserves one idempotency identity. Mismatched retry or
  uncertain upstream state requires reconciliation rather than a new turn.

## Failure modes and recovery

- Crash points exist before and after provider persistence, acknowledgement,
  attachment staging, normalization, dispatch, driver acceptance, terminal
  result, outbound post, and provider receipt.
- Lifecycle crash points additionally bracket route-unavailable commit, live-
  worker observation/quiescence, Controller deregistration, Hub record/artifact/
  SSH removal, and local lifecycle finalization; an exact retry converges from
  every boundary.
- Recovery reconciles the durable route/job/command/thread outcome through the
  authenticated connection and keeps undelivered terminal outcomes visible until
  delivered or explicitly expired.
- Exact compute replacement reuses the same retained workspace and complete
  Codex volumes for one `EnvironmentId`, reconnects
  the route, and resumes the exact upstream thread. Live movement between two
  independent running environments and shared writable `CODEX_HOME` are not
  supported.

## Security considerations

- Provider compromise grants only the fixed remote workload/control set for
  registered routes. It does not grant runtime, host, configuration, secret,
  destructive, or cross-project authority.
- Hub compromise does not directly grant engine authority. Controller
  compromise does not disclose provider credentials.
  Environment compromise exposes neither boundary.
- Every cross-boundary message is bounded, strictly decoded, identity-fenced,
  and treated as untrusted. Strong-network policy permits only configured model,
  project, and private session routes for each environment.

## Observability

- Private state may retain immutable IDs and keyed content digests required for
  authorization, integrity, deduplication, and recovery.
- Logs and qualification outcomes contain only bounded action/error/state
  codes, safe fingerprints, sizes, timings, and evidence-scoped keyed
  pseudonyms. Never log provider tokens, temporary URLs, prompts, model output,
  filenames, content digests, file bytes, raw provider IDs, or secrets.

## Test hooks

- Deterministic provider clock/history/retry/rate-limit/retention fakes,
  in-memory session transport, fake app-server, fake Controller, and crash
  injection at every durable boundary.
- Contract tests for cross-route rejection, duplicate/change conflicts,
  generation and Radio writer fencing, client-neutral admission and exact-thread
  reconnect, one-active-turn arbitration, first-response pending-request
  resolution, stale signed-action replay, bounded files, Hub restart, and
  controller authority separation.
- Concurrency tests block provider, agent-session/app-server, and Controller
  I/O independently while admin status/fencing remains bounded; idle tests
  prove Socket Mode is push-driven, remains available while Radio runs, and
  causes zero history/downstream calls both for an unavailable retained
  environment and after final environment/profile removal;
  lifecycle tests cover stop/quiesce/relaunch and route-present or route-absent
  exact removal.
- Focused live Slack, Windows Docker, and official-client journeys that connect
  a new surface while another remains attached. Accept either upstream
  co-subscription or clean displacement, verify exact-thread reconnect after
  displacement, and verify one-active-turn and first-response arbitration at
  the owning gates.
  Full macOS Docker/OrbStack qualification is deferred to the
  owner's physical MacBook Pro.

### Confirmed Delete delivery exception

For the separately confirmed v3 Delete defined by the Runtime Controller
contract, exact unregister retains that admitted deletion's bounded lifecycle
delivery record until its result settles. All other owned thread/attachment
state is removed through normal full cleanup. This exception retains no
provider content or credential and grants no new route or work authority.

## Automatic project setup (2026-09-10)

Implement the bounded setup intent and historical channel ownership inside the
current Hub metadata format defined above; no historical-format decoder remains.
The live worker authenticates configured installation identity, reconciles one
provider/project at a time, and commits the channel and owner membership before
Ready. Admin requests remain responsive. Preserve IDs and work; historical
channels cannot become new-ingress authority or another project's destination.
Compatible existing registrations converge instead of requiring manual cleanup.

Resolve `radio.slack.channel_name`, or `project-${project.name}` when omitted,
by substituting the current project's name for every exact `${project.name}`
reference, then applying FR-RADIO-001-BINDING normalization before provider I/O.
Reject unknown or unfinished interpolation references instead of converting them
to literal channel text. Static strings remain valid. The authored template is
bounded to 256 characters; the normalized expanded name retains the 80-character
limit. No general template engine, environment lookup or secret resolution is added. Persist the normalized desired name in the
existing setup intent as an optional field, defaulting from project identity
when omitted. A repeated setup with a changed name retains channel and
provider IDs, clears readiness and reconciles the same channel. Verify private
workspace identity and app creator before restore or rename; verify the rename
reply's exact channel ID and desired name before Ready. Lost rename replies
reconcile by the retained ID. Foreign name collisions and archives the bot cannot
restore remain visible conflicts, without alternate names. Keep immutable
provider/channel/project ownership checks, bounded discovery and lost-create
reconciliation. No new store or historical-format conversion is introduced.
