---
type: feature-tasks
feature_id: '022'
title: Logical agent rooms with private Slack mirrors
status: draft
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-08-29'
plan_ref: spec/work-packages/022-agent-collaboration/plan.md
---

# Tasks: Logical agent rooms with private Slack mirrors

## T001 - Freeze the logical-room message path

- Depends on: []
- Impacts:
  - Requirements: [HLR-PLATFORM-009, FR-RADIO-012-COLLABORATION]
  - Specs: [SPEC-RADIO-004-AGENT-COLLABORATION]
  - Interfaces: [IFC-RADIO-PROVIDER-001, IFC-RADIO-AGENT-DRIVER-001, IFC-ENVIRONMENT-RADIO-SESSION-001]
  - Tests: [TC-ACC-RADIO-004, TC-CON-RADIO-004, TC-SEC-RADIO-005]
- Steps:
  1. Confirm WP-021/G10 and separate owner activation.
  2. Source-review the pinned app-server and freeze provider-neutral direct and
     group room records, explicit membership and generation bounds, and one
     bounded send/receive operation for an exact agent route or exact
     route-owner provider identity, with no orchestration semantics.
  3. Keep cross-project rooms default-deny and outside WP-022 activation.
  4. Exclude any agent, Codex thread, workspace, or environment migration.
- Done when: the contract identifies room, project, exact membership, source,
  message, expiry, and result without adding task, role, vote, or workflow
  state, migration, or provider-authoritative identity.

## T002 - Implement Hub rooms and Slack mirrors

- Depends on: [T001]
- Impacts:
  - Requirements: [FR-RADIO-012-COLLABORATION]
  - Specs: [SPEC-RADIO-004-AGENT-COLLABORATION]
  - Interfaces: [IFC-RADIO-PROVIDER-001, IFC-RADIO-AGENT-DRIVER-001, IFC-ENVIRONMENT-RADIO-SESSION-001]
  - Tests: [TC-CON-RADIO-004, TC-SEC-RADIO-005]
- Steps:
  1. Reuse the existing Rust Radio Hub to create exact same-project direct and
     selected-member group rooms and validate every source against current
     room membership.
  2. Derive recipients from Hub-owned membership and deliver one logical input
     to each authorized recipient, including replies, without fallback.
  3. Attach each room to one Hub-authored root thread in the project's
     owner-visible private Slack communication channel.
  4. Permit the exact route owner to optionally post in that mirror, attribute
     the source as human, and deliver the ordinary content to current room
     agents without changing membership or authority.
  5. Reuse bounded TTL delivery storage only as needed for retry/restart, then
     remove terminal or expired content.
- Done when: exact direct and group members exchange ordinary messages with no
  crossed project, non-member or duplicate destination input, credential
  projection, provider-owned routing identity, or new runtime process.

## T003 - Qualify and submit G11

- Depends on: [T002]
- Impacts:
  - Requirements: [HLR-PLATFORM-009, FR-RADIO-012-COLLABORATION, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
  - Specs: [SPEC-RADIO-004-AGENT-COLLABORATION]
  - Tests: [TC-ACC-RADIO-004, TC-CON-RADIO-004, TC-SEC-RADIO-005]
- Steps:
  1. Run focused Rust, live Slack direct/group, mirror recovery, retry/restart,
     optional-owner, room-membership, identity, cross-project-denial,
     no-migration, retention, and security checks on the changed supported-host
     cells.
  2. Confirm there is no orchestration state or permanent transcript store and
     publish one concise package report.
- Done when: G11 has reviewable evidence for communication only.
