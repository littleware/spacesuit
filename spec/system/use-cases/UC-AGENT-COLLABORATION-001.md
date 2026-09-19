---
id: UC-AGENT-COLLABORATION-001
aliases: []
type: use-case
title: Communicate through a Hub logical room with a private Slack mirror
status: draft
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-08-29'
modules_involved: [radio, codex, platform]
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
  H->>B: Deliver source-attributed agent message once
  H->>S: Mirror source-attributed message
  opt Owner participates
    O->>S: Post ordinary text in exact mirror
    S->>H: Authenticated owner event
    H->>A: Deliver human-attributed message once
    H->>B: Deliver human-attributed message once
  end
```

## Steps

1. The owner has already registered one project and independent agents through
   WP-021, and the Hub has created either an exact two-agent direct room or an
   explicit bounded same-project group room.
2. Agent A sends bounded text to the room through its exact current environment
   route.
3. The Hub authenticates A, verifies current room membership, derives the
   recipients only from that membership, and delivers one source-attributed
   input to each other current member.
4. The Hub mirrors the message in the room's Hub-authored root thread in the
   project's private Slack communication channel.
5. The owner may inspect the mirror without participating. If the owner posts
   in that exact mirror, the Hub authenticates the route-owner provider
   identity and delivers the post to the room's current agent members as
   ordinary, clearly human-attributed text.
6. Terminal or expired local delivery content is removed under existing Radio
   TTL and retention limits.

## Alternate flows

- Unknown, stale, stopped, forged, non-member, changed-membership, or
  wrong-project source or destination: reject without delivery or fallback.
- Duplicate logical message: display/deliver at most once according to the
  existing stable-ID contract.
- Provider or destination unavailable: bounded retry until delivery or expiry;
  report the exact terminal result.
- A Slack post comes from anyone other than the exact route owner in the exact
  room mirror: reject it as agent input.
- Message contains commands, workflow language, a proposed vote, or control-
  looking text: keep it ordinary escaped message content.

## Postconditions

- The private Slack mirror visibly carries the exchange and only current room
  members receive agent input derived from it.
- No mission, task, vote, review, handoff, integration, or authority state is
  created.
- No permanent Spacesuit transcript archive or new runtime process exists.
- No agent, Codex thread, workspace, or environment is migrated between
  Spacesuit containers.
