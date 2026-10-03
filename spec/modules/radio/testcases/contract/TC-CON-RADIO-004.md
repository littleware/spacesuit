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
updated: '2026-10-03'
verifies:
- FR-RADIO-012-COLLABORATION
- FR-CONFIGURATION-POLICY-007-RADIO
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

- T001 has frozen the wire schemas, exact error outcomes, numeric limits and
  supported target/compatibility cells. Canonical room, source, membership,
  mirror, receipt, expiry and invalid-cross-project fixtures exist, with
  deterministic clocks and injection at durable/transport boundaries.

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
6. Check the closed room/message schemas against their allowed data and
   operations. Room lifecycle/deployment/recovery metadata is bounded and owned
   by existing components; message text cannot express a runtime control,
   approval, task assignment or membership operation.
7. Update Codex and replace the app-server/session for the same registered task.
   Preserve its discovery ID, direct/group room membership, request outcomes,
   receipt access, traffic budget and FIFO ordering. Dispatch queued or definitely
   unsubmitted input to the task's current agent without process-generation
   membership comparisons. A distinct task in the same environment remains a
   non-member. Accepted and uncertain attempts are never replayed.
8. Lose an attachment-removal response after receipt deletion, then recover its
   existing pending cleanup through a fresh v3 session. Also qualify a retained
   absent-receipt record using the unmodified Hub and updated endpoint. Crossed
   identity, invalid root and unsafe entry failures must leave cleanup pending.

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
- A confirmed removal or valid exact-path absence settles only that receipt's
  cleanup record. An unavailable or unsafe session stays visibly pending; neither
  recovery nor upgrade dispatches the associated agent input again.

## Test data

- Canonical and invalid logical rooms, membership generations, mirrors, agent
  and owner sources, direct/group fanout sets, crossed identities, boundary
  sizes, duplicates/reorders, restart points, and TTLs.

## Evidence / observability

- Schema round trips, per-recipient fanout and idempotency matrix, mirror
  non-authority proof, human-source discrimination, membership-change traces,
  cross-project rejections, retention cleanup, boundary failure dispositions
  and exact schema validation.

## Worker, admission and recovery matrix (issue #91 mapping)

| Cases | Fault/action | Required contract result |
| --- | --- | --- |
| D1-A04, D1-A10 | Concurrent activation; worker exit/hang, malformed/oversized reply, closed pipe or saturated queue. | Demand derives from effective registrations; one authoritative worker; no uncommitted effects; bounded fairness, deadlines/backoff and ordinary Hub/admin/Radio progress. |
| D1-A11 | Crash at activation intent, transfer/publication, state commit, receipt stage, provider publication, attempt persistence and acknowledgement. | Owned staging is collectible; acknowledged admissions/outcomes survive; repeated events/identical requests reuse admission; changed reuse conflicts; possible submissions are not resent. Test exact verified receipt restaging and conflicting-byte rejection. |
| D1-A12 | Revoke/change configuration or membership after snapshot, before commit and before dispatch. | Stale generation/revision cannot commit/send; admitted recipients never expand; removed recipients lose undispatched work; already-fenced effects settle honestly. |
| D1-A13 | Lose input acknowledgement; restart worker/Hub/session; update Codex; expire content; disable/re-enable; submit later input to that task. | No resend or overtaking; bounded task delivery-unknown guard survives independently of content and process replacement. Time, reconnect, lease changes and text matches do not clear it. Exact settlement or authoritative task/environment deletion may; other recipients and client access stay available. |
| D1-A14 | Stage compatible replacement; fail transfer, handshake, switch, cleanup and state-format transition. | At most one authoritative child; preserved admissions, holds and effective permissions; bounded retained generations; only explicitly qualified rollback; incompatible readers fail unavailable without downgrade or state loss. |
| D1-A05, D1-A06, D1-A07, D1-A16 | Disable/re-enable, interrupt cleanup, retire/replace environments. | Immediate authority fencing independent of files, resumable ownership-proven collection, no stale generation revival and exact per-participant readiness. |

Cross actual execution source, route/thread/turn/item, command grammar, nonce,
logical ID/digest/deadline and receipt identity. A command exit, marker or
successful transport alone is insufficient. Admission, publication, recipient
input and model completion remain distinct. Verify mirror uncertainty cannot
dispatch agent input, approvals remain pending, and owner-job tracking/private
output are not taken over by the advisory driver operation.
