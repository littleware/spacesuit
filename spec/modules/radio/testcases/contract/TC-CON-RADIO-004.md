---
id: TC-CON-RADIO-004
aliases: []
type: testcase
level: contract
title: Preserve exact logical-room membership, routing, mirrors, and bounds
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-08-29'
verifies:
- FR-RADIO-012-COLLABORATION
- NFR-PLATFORM-REL-003
- IFC-RADIO-PROVIDER-001
- IFC-RADIO-AGENT-DRIVER-001
- IFC-ENVIRONMENT-RADIO-SESSION-001
spec_refs: [SPEC-RADIO-004-AGENT-COLLABORATION]
use_case_refs: [UC-AGENT-COLLABORATION-001]
automated_by: []
---

# TC-CON-RADIO-004: Preserve exact logical-room membership, routing, mirrors, and bounds

## Contract under test

- The WP-022 `LogicalRoom`, `ProviderRoomMirror`, and
  `AgentMessageEnvelope` records over `IFC-RADIO-PROVIDER-001`,
  `IFC-RADIO-AGENT-DRIVER-001`, and
  `IFC-ENVIRONMENT-RADIO-SESSION-001`.

## Preconditions

- Canonical direct-room, group-room, optional owner-source, membership-change,
  mirror, retry, expiry, and invalid-cross-project fixtures exist.

## Steps

1. Round-trip a direct room with exactly two same-project agent members, a
   bounded group room with explicit same-project agent members, and one opaque
   private-provider mirror attachment. Reject zero/one-member direct rooms,
   duplicate members, over-bound group membership, provider-selected members,
   and cross-project membership.
2. Cross room, project, membership generation, source kind, source agent or
   owner principal, source environment/app-server/thread/generation, mirror
   attachment, logical message ID, expiry, body digest, and per-recipient
   disposition in otherwise valid envelopes.
3. Exercise minimum/maximum text, group membership, queue, retry, expiry, and
   per-recipient fanout bounds. Verify an agent source targets every other
   current member once and an authenticated owner source targets every current
   agent member once.
4. Duplicate, reorder, delay, change, expire, and replay messages across Hub,
   provider, environment-session, and recipient restarts. Change membership
   between acceptance and undispatched delivery and require exact
   revalidation, never stale-member or fallback delivery.
5. Remove/recreate a Slack mirror and prove the opaque provider attachment can
   change only through exact owner-authorized reattachment while room identity
   and membership remain unchanged and no transcript is reconstructed.
6. Verify the frozen records have no task, role, assignment, dependency, vote,
   ballot, quorum, decision, review, QA, rework, handoff, artifact, workspace,
   integration, lifecycle, migration, or authority fields.

## Expected results

- One valid logical message has one exact room and current membership
  generation and causes at most one input per exact authorized recipient.
- Provider mirror identity never selects room membership, agent identity,
  recipient, project, or authority. Optional owner participation remains a
  distinct authenticated human source, not an agent member or control.
- Crossed, stale, forged, changed, non-member, wrong-mirror, cross-project,
  over-bound, and expired messages fail with typed per-recipient results and no
  fallback.
- Restart uses only existing bounded Hub metadata and transport state;
  terminal and expired content is removed and no collaboration database,
  permanent transcript archive, orchestration state, or migration appears.

## Test data

- Canonical and invalid logical rooms, membership generations, mirrors, agent
  and owner sources, direct/group fanout sets, crossed identities, boundary
  sizes, duplicates/reorders, restart points, and TTLs.

## Evidence / observability

- Schema round trips, per-recipient fanout and idempotency matrix, mirror
  non-authority proof, human-source discrimination, membership-change traces,
  cross-project rejections, retention cleanup, and prohibited-field scans.
