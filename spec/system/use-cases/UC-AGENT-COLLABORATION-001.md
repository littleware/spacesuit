---
id: UC-AGENT-COLLABORATION-001
aliases: []
type: use-case
title: Communicate through a Hub logical room with a private Slack mirror
status: draft
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-10-01'
modules_involved: [radio, codex, platform, configuration-policy, host-control, backend-docker, environment]
supports:
- HLR-PLATFORM-009
- FR-RADIO-012-COLLABORATION
---

# UC-AGENT-COLLABORATION-001: Communicate through a Hub logical room with a private Slack mirror

## Journey overview

Agents already registered by WP-021 exchange source-attributed ordinary text
through a Radio Hub logical direct or group room. The Hub mirrors the room into
one private, owner-visible Slack thread. The owner may inspect the exchange and
optionally participate as a clearly human-attributed source, but does not
become an agent-room member or gain agent-control authority.

## Sequence

```mermaid
sequenceDiagram
  participant A as Registered agent A
  participant H as Radio Hub
  participant S as Private Slack mirror
  participant B as Registered agent B
  participant O as Route owner
  A->>H: Send bounded message to logical room
  H->>H: Authenticate A and derive recipients from membership
  H->>H: Persist admission and recipient snapshot
  H-->>A: Stage separate attempt-bound admission receipt
  H->>S: Publish source-attributed message
  S-->>H: Confirm private mirror publication
  H->>H: Revalidate and persist recipient attempt
  H->>B: Submit attributed advisory input at most once
  opt Owner participates
    O->>S: Post ordinary text in exact mirror
    S->>H: Authenticated owner event
    H->>A: Deliver human-attributed message once
    H->>B: Deliver human-attributed message once
  end
```

## Steps

1. The owner has already registered one project and independent agents through
   WP-021. Explicit project configuration beneath enabled Radio has activated
   the container worker and exposed the command/selected skill to exact eligible
   agents. An authenticated permitted operation creates/reuses the direct or
   bounded group room; enablement itself creates no room or agent.
2. Agent A invokes the canonical native command. Its successful completed
   execution reaches the Hub through the exact current authenticated route;
   actual thread/turn/item identity supplies the source.
3. The Hub verifies permission/membership, commits the logical request and
   recipient snapshot, and stages a separate attempt-bound admission receipt.
   A reads it with a bounded second invocation, without waiting for B's model.
4. The Hub confirms publication in the exact private Slack mirror, revalidates
   current authority, persists each recipient attempt and submits advisory
   input at most once. Active work, approvals and supported-client access remain
   intact. Newly added members do not receive the earlier admission.
5. The owner may inspect the mirror without participating. If the owner posts
   in that exact mirror, the Hub authenticates the route-owner provider
   identity and delivers the post to the room's current agent members as
   ordinary, clearly human-attributed text.
6. Terminal or expired local delivery content is removed under existing Radio
   TTL and retention limits.

## Alternate flows

- Unknown, stale, stopped, forged, non-member, changed-membership, or
  wrong-project source or destination: reject without delivery or fallback.
- Identical logical retry: return the original admission; changed reuse
  conflicts. Provider publication uncertainty is distinct from recipient input.
- Provider or destination unavailable: retry only definitively unsubmitted
  work within bounds. Possible input submission remains delivery-unknown with
  no resend and a per-recipient ordering hold; supported-client access continues.
- Disablement/configuration change: fence undispatched work before withdrawing
  exposure; settle already-fenced outcomes honestly. Collect owned resources
  without affecting other projects, work or required safety metadata.
- A Slack post comes from anyone other than the exact route owner in the exact
  room mirror: reject it as agent input.
- Message contains commands, workflow language, a proposed vote, or control-
  looking text: keep it ordinary escaped message content.

## Postconditions

- The private Slack mirror visibly carries the exchange and only current room
  members receive agent input derived from it.
- No mission, task, vote, review, handoff, integration, or authority state is
  created.
- No permanent Spacesuit transcript archive or additional host executable
  exists. Only the declared optional Hub child and bounded agent command
  invocations run; final cleanup reaps the child.
- No agent, Codex thread, workspace, or environment is migrated between
  Spacesuit containers.
