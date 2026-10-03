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
updated: '2026-10-02'
verifies:
- HLR-PLATFORM-009
- FR-RADIO-012-COLLABORATION
- FR-CONFIGURATION-POLICY-007-RADIO
- NFR-PLATFORM-REL-003
spec_refs: [SPEC-RADIO-004-AGENT-COLLABORATION]
use_case_refs: [UC-AGENT-COLLABORATION-001]
automated_by: []
---

# TC-ACC-RADIO-004: Exchange direct, group, and optional owner messages through Hub rooms

## Preconditions

- The owner activated WP-022 implementation on 2026-10-01 without G10/T001
  sequencing. Exact protocol/target/footprint bounds are frozen before claiming
  acceptance. Run supported installed
  release/host/backend cells for both Linux payload architectures; unqualified
  cells stay explicit. This draft claims none passed.
- One registered project has at least three current independently addressable
  agents, authenticated environment Radio sessions, one Hub-owned two-agent
  direct room, one Hub-owned selected-member group room, and one private Slack
  communication channel containing the Hub-authored mirror thread for each
  room. A second project and non-owner Slack principal are available as
  negative controls.

## Steps

1. Give agent B an existing useful coding task. Agent A uses the selected skill
   and actual native command to send one bounded piece of advice in the direct
   room with exact members A and B, then consumes its separate admission receipt.
2. Confirm the Hub derives B from current room membership, only B receives one
   source-attributed logical input, and the exact private Slack mirror visibly
   attributes A before recipient dispatch. Verify B can use the advice in its
   ongoing task, preserving its task/history, and explicitly reply to A. Record
   admission, mirror publication, input acceptance and useful model outcome
   separately; a successful API response is not the last of these.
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

## Installed lifecycle acceptance (issue #91 mapping)

Use the numeric limits and exact errors frozen by T001. Each row is a required
Given/When/Then case; the D1-A labels are issue-local references, not artifact IDs.

| Cases | Given / when | Required observable result |
| --- | --- | --- |
| D1-A01 | Inspect a normal installation/default binaries and images, first with Radio off, then ordinary Radio on, without enabling collaboration. | Full installed bundle exists; exclusive code/dependencies are excluded; no collaboration runtime copies, skills, state, UI or periodic work; baseline launch/Radio journeys pass. |
| D1-A02 | Enable a valid project with existing active conversations and another connected client. | Verified target staging, one worker, exact eligible exposure and actual request/receipt on the same conversations; no extra download/build/rebuild/authentication/restart or eager agents/rooms. |
| D1-A03 | Enable one project while a neighbor remains disabled. | The neighbor gets no exposure, state, discovery or permission; copied helper/skill cannot authenticate it. |
| D1-A04 | Concurrently enable two projects, retry interrupted activation, then disable one. | One authoritative worker and deduplicated owned payloads; the second project continues under its own configuration. |
| D1-A05, D1-A06 | Disable the last project or Radio during pending work/provider loss, interrupt cleanup and restore the responsible lifecycle component. | Immediate fencing; bounded local cleanup/reaping independent of provider reconnect; unreachable allocations visibly pending then collected; installed bundle, histories and delivery guards preserved. |
| D1-A07 | Re-enable changed configuration on the same conversations and replay old commands/receipts/replies. | Fresh generation/exposure works; old authority stays revoked and uncertain delivery is neither replayed nor forgotten. |
| D1-A09 | Stage/run/remove in the actual hardened Hub and existing agent containers in each supported target cell. | Success within existing mount/UID/capability constraints; no Hub engine access or container recreation; unsupported cells fail explicitly. |
| D1-A15 | Send advisory input during active work and a pending approval while another supported client connects/reads/resumes. | Same work/history and pending decision preserved; no cancellation, approval resolution, idle barrier or disconnect requirement. |
| D1-A16 | Update Codex or replace/reconnect the agent process for an existing task; register/delete environments while enabled, including one unavailable environment. | The same task keeps its agent ID, rooms, receipts, deduplication and delivery order through updates. Current routes determine readiness/delivery. A different task never inherits membership; unavailable tasks remain visible and no false global success is reported. |
| D1-A17 | Run the direct/group/optional-owner journey above against live Slack. | Useful peer outcome, mirror-first agent publication, exact recipients/attribution, separate receipt/delivery facts, bounded room collection and preserved histories. |
| D1-A18 | Measure never-enabled, enabled-idle, bounded overload, replacement and final-cleanup states. | Every frozen installation/core/runtime/disk/latency budget holds with measured values and methods; only expressly retained material remains. |

D1-A08 and D1-A10 through D1-A14 are additionally specified in the security and
contract tests. Provider-independent fixtures do not replace live acceptance.
Retain concise redacted counts, dispositions, timing/byte/process inventories
and useful-outcome facts; no user content, raw transcript or bulk probe corpus.
