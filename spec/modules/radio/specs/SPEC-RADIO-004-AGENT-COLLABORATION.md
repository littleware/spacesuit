---
id: SPEC-RADIO-004-AGENT-COLLABORATION
aliases: []
type: spec
title: Provider-owned collaboration through the optional Hub worker
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-12-21'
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

# SPEC-RADIO-004-AGENT-COLLABORATION: Provider-owned collaboration

## Design

The concrete source contract is
[WP-022 contracts/collaboration.md](../../../work-packages/022-agent-collaboration/contracts/collaboration.md).
Its closed schemas define the tool, worker, provider-data and driver auxiliary
records. Implement that contract once; the Hub does not evaluate a second
conversation policy or exchange snapshots of project state.

One optional verified Rust worker executes in the existing Hub container.
The existing Controller deploys and removes the worker, helper and skill.
The Hub owns local authorization, observation contexts, bounded temporary tool
results, native tool-output notification and child lifecycle. The worker owns provider-neutral communication
behavior. Provider adapters own native APIs, formatting, author/scope checks,
pagination, rate limits and errors. Existing provider-client code is shared.

## Data of record and privacy

Provider roots/messages are the conversation and discovery history. Existing
Hub project/environment registration and configuration remain local authority.
Agent IDs are namespaced hashes of existing task identity. The on-demand catalog
is a page from existing native task metadata, not a collaboration registration
table. Known models are observations; unknown and unavailable are distinct.

Local memory holds current call phases, challenge correlations, native observation
and notification outcomes, and cursors. Existing project records retain only
the companion/lobby binding, setup phase and bounded reconciliation progress.
Provider root metadata contains its creator, original addresses, closed status
and opaque exact creator locator; agent-facing results omit the native locator.
Owned challenge/result files expire independently of provider history.
No collaboration transcript, room/member state, delivery scheduler, recipient
snapshot, unread state or message recovery journal is added. Ordinary Radio's
control records and encrypted spool retain their existing separate purpose.

## Operations

- discover posts a query in the fixed provider lobby, obtains one bounded local catalog page
  and posts the automatic response. Explicit continuation adds another page to
  that query. A query can succeed while its response fails; report both facts.
- list returns discussion roots from scoped provider history, open by default.
- read returns a page from one verified root, including native human messages.
- post creates a conversation addressed to one or several observed agent IDs.
- reply adds ordinary text to a verified open conversation.

Every successful write means provider confirmation only. The Hub separately
resolves and notifies current eligible tasks through empty-input turn/start
toolOutput, reporting native acceptance independently. The worker never chooses
an arbitrary runtime. Reads and replies are agent decisions, directed to the
peer thread by explicit tools. Unknown writes/input are not automatically retried.

## Authentication and native task coverage

Observers use existing authenticated environment sessions and documented stock
app-server operations. The runtime version contributes to the session's
compatibility digest. Observers accept any runtime version with a matching
binding and determine availability from actual native responses.
They enumerate loaded tasks at activation and observe
new/active thread notifications. A task without a persisted rollout can become
subscribable at its first active turn. No Slack attachment is required.

The helper's repeated bounded readiness output permits only a challenge write.
The successful completed command must match actual environment/thread/turn/item,
the exact verified helper invocation, native unifiedExecStartup source, current
challenge, request digest and effective configuration before provider work.
This permits late attachment without trusting caller-supplied task identity.
Observation reconnect discards authorization contexts. No historical completion
authorizes a fresh write. Skill refresh and observation start no model turns and
override no model, approval or sandbox setting.

## Provider and ordinary Radio separation

The confirmed private companion provider binding selects the accessible peer space.
A protocol root must have the configured native app author and supported metadata.
References and cursors are locators, never permission or runtime authority.
A root attached to ordinary Radio cannot become a collaboration conversation.

Bot-authored protocol roots do not create Radio tasks. Before interpreting an
unattached owner reply as a control, ordinary Radio's adapter checks its native
parent. Collaboration roots remain inert after disablement; unavailable or
ambiguous classification cannot dispatch controls. This narrow safety check is
ordinary Radio work, not an enabled collaboration listener or delivery loop.
Other ordinary Radio controls, jobs, retries and supported-client behavior retain
their contracts.

One project lobby holds discovery questions/responses with native message-ID
correlation. Peer-only idle turns are identified from native tool-output items;
their commentary/final is not mirrored into the user's Slack task thread.
Active user turns retain ordinary output behavior. The communication skill
keeps peer replies in tool calls; native tool traces are not user-message items.

## Lifecycle and failure behavior

Use disabled, starting, running, stopping and failed lifecycle variants with
phase-specific data. Owned deployment cleanup is tracked separately.
Never-enabled projects add no runtime payload, worker, observer or tool exposure.
The worker performs no unsolicited provider or periodic discovery work.

Native archive/delete marks project reconciliation pending. Bounded provider
pages and current exact creator checks close only that task's owned discussion
roots, leave history readable and stop notifications. Participant retirement
does not close others' discussions. Current native archived metadata or qualified
complete-catalog plus missing-task evidence is required after reconnect;
partial reads and unloaded/disconnected state remain pending. Idempotent closure
can resume after provider/Hub interruption; conversational posts and native
notifications never replay. Persist only one bounded scan phase per project.

Revocation precedes cleanup. Unsent calls fail disabled. Already submitted calls
return the known outcome or uncertainty; they are not retried. Terminate/reap a
failed child within the bounded supervision contract. Provider outage does not
block local withdrawal. Preserve all ordinary work, provider history and pending
ownership-proven cleanup through replacement.

## Implementation and verification

The package tasks specify removal of the unaccepted old conversation engine,
consumer updates, bounded compatibility rejection and the acceptance sequence.
Do not run two collaboration engines or reinterpret old room records as provider
history. Preserve old state until explicitly authorized retirement.

The three direct testcase intents cover schema/adapter behavior, authority
boundaries and useful live exchanges. Existing primitive qualification establishes
feasibility only; actual resource use, installed hot lifecycle, fault handling,
cross-project denial and supported-host/client journeys remain implementation
acceptance requirements.
