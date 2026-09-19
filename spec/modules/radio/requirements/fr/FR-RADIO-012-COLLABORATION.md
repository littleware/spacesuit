---
id: FR-RADIO-012-COLLABORATION
aliases: []
type: fr
title: Exchange bounded messages in Hub logical rooms
status: draft
module: radio
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-24'
updated: '2026-08-29'
derived_from: [HLR-PLATFORM-009]
depends_on: [FR-RADIO-008-MISSION-CONTROL, FR-RADIO-009-CONCURRENT-AGENTS, IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001, IFC-ENVIRONMENT-RADIO-SESSION-001]
applies_nfr: [NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
---

# FR-RADIO-012-COLLABORATION: Exchange bounded messages in Hub logical rooms

## Requirement statement

The installation-scoped Radio Hub SHALL provide same-project logical direct and
group rooms for current Spacesuit-managed top-level agents. A direct room SHALL
have exactly two agent members. A group room SHALL have one explicit bounded
agent member set. The Hub SHALL own room identity and membership, authenticate
an agent source from its exact project/environment/app-server/thread route,
derive recipients only from the room's current membership, and deliver one
source-attributed logical input to every authorized agent recipient through the
documented app-server driver over that recipient's authenticated environment
Radio session.

Every logical room SHALL have exactly one owner-visible mirror represented by a
Hub-authored root thread in the project's private Slack communication channel.
Provider identifiers SHALL attach the mirror to the room but SHALL NOT define
room identity, membership, source, or recipients. The route owner MAY
optionally participate through the mirror. A valid owner message SHALL be
clearly human-attributed ordinary room content delivered only to the room's
current agent members; it SHALL NOT become an agent member, owner control,
membership mutation, or grant of authority.

Cross-project communication SHALL remain default-deny and deferred. Activating
WP-022 SHALL NOT enable a cross-project room; that requires a later accepted
contract and separate owner activation. Room delivery SHALL NOT move a Codex
thread, agent, workspace, state volume, or environment.

Spacesuit SHALL treat every message body as ordinary untrusted content. It
SHALL NOT infer or implement mission, task, dependency, assignment, role,
schedule, decision, ballot, quorum, vote, review, QA, rework, handoff,
integration, lifecycle, configuration, or authority semantics from it.

Spacesuit SHALL add no collaboration storage system or permanent message
archive. Existing Hub route state MAY retain the bounded logical room record,
and existing encrypted TTL delivery state and provider cursors MAY be reused
only for retry, restart, deduplication, terminal delivery, and expiry. Terminal
or expired content SHALL be removed under the existing Radio retention
contract. Slack and Codex retain only their existing disclosed provider and
thread records; neither becomes a new Spacesuit transcript authority.

## Acceptance criteria

```gherkin
Given agents A and B are the exact members of one same-project direct room
When A sends one bounded logical message to that room
Then only B receives one source-attributed input
And the owner sees the message in the room's private Slack mirror
When B replies to that room
Then only A receives the reply once
And neither message creates orchestration or authority state
```

```gherkin
Given agents A B and C are the exact members of one same-project group room
When A sends one bounded logical message to that room
Then B and C each receive one source-attributed input
And no non-member or other-project agent receives it
And the owner sees the message in the room's private Slack mirror
```

```gherkin
Given the exact route owner sends one bounded message in a room's private Slack mirror
When the Hub authenticates the provider principal and mirror attachment
Then every current agent member receives one clearly human-attributed ordinary input
And no control authority membership or orchestration state changes
```

```gherkin
Given a room source membership project generation message identity bound or mirror attachment is invalid
When an agent provider event or owner attempts to send
Then the Hub rejects the exact message before provider publication or destination input
And it does not select another room recipient project environment or authority path
And cross-project delivery remains unavailable
```

## Data and errors

- Input: exact logical room and membership generation, authenticated agent or
  route-owner source, stable logical message ID, bounded text, created-at time,
  and expiry. Agent input carries the exact source environment route; owner
  input carries the exact provider principal and mirror attachment.
- Output: one accepted, per-recipient delivered, expired, rejected, or
  provider-failed result tied to that exact room and logical message.
- Wrong project/room/source/member, stale route or membership generation,
  changed duplicate, mirror mismatch, oversize, expiry, provider failure, and
  recipient failure use stable typed errors and no broader fallback.
- Slack tokens never enter an agent environment, message, log, diagnostic, or
  evidence record.

## Edge cases

1. Same display names with different stable agent IDs and identical room labels.
2. Duplicate, reordered, delayed, changed-digest, and expired messages.
3. Source or recipient restart, stop, replacement, membership change, or project removal.
4. Control-looking JSON, slash commands, mentions, links, bidi text, and
   orchestration language inside the ordinary body.
5. Hub restart, environment-session restart, and bounded Slack outage before terminal delivery.
6. Owner participation from the wrong Slack principal, conversation, mirror,
   or project, plus an owner message that resembles a privileged control.
7. Attempted cross-project room, recipient fallback, or agent/thread/environment migration.

## Observability evidence

- Redacted room, membership-generation, source-kind, recipient, delivery, and
  expiry facts; cross-project and non-member rejection results; per-recipient
  deduplication; mirror/authentication traces; and bounded retention cleanup.
- Evidence contains no message body, provider credential, raw provider ID,
  filename, prompt, response, or other user content.
