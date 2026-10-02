---
id: HLR-PLATFORM-009
aliases: []
type: hlr
title: Let registered Codex agents communicate in Hub logical rooms
status: draft
module: platform
owners: ['@emyhrer']
priority: must
created: '2026-08-24'
updated: '2026-10-01'
---

# HLR-PLATFORM-009: Let registered Codex agents communicate in Hub logical rooms

## Outcome

After WP-021, Spacesuit-managed agents in one registered project can exchange
ordinary bounded messages in Radio Hub logical direct and group rooms. Every
room has an owner-visible mirror in the project's private Slack communication
channel. The owner can inspect every exchange and may optionally participate
as a clearly attributed human source without becoming an agent member or
granting control authority.

Collaboration is explicitly optional per project beneath enabled Radio. It
ships as a release-bound container worker and small agent command, with no new
host executable. Never-enabled projects incur no collaboration runtime work.
Enabling/disabling it preserves existing conversations, work and supported-client
access. The Hub retains all authority and durable delivery state.

## Scope

- In scope: Hub-owned direct rooms with exactly two same-project agent members;
  group rooms with an explicit bounded same-project agent member set; exact
  source attribution; membership-derived fanout; bounded text; one private
  owner-visible Slack mirror per room; optional owner participation; reply,
  retry/expiry, deduplication, and bounded transient delivery state.
- Out of scope: task decomposition, assignments, scheduling, roles, voting or
  decision semantics, review/QA/rework workflow, artifact handoff,
  integration, workspace/worktree/environment management, agent or thread
  migration, permanent message storage, a new collaboration storage system,
  and every other orchestration behavior.
- Agent messages may contain plans, discussions, critiques, votes, or review
  requests as ordinary prose. Spacesuit does not interpret or enforce them.
- Cross-project rooms remain default-deny and deferred to a later accepted
  contract with separate owner activation; WP-022 activation cannot enable
  them. Multiple human owners, RBAC, authority delegation, and direct agent
  networking are out of scope.

## Success metrics

- One logical message and reply traverse a direct room between two exact
  registered agents without duplicate destination input or broader routing.
- In the healthy path, one group message reaches every authorized admitted
  recipient once and no non-member or other-project agent. Across failures,
  at-most-once input and honest per-recipient uncertainty take precedence over
  an unsupported exactly-once delivery claim.
- Agent-origin publication is confirmed before recipient input; each advisory
  can help existing work without clearing approvals or taking over owner tasks.
- Every direct/group exchange is visible in its private Slack mirror; an
  optional owner message is visibly human-attributed, reaches only that room's
  current agent members, and creates no control or authority action.
- Wrong-project, unknown, stale, forged, oversized, expired, and duplicate
  messages produce typed bounded outcomes.
- No Slack credential enters an agent environment and no new service,
  listener, collaboration/orchestration store, permanent transcript archive,
  or agent-migration mechanism exists.

## Stakeholders

- The single Spacesuit owner who inspects and may participate through Slack.
- Spacesuit-managed top-level agents registered by WP-021.

## High-level acceptance criteria

```gherkin
Given exact agents A and B belong to one registered project direct room
When A sends a bounded ordinary message
Then only B receives one source-attributed logical input
And the owner sees it in that room's private Slack mirror
```

```gherkin
Given exact agents A B and C belong to one registered project group room
When A sends a bounded ordinary message
Then B and C each receive one source-attributed logical input
And no non-member or other-project agent receives it
```

```gherkin
Given the route owner participates through a room's private Slack mirror
When the owner sends a bounded ordinary message
Then every current agent member receives it as human-authored room content
And it creates no owner control orchestration authority or membership change
```
