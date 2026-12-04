---
id: FR-RADIO-008-MISSION-CONTROL
aliases: []
type: fr
title: Present a multi-project Mission Control dashboard
status: draft
module: radio
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-24'
updated: '2026-10-27'
derived_from: [HLR-PLATFORM-008]
depends_on: [FR-RADIO-001-BINDING, FR-RADIO-003-AUTHORITY, FR-RADIO-004-AGENT-DRIVER, FR-RADIO-007-LIFECYCLE]
applies_nfr: [NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
---

# FR-RADIO-008-MISSION-CONTROL: Present a multi-project Mission Control dashboard

## Requirement statement

The installation Radio Hub SHALL publish one owner-specific provider dashboard
that aggregates every registered project, environment, and Codex thread without
creating another source of truth. The initial Home view SHALL present work
requiring the owner's attention, with explicit Needs you, All work, and Projects
navigation. Project detail SHALL show project and environment identity,
Hub/session health, optional Runtime Controller capability, counts of threads
by state, last activity, and notification policy.
The owner SHALL be able to drill into the exact provider conversation and view
its objective, state, current step, blocker or required decision, latest
outcome, next step, model, effort, and last update time.

The Slack realization SHALL be concise and operable in the native iPhone
client. It SHALL use progressive disclosure, Block Kit controls, selects, and
modals rather than a wall of buttons or raw diagnostics. Raw diffs, logs,
opaque job IDs, internal queue events, and chain-of-thought SHALL be absent by
default.

The owner-facing unit of work SHALL be a Task representing one exact Codex
thread and its provider conversation. Compact task rows SHALL lead with the
objective or title, project and environment, authoritative state, a bounded
relevant update, and readable activity age. Pending questions and approvals,
failures, and unavailable work SHALL remain visible in Needs you independently
of notification policy. Actual pending-request state SHALL take precedence
over an active-turn Working label. Summary prose SHALL NOT establish attention
or completion state. A completed turn SHALL be labeled Reply ready; Goal
complete requires a separate authoritative goal result.

All work SHALL include every task through bounded pagination, with attention
first, then active work, then other tasks, ordered by most recent activity
within each group and immutable identities as tie breakers. Projects SHALL
provide concise navigation to project and environment details. Every visible
task SHALL offer direct Open task navigation to its exact native provider
conversation when that link is available; unavailable links SHALL have an
explicit recovery or detail action rather than a misleading Open task label.
Infrequent controls belong in task detail or a bounded menu.

For an eligible pending question or inner approval, Home SHALL offer Answer or
Review directly from the task. The owner SHALL be able to inspect the actual
available normalized request text and answer through the existing native
question or approval controls. A summary alone SHALL NOT replace the question
or approval text. When several requests are pending, the owner SHALL explicitly
select one through Review requests and task detail; display order SHALL NOT
choose which request receives an answer.
Review SHALL describe the approval text actually provided and SHALL NOT imply
a complete command or diff preview when that information is unavailable.

Opening a request SHALL neither answer nor consume it. Both opening and
submission SHALL validate the exact owner, provider attachment, project,
environment destination, app-server, thread, turn, pending request, Radio
writer fence, effective permissions and Radio interaction expiry. Cached
environment/process generations, plan fingerprints and capability revisions
SHALL NOT require synchronization before a connected client can act. The app-server remains
authoritative for the first accepted response, including a response from an
official client. Home rendering, modal handling and display reconstruction
SHALL use only current core authority and SHALL NOT extend or reissue existing
Radio correlations. Expired interaction tokens remain invalid; a native
pending request has a separate lifetime. Existing upstream request replay and
recovery may authorize a fresh correlation without renewing an old token.
Resolved, superseded or wrong-target requests remain ineligible. Missing
display content SHALL yield an honest unavailable state and exact-task
recovery action.

Home request content SHALL be a bounded transient projection of the existing
driver pending request, subject to existing supported request replay and
recovery rules. Each retained display SHALL expire no later than 24 hours
after its own initial in-memory admission, and SHALL also follow existing
request, turn and route cleanup. Display expiry removes only display content,
not pending-request metadata or native request authority. Home SHALL NOT
initiate replay or refill solely to obtain display content, extend provider
outbox retention or introduce a request, transcript or display-content store.
Existing provider payload bounds and inner-approval authority restrictions
remain mandatory.

Task state, attention classification, ordering, pagination, exact targets,
authorization and available actions SHALL be provider-neutral shared logic.
Slack and future Discord, Matrix or other clients SHALL expose the same
qualified workflows, using the closest supported native surfaces. An adapter
SHALL own only provider connection/authentication facts, wire normalization,
native presentation and delivery behavior. A provider surface limitation SHALL
be explicit and SHALL NOT silently change core task or lifecycle semantics.

The owner SHALL be able to select one registered environment in project detail
and separately confirm Delete when the current exact capability supports it.
The confirmation SHALL identify the project and selected environment and state
that its workspace, Codex history and all tasks in that environment will be
permanently removed. Opening or cancelling confirmation SHALL have no effect.
Confirmation and dispatch SHALL revalidate the current owner, signed opaque
scope and current capability, deriving runtime request observations from the
Controller without requiring the view to carry matching revisions. Pending Delete SHALL remain visible and
exclude conflicting environment actions. Deleted SHALL require authoritative
full cleanup; failures or uncertainty SHALL stay visible. Other environments
and the project registration SHALL remain.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Aggregate and drill-down

```gherkin
Given several registered projects environments and threads are running idle waiting failed or complete
When the owner opens Mission Control
Then every project environment thread and state count matches Hub routes and documented app-server state
And selecting a project or thread opens the exact controls or provider conversation
And lifecycle controls appear only when the Runtime Controller advertises the required capability
And the mobile view remains concise without raw internal diagnostics
```

### AC-2: Stale or incomplete provider state

```gherkin
Given provider history is missing stale reordered or unavailable
When Mission Control refreshes or the Hub restarts
Then Spacesuit reconstructs the view from bounded Hub routes and documented app-server state
And marks unresolved state stale or unavailable instead of inferring it from provider history
```

### AC-3: Attention-first task navigation

```gherkin
Given tasks across two projects have pending questions approvals failures unavailable sessions active turns and completed replies
When the owner opens Home
Then Needs you shows the actual attention tasks even when project alerts are off
And a pending request is not mislabeled Working
And All work and Projects expose the complete bounded inventory
And compact task rows identify the objective project environment state and activity age
And Open task reaches that exact native provider conversation in one tap
And a completed reply is not presented as a completed goal
And page changes preserve exact signed targets and reject stale ordering cursors
```

### AC-4: Answer or review the selected request from Home

```gherkin
Given an exact task has eligible pending questions or inner approvals with available normalized display content
When the owner selects Answer or Review from Home
Then a native surface presents the actual selected request text and its existing response controls
And several pending requests require explicit request selection
And opening or dismissing the surface sends no answer and consumes no pending request
When the owner submits a response
Then current authority and the exact request are revalidated before the existing normalized response action is dispatched
And only the app-server's accepted response resolves the request
And approval text is not described as a complete command or diff preview unless that content is actually present
```

### AC-5: Stale request controls and unavailable content

```gherkin
Given a Radio interaction expires or its native request resolves in an official client or changes target authority after Home is rendered or its modal is opened
When a launcher or submitted response is received
Then the expired interaction or resolved or changed request cannot authorize the response and cannot select a replacement request
And Home rendering modal handling and display reconstruction do not extend or reissue existing correlations
And existing upstream replay and recovery rules may authorize a fresh correlation while old expired tokens remain invalid
Given request display content reaches 24 hours from its own initial in-memory admission or is absent after restart unsupported replay or a cache bound
When the owner opens Home
Then pending attention remains truthful and display content is explicitly unavailable
And display expiry removes no pending-request metadata and initiates no replay or refill
And exact-task recovery is available without reconstructing content from Slack history or retained delivered outbox messages
```

### AC-6: Long-lived Codex questions

For questions this criterion supersedes AC-5's unavailable-display behavior.
All open native questions SHALL be individually reachable in Home and from
their original task cards. Cache expiry, count and chat age SHALL have no
effect on a verified pending question. A locator MAY open a newly authorized
form only after current native validation. No expired submission can execute.
AC-5 continues to govern approvals.

## Data requirements

- Inputs: immutable project, runtime, environment and generation, app-server
  thread, provider installation/channel/conversation, attachment, and owner
  identifiers; documented status, model, effort, request, and completion events.
- Outputs: one owner-scoped dashboard projection and exact project/environment/
  thread drill targets; no second mutable project or transcript registry.
- Validation rules: every action carries a signed opaque correlation to the
  selected target and action; authenticated older views remain usable under
  current permissions and actual pending-request/turn semantics;
  pagination never changes identity or ordering semantics.

## Error handling

- Unavailable sources produce an explicit degraded or stale card and never
  disappear silently or borrow another project's state.
- Provider rate limits coalesce replaceable dashboard refreshes while
  preserving non-replaceable questions, approvals, failures, and completion.

## Edge cases to test

1. More projects and threads than fit one provider view.
2. Renamed, archived, deleted, or recreated channels and conversations.
3. Hub, environment session, app-server, or Controller restart during refresh.
4. Unicode, long project names, identical display names, and stale controls.
5. Multiple pending requests, modal dismissal, duplicate submissions, and an
   official-client response between Home rendering, opening, and submission.
6. Missing, oversized or expired transient request content and supported
   request replay after reconnect without extending retention.

## Observability evidence

- Redacted projection revision, immutable target IDs, source timestamps,
  coalescing decisions, capability source, and cross-project rejection results.

## Open questions

- None.
