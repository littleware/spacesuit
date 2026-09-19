---
id: TC-ACC-RADIO-004
aliases: []
type: testcase
level: acceptance
title: Exchange direct, group, and optional owner messages through Hub rooms
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-08-29'
verifies:
- HLR-PLATFORM-009
- FR-RADIO-012-COLLABORATION
- NFR-PLATFORM-REL-003
spec_refs: [SPEC-RADIO-004-AGENT-COLLABORATION]
use_case_refs: [UC-AGENT-COLLABORATION-001]
automated_by: []
---

# TC-ACC-RADIO-004: Exchange direct, group, and optional owner messages through Hub rooms

## Preconditions

- WP-021/G10 is accepted and WP-022 is activated.
- One registered project has at least three current independently addressable
  agents, authenticated environment Radio sessions, one Hub-owned two-agent
  direct room, one Hub-owned selected-member group room, and one private Slack
  communication channel containing the Hub-authored mirror thread for each
  room. A second project and non-owner Slack principal are available as
  negative controls.

## Steps

1. Agent A sends a unique bounded text message to the direct room containing
   exact members A and B through the documented agent-message operation.
2. Confirm the Hub derives B from current room membership, only B receives one
   source-attributed logical input, and the exact private Slack mirror visibly
   attributes A. Have B reply in the same room and confirm only A receives it.
3. Agent A sends a unique bounded text message to a group room containing exact
   members A, B, and C. Confirm B and C each receive one source-attributed input,
   A receives no echo, and no non-member or other-project agent receives it.
4. From the exact route-owner Slack principal, post a bounded ordinary message
   in that group room's mirror. Confirm A, B, and C each receive one clearly
   human-attributed input. Confirm the owner is not added as an agent member and
   no owner control, membership, or authority mutation occurs.
5. Attempt the same mirror post from the non-owner principal and from another
   room/project thread; require visible closed rejection and zero agent input.
6. Restart the Hub between acceptance and per-recipient delivery, reconnect
   one environment session, and repeat one message without duplicate or crossed
   recipient input.
7. Send text describing a plan, assignment, vote, review, QA, rework, and
   handoff and confirm it stays ordinary content with no workflow state,
   special control, tally, or delivery rule.
8. Let a message expire during a bounded outage and verify the typed terminal
   per-recipient result and transient-content cleanup. Attempt a cross-project
   room and recipient and verify WP-022 has no operation that enables either.

## Expected results

- Hub-owned direct and group rooms carry messages with exact source
  attribution, current membership-derived recipients, per-recipient
  idempotency, and one owner-visible private Slack mirror per room.
- Optional owner participation is clearly human-attributed and reaches only
  current room agent members; it creates no control or membership authority.
- Restart/outage behavior is bounded and terminal/expired local content is
  removed.
- Cross-project delivery remains default-deny. No mission, task, assignment,
  vote, review, QA, rework, handoff, integration, workspace, migration,
  collaboration storage system, or authority state exists.

## Test data

- Stable and duplicate room/member labels; direct and group membership
  generations; owner and wrong-owner Slack principals; exact and crossed
  mirror attachments; duplicate/reordered messages; Hub/session restarts;
  provider outages; content at size/TTL bounds; and a second project.

## Evidence / observability

- Redacted room/membership/source/recipient traces, private-mirror receipts,
  human-participation attribution, per-recipient delivery counts, restart and
  expiry outcomes, transient-state cleanup, cross-project rejection, and
  zero-orchestration/migration/store inspection without message content.
