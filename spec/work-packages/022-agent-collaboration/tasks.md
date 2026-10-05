---
type: feature-tasks
feature_id: '022'
title: Implement and qualify provider-owned communication
status: draft
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-10-04'
plan_ref: spec/work-packages/022-agent-collaboration/plan.md
---

# Tasks: Provider-owned communication

The owner authorized full implementation of PR #169's updated WP-022 on
2026-10-04. Companion channels, the lobby, tool-output notification and soft
closure are selected. Lists are future issue #173. These tasks replace the
former room/mirror/delivery engine; historical evidence stays dated and G11
remains unaccepted.

### T001 - Freeze and validate the accepted replacement contract

- Depends on: []
- Impacts:
  - Requirements: [HLR-PLATFORM-009, FR-RADIO-012-COLLABORATION, FR-CONFIGURATION-POLICY-007-RADIO, FR-ENVIRONMENT-005-RADIO-SESSION]
  - Specs: [SPEC-RADIO-004-AGENT-COLLABORATION, SPEC-CODEX-002-CONTROL, SPEC-ENVIRONMENT-005-RADIO-SESSION]
  - Interfaces: [IFC-RADIO-PROVIDER-001, IFC-RADIO-AGENT-DRIVER-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-CONFIGURATION-POLICY-PLAN-001]
  - Tests: [TC-CON-RADIO-004, TC-SEC-RADIO-005, TC-ACC-RADIO-004]
- Steps:
  1. Record the accepted companion/lobby/discussion placement, native tool-output
     notification and owner-approved soft closure; link future Lists issue #173.
  2. Retain qualified source/challenge/provider primitives and complete the
     bounded native notification/lifecycle screen. Record limitations honestly.
  3. Reconcile directly affected requirements, design, closed schemas, interfaces
     and testcase intents, including setup, notifications, retirement and limits.
  4. Run focused checks and trusted full validation before production edits.
- Definition of done:
  - Choices are concrete, primitive feasibility is evidenced, current direct
    contracts agree, and trusted full validation passes. Product proof remains
    explicitly assigned to T002/T003.
- Status: complete for the 2026-10-04 accepted amendment.
- Evidence: research.md records previous provider/source qualification and the
  current tool-output/lifecycle screen. Trusted full validation of the final
  amendment passed with exit 0 in 341848 ms; exact source and trust inputs are
  recorded there. The previous 2026-10-03 pass covers the preceding candidate.
- Implementation: no replacement production code is part of T001.

### T002 - Replace the implementation

- Depends on: [T001]
- Impacts:
  - Requirements: [FR-RADIO-012-COLLABORATION, FR-CONFIGURATION-POLICY-007-RADIO, FR-ENVIRONMENT-005-RADIO-SESSION]
  - Specs: [SPEC-RADIO-004-AGENT-COLLABORATION, SPEC-CODEX-002-CONTROL, SPEC-ENVIRONMENT-005-RADIO-SESSION]
  - Interfaces: [IFC-RADIO-PROVIDER-001, IFC-RADIO-AGENT-DRIVER-001, IFC-ENVIRONMENT-RADIO-SESSION-001, IFC-CONFIGURATION-POLICY-PLAN-001]
  - Tests: [TC-CON-RADIO-004, TC-SEC-RADIO-005, TC-CON-ENVIRONMENT-002]
- Steps:
  1. Update closed DTOs, settings and direct consumers. Reuse the provider client;
     measure the real linked worker/helper early against the current contract.
     Report worker size without a separate cap, per owner direction on 2026-10-04.
  2. Provision exact owned companion/lobby bindings; implement the five
     operations, native pages, author/root checks and honest provider outcomes.
  3. Implement challenged request/result interaction, source attribution,
     current-context replay protection and exact bounded file cleanup.
  4. Observe enabled registered native environments independently of Slack
     attachments. Resolve targets and notify via empty-input toolOutput without
     interrupting active work, resolving approvals or creating user messages.
  5. Implement creator-owned discussion closure from native archive/delete and
     bounded outage reconciliation. Preserve provider history and other tasks.
  6. Preserve Controller deployment/cleanup, ordinary Radio and old owned data.
     Replace the active room/delivery engine rather than keeping a second path.
  7. Update the skill, setup disclosure, manifest and diagnostics; complete
     targeted contract/security/fault checks and record actual resource results.
- Definition of done:
  - Five usable operations, correct native notification and retirement, one
    policy owner, provider-owned history, bounded failures and correct authority.
    Ordinary task conversations, client access and pending approvals survive.
- Status: implementation complete. Final installed cleanup passes its
  five-second bound in two repetitions. The actual workspace manifest, installed
  useful pair/group/owner exchanges, native notifications, project denials and
  creator archive/delete closure are proved for the bounded owned fixtures.
  Both native payload/resource cells and Windows package lifecycle pass. The
  current report records the two installed fixes and distinguishes these passes
  from T003's remaining fault, lifecycle and manual qualification cells.

### T003 - Qualify installed behavior and submit G11 evidence

- Depends on: [T002]
- Impacts:
  - Requirements: [HLR-PLATFORM-009, FR-RADIO-012-COLLABORATION, FR-CONFIGURATION-POLICY-007-RADIO, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
  - Specs: [SPEC-RADIO-004-AGENT-COLLABORATION]
  - Tests: [TC-ACC-RADIO-004, TC-CON-RADIO-004, TC-SEC-RADIO-005]
- Steps:
  1. Run complete package contract/security tests, affected native Windows/Linux
     workspace tests, formatting and strict Clippy.
  2. Prove useful A/B and group exchanges, owner contribution, native-only
     discovery, notification, direct-conversation separation and project denial.
  3. Prove hot lifecycle with busy tasks, other clients and pending approval;
     archive/delete closure and recovery; uncertain writes/input, paging and
     worker/Hub/session failure; and unchanged ordinary Radio.
  4. Measure both Linux payload targets and the claimed installed host/client
     cells. Keep owner-deferred physical MacBook and independent Slack actors
     explicit until executed.
  5. Record concise case verdicts, commands/revisions and resource measurements
     in the existing report; update the same PR with reviewable current evidence.
- Definition of done:
  - All required current journeys have visible results and G11 has complete
    reviewable evidence. Unproven/manual cells are not passes; owner accepts gates.
- Status: partially qualified. Current Windows/Linux automated checks, both
  native payload/resource cells, Windows packaging and the installed subsets in
  the result report are complete. The per-case table explicitly retains missing
  shared-service fault/uncertainty, exact lifecycle/client and privacy checks,
  plus the owner-deferred physical MacBook and independent Slack actors. G11
  remains unaccepted; no unexecuted cell is treated as a pass.
