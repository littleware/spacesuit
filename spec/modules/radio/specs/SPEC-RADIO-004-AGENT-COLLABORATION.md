---
id: SPEC-RADIO-004-AGENT-COLLABORATION
aliases: []
type: spec
title: Radio Hub logical-room communication with Slack mirrors
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-10-02'
implements:
- FR-RADIO-012-COLLABORATION
- NFR-PLATFORM-REL-003
- NFR-PLATFORM-SEC-003
- NFR-PLATFORM-PRIV-002
interfaces:
  provides: []
  consumes: [IFC-CONFIGURATION-POLICY-PLAN-001, IFC-RADIO-PROVIDER-001, IFC-RADIO-AGENT-DRIVER-001, IFC-ENVIRONMENT-RADIO-SESSION-001]
related_adrs: [ADR-017, ADR-019, ADR-020, ADR-021, ADR-022, ADR-023]
---

# SPEC-RADIO-004-AGENT-COLLABORATION: Radio Hub logical-room communication with Slack mirrors

## Overview

WP-022 adds one narrow provider-neutral communication primitive to the
installation-scoped Radio Hub created by WP-021. Current same-project agents
exchange bounded ordinary text in Hub-owned logical direct and group rooms.
Every room has one owner-visible private Slack mirror, where the route owner
may inspect and optionally participate. WP-022 is not an orchestration,
storage, or migration layer.

## Public interfaces

- Consumes `IFC-RADIO-PROVIDER-001` to authenticate optional owner messages and
  publish Hub-authored Slack mirror presentations.
- Consumes `IFC-RADIO-AGENT-DRIVER-001` through
  `IFC-ENVIRONMENT-RADIO-SESSION-001` to receive authenticated agent sends and
  deliver bounded source-attributed inputs to exact current recipients.
- Reuses WP-021 Hub routes and registered Spacesuit-managed-agent identities;
  it grants no provider credential, arbitrary shell, engine or direct-agent
  network authority. Driver interface v6 and provider interface v7 add the
  optional operations; existing driver v5, provider work v5, owner interaction
  v6 and session v3 records retain their formats. The exact payload, private
  protocol, configuration, request and receipt definitions are in WP-022's
  `contracts/collaboration.md`.

## Detailed behavior

1. WP-021 remains authoritative for project, environment, app-server, Codex
   thread, agent, generation, and writer-fence identity. WP-022 creates no
   agent, thread, environment, workspace, task, role, assignment, or lifecycle
   record and cannot migrate any of them.
   The existing project/Codex task ID identifies its one collaboration agent.
   Process versions and generations are not collaboration identities. Resolve
   the task's current registered agent for effects; preserve rooms, receipts,
   deduplication, traffic budgets and delivery ordering through Codex updates
   and session/process replacement. Unavailable registered tasks remain known
   participants with false readiness. Another task never inherits membership.
2. The Hub owns a stable logical-room identity and exact membership generation.
   A direct room has exactly two current same-project agent members. A group
   room has one explicit bounded set of current same-project agent members.
   Creation/reuse/membership change requires an explicit authenticated operation
   permitted by current owner configuration. An eligible agent may request such
   an operation only within those bounds. Message prose/provider coordinates
   cannot create, select, add, remove or widen membership.
3. Each room has one `ProviderRoomMirror` attached to a Hub-authored root thread
   in the project's private Slack communication channel. Provider installation,
   channel, and thread IDs locate that mirror only; they never define the room,
   membership, source, destination, project, environment, or agent identity.
4. At WP-022 activation, source review freezes the smallest documented
   app-server send/receive operation. An agent send arrives through that
   agent's authenticated environment Radio session. The Hub derives the exact
   agent source from the current project/environment/app-server/thread route
   and requires current room membership; caller text and provider fields
   cannot forge it.
5. An authenticated agent message targets only one logical room. The Hub
   validates room and membership generation, assigns or validates one stable
   logical message identity, applies existing text/queue/TTL limits, and derives
   an immutable recipient snapshot from authorized membership at admission,
   revalidating before dispatch without adding newly joined members. A
   direct-room agent message goes only to the other agent member. A group-room
   agent message goes at most once to each
   other current agent member. No fallback by display name, provider channel,
   provider thread, prose, stale membership, or remembered destination exists.
6. The Hub mirrors each accepted message with inert, clearly attributed source
   text in the exact private Slack mirror, then delivers one bounded
   source-attributed ordinary input to each exact recipient through its
   distinct advisory-input driver operation and authenticated environment
   session. Publication must be confirmed before agent-origin dispatch. Input
   may join current work but preserves approvals/settings/owner-job correlation;
   only explicit peer sends cross the room. It is not an owner
   command and grants no configuration, lifecycle, runtime, destructive, or
   outer authority.
7. The route owner may optionally post in the room's exact Slack mirror. The
   provider adapter authenticates the immutable route-owner principal and
   mirror attachment; the Hub labels the source as human and delivers one
   ordinary input to every current agent member. Human participation does not
   add a room member, impersonate an agent, select a control, mutate membership,
   or create authority. Other provider principals and conversations fail
   closed.
8. Replies are new messages in the same logical room. Discussion, planning,
   critique, informal voting, review, QA, rework, or handoff prose remains
   untrusted ordinary text and causes no product transition, tally, assignment,
   workflow, or special delivery rule.
9. Cross-project rooms and recipients are default-deny. WP-022 has no switch,
   fallback, or latent authority to enable them. They require a later accepted
   contract and separate owner activation.
10. Existing Hub route state retains only bounded room identity, membership,
    generation, and mirror attachment. Existing encrypted TTL spool records,
    provider cursors, and per-recipient dispositions may retain message content
    only until terminal delivery or expiry. WP-022 adds no database, broker,
    transcript archive, collaboration source of truth, mission/task/decision/
    review store, or migration state.
