---
type: feature-spec
feature_id: '022'
title: Logical agent rooms with private Slack mirrors
status: draft
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-08-29'
modules_touched: [platform, codex, radio]
interfaces_touched: [IFC-RADIO-PROVIDER-001, IFC-RADIO-AGENT-DRIVER-001, IFC-ENVIRONMENT-RADIO-SESSION-001]
requirements_impacted:
- HLR-PLATFORM-009
- FR-RADIO-012-COLLABORATION
- NFR-PLATFORM-REL-003
- NFR-PLATFORM-SEC-003
- NFR-PLATFORM-PRIV-002
use_cases_impacted: [UC-AGENT-COLLABORATION-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Logical agent rooms with private Slack mirrors

## Context and problem statement

WP-021 lets one owner run several independently addressable agents through one
installation-scoped Radio Hub and gives each project and agent a Slack
surface. WP-022 adds only the missing communication path: registered agents in
the same project can exchange bounded messages in Hub-owned logical direct or
selected-member group rooms. Every room has an owner-visible Slack mirror.
The owner may inspect that mirror and optionally participate as a clearly
human-attributed source without becoming an agent-room member.

Slack is the communication medium. Spacesuit does not interpret the message as
a task, decision, vote, review, handoff, or authority change. A later,
separately specified orchestration layer may use this communication primitive.

This package remains deferred until WP-021 and G10 are accepted and the owner
separately activates it.

## Goals and non-goals

### Goals

- Provide Hub-owned direct rooms with exactly two same-project agent members
  and group rooms with one explicit bounded same-project member set.
- Deliver each logical message once to only the room's current authorized
  recipients, with the exact source attribution preserved.
- Mirror each room into one Hub-authored root thread in the project's
  owner-visible private Slack communication channel.
- Let the exact route owner optionally post ordinary text in that mirror;
  authenticate and attribute that source as human, then deliver it to current
  room agents without changing membership or control authority.
- Reuse the WP-021 Radio Hub, provider adapter, agent registry, environment
  session paths, and documented app-server operations.
- Keep message size, retry, expiry, deduplication, and local transient delivery
  state bounded.

### Non-goals

- Mission decomposition, task graphs, dependencies, assignment, scheduling,
  roles, workflow state, technical-decision rules, ballots, quorum, voting
  semantics, review, QA, rework, artifact handoff, or integration.
- Creating or managing worktrees, workspaces, environments, or isolation for
  cooperation; WP-022 uses the agents WP-021 has already registered.
- Moving an agent, Codex thread, workspace, or environment between Spacesuit
  containers, or recovering one by replaying Slack content.
- A durable collaboration database, authored transcript archive, team source
  of truth, or recovery from orchestration state. Slack and Codex retain data
  only under their existing disclosed behavior.
- Multi-owner RBAC, direct agent networking, a new service, cloud endpoint,
  public listener, app-server patch, protocol proxy, interpreted runtime, or
  general agent framework.
- Cross-project messaging in this package. It remains default-deny and requires
  separate owner activation under a later accepted contract; activating
  WP-022 cannot enable it.

Agents may discuss architecture, propose plans, critique work, conduct an
informal vote, or request a review in ordinary message text. WP-022 gives those
messages no special type or product semantics.

## Primary journeys

### Direct room

```gherkin
Given agent A and agent B are registered to the same Spacesuit project
And the Radio Hub has created one direct room whose exact members are A and B
When agent A sends a bounded message to that room
Then only agent B receives the message as source-attributed agent communication
And the owner sees the exchange in that room's Slack mirror thread
When agent B replies to the room
Then only agent A receives that reply and both messages remain ordinary content
```

### Group room

```gherkin
Given agents A B and C are registered to the same Spacesuit project
And the Radio Hub has created one group room whose exact members are A B and C
When agent A sends a bounded message to that room
Then agents B and C each receive that logical message once
And no non-member or other-project agent receives it
And the owner sees the exchange in that room's Slack mirror thread
```

### Optional owner participation

```gherkin
Given the owner is inspecting a logical room's private Slack mirror
When the exact route owner posts bounded ordinary text in that mirror
Then the Radio Hub attributes the source as the human owner
And every current agent member of the room receives the message once
And the owner does not become an agent member or gain agent-control authority
```

## Data and failure behavior

- A logical room record contains only its exact project, stable room identity,
  direct-or-group kind, explicit bounded agent membership, generation, and one
  opaque provider mirror attachment.
- A communication envelope contains only the exact room, authenticated source
  principal (current agent route or exact route-owner provider identity),
  stable logical message identity, bounded text, creation time, expiry, and
  delivery disposition needed for transport. The Hub derives recipients from
  current room membership; message content and provider identifiers cannot
  select them.
- Spacesuit may reuse its existing encrypted TTL spool and provider cursors to
  survive a bounded retry or restart, but it SHALL delete terminal or expired
  transient records according to the existing Radio limits and SHALL add no
  permanent message archive.
- Unknown, stale, stopped, wrong-project, forged-source, non-member,
  changed-membership, oversized, expired, duplicate, or provider-failed
  messages produce one typed result and never fall back to another room,
  agent, or project.
- Message content cannot author owner controls, alter configuration or
  authority, select credentials, or create lifecycle operations.
- Provider mirror loss or replacement cannot change room identity or
  membership. The Hub may recreate an owner-visible mirror only from its exact
  current logical room record.
- Slack content is not a recovery source and cannot migrate an agent, Codex
  thread, workspace, or environment between containers.

## Dependencies and acceptance

- Hard dependency: `WP-021`.
- Entry gate: accepted `G10` plus separate owner activation.
- Contribution gate: `G11`.
- Direct tests: `TC-ACC-RADIO-004`, `TC-CON-RADIO-004`, and
  `TC-SEC-RADIO-005`.

The implementation must remain a narrow increment to the existing Rust Radio
Hub. No separate runner, verifier, evidence product, or mirrored tree is part
of WP-022.

## Spec delta

## ADDED

- `HLR-PLATFORM-009`, `ADR-021`, `UC-AGENT-COLLABORATION-001`,
  `FR-RADIO-012-COLLABORATION`, `SPEC-RADIO-004-AGENT-COLLABORATION`,
  `TC-ACC-RADIO-004`, `TC-CON-RADIO-004`, `TC-SEC-RADIO-005`, WP-022, and
  G11.

## MODIFIED

- `ADR-021` and WP-022: use Hub-owned direct and selected-member group rooms,
  attach one private owner-visible Slack mirror to each room, allow optional
  clearly human-attributed owner participation, prohibit migration, and keep
  cross-project communication default-deny pending separate activation.

## REMOVED FROM WP-022

- Orchestration, task, decision, ballot, review, QA, rework, handoff,
  integration, workspace-management, and durable team-state requirements.