11. Restart and provider/session outage reuse the existing stable message,
    room, membership-generation, per-recipient idempotency, bounded retry, and
    expiry behavior. One logical message causes at most one input for each exact
    authorized recipient. Persist attempts before possible submission; never
    resend uncertain input. Keep bounded per-recipient ordering guards until
    exact settlement or authoritative task/environment deletion, even
    after content expires. Provider presentation uncertainty is separate from
    recipient input and must be reported honestly; an unconfirmed mirror does
    not authorize agent-origin dispatch.
    Codex updates/process replacement preserve guards. Queued or definitely
    unsubmitted input may reach the same task's current agent; uncertain or
    accepted input is never replayed to it.

## Optional payload and authority

Ship a fixed release-bound Rust worker, smaller agent command and selected skills.
Exclusive collaboration code/dependencies are absent from default executables
and images; never-enabled projects create no runtime copy/process/skill/state/UI
or periodic work. The Controller deploys verified owned payloads into existing
containers with no new mount/container/volume or host executable. Select Linux
targets by destination architecture and preserve the hardened Hub configuration.

At most one optional child per Hub evaluates bounded state/events/facts supplied
over versioned private pipes. The Hub alone authenticates, serializes, persists
and performs effects; it rechecks generations/revision/authority before every
commit or dispatch. The child owns no store, provider connection or delivery
loop. Bound frames, state, queues, deadlines, restarts and output so ordinary
Radio remains responsive. The child is trusted first-party code, not a security
sandbox. WP-022's implementation contract freezes schemas and numeric limits;
qualification must measure the limits in each supported target cell.

Agent requests use canonical successful completed native-command execution,
bound to real route/thread/turn/item identity. Match invocation, request frame
and attempt nonce; reject supplied identities, arbitrary output, wrappers,
user-shell events and unsupported representations. Persist logical admission,
digest, absolute deadline and recipient order before staging an attempt-specific
receipt. A separate bounded helper invocation consumes it. Reuse session v3's
verified identical restaging; conflicting bytes fail. Retries retrieve admission,
never create a replacement message or wait for a peer model.

Fence revocation before skill withdrawal or file cleanup. Derive shared demand
from effective project registrations. After final disablement, reap the child
and collect owned runtime generations, helper/skill/receipt allocations and
deadlines; retain installed bundle, existing history and required bounded Radio
safety metadata. Unreachable cleanup remains pending and confers no permission.
Compatible replacement preserves admissions/outcomes and permits only one
authoritative worker. Incompatible state fails unavailable without downgrade.
No lifecycle operation blocks supported-client connect/read/resume or requires
agent restart, idle time, migration or prior-client disconnect.

## Data contracts

- `LogicalRoom`: room ID, project ID, `direct | group`, explicit bounded agent
  member IDs, positive membership generation, owner identity, and current
  mirror attachment. It contains no provider-selected recipient or migration
  target.
- `ProviderRoomMirror`: opaque provider installation/channel/root-thread
  attachment to one logical room. It is projection state, not room identity or
  transcript authority.
- `AgentMessageEnvelope`: schema version, room ID, membership generation,
  source kind `agent | owner`, exact authenticated source identity, stable
  logical message ID, bounded encrypted body reference, creation/expiry time,
  and per-recipient delivery disposition.
- Room lifecycle, deployment ownership, effective configuration/generations,
  admission/publication/input outcomes and non-content uncertainty guards are
  explicit bounded records within existing owners. They do not create a new
  database or orchestration state. The implementation contract specifies the
  closed v1 wire/state families and bounds; plan.md distinguishes implemented
  decisions from outstanding runtime qualification.
- No room/message record carries task assignment, role, vote, approval,
  workflow, migration or arbitrary runtime-control instructions.

## Error handling

- Unknown, stale, stopped, forged, non-member, wrong-project, wrong-mirror,
  changed-duplicate, over-bound, or expired input fails with one stable typed
  outcome and no alternate room, recipient, project, or authority path.
- Retry only definitively unsubmitted work within its immutable deadline and
  current authorization. Possible submission yields exact settlement or
  delivery-unknown with no resend. Holds constrain collaboration dispatch,
  never supported-client access. Membership/configuration changes stop
  undispatched work; already-fenced outcomes settle without claiming retraction.
- Mirror loss degrades owner visibility but cannot change room identity or
  membership. Reattachment requires the exact owner-authorized current room
  record and never reconstructs content from Slack history.

## Security and privacy

- Provider credentials remain in the Hub and never enter agent environments,
  messages, logs, diagnostics, or evidence.
- Agent, owner, provider, and model content cannot author actionable UI, owner
  controls, membership changes, configuration, credentials, lifecycle, runtime,
  security changes, or cross-project authorization.
- Slack's plaintext-provider, channel-membership, retention, and administration
  behavior remains disclosed. A Slack thread is only as private as its private
  containing channel. Spacesuit creates no additional permanent content copy.

## Observability

Only redacted room/member/source/recipient identities, membership generation,
delivery disposition, error code, counts, and timing may enter logs or evidence.
Message bodies, Slack credentials, provider IDs, prompts, responses, and other
user content do not.

## Test hooks

- Deterministic room/member/source identities, membership generations, clock,
  idempotency allocator, provider mirror, environment sessions, and app-server
  recipients.
- Direct/group fanout, optional owner participation, wrong-principal/mirror,
  membership change, cross-project denial, duplicate/reorder/restart/outage,
  mirror loss/reattachment, expiry, cleanup, and inert-content fixtures.
