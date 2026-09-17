---
type: feature-tasks
feature_id: '022'
title: Optional agent collaboration
status: draft
owners: ['@emyhrer']
created: '2026-08-24'
updated: '2026-09-17'
plan_ref: spec/work-packages/022-agent-collaboration/plan.md
---

# Tasks: Optional agent collaboration

The package delivers implemented behavior and G11 evidence. The decisions in
spec.md, decision status D1-D6 in plan.md, and referenced requirement/test artifacts
are authoritative; this checklist does not repeat them.

### T001 - Freeze implementation design and contracts

- Depends on: []
- Impacts:
  - Requirements: [HLR-PLATFORM-009, FR-RADIO-012-COLLABORATION, FR-CONFIGURATION-POLICY-007-RADIO]
  - Specs: [SPEC-RADIO-004-AGENT-COLLABORATION]
  - Interfaces: [IFC-RADIO-PROVIDER-001, IFC-RADIO-AGENT-DRIVER-001, IFC-ENVIRONMENT-RADIO-SESSION-001]
  - Tests: [TC-ACC-RADIO-004, TC-CON-RADIO-004, TC-SEC-RADIO-005]
- Steps:
  1. Confirm accepted WP-021/G10 and separate WP-022 activation before
     implementation. Inventory existing configuration, context, registry,
     runtime lifecycle, release packaging, provider and driver capabilities.
  2. Resolve D1-D4 with concrete schemas, ownership, activation/cleanup behavior,
     numeric bounds, and supported-target footprint budgets.
     Use research.md for the intended D1 worker/payload boundary and bounded
     qualification screen. Measure the installation, default-image integration,
     active runtime and cleanup footprints; prove two-project sharing,
     interrupted activation/recovery and compatible replacement. Map its
     D1-A01-D1-A18 scenarios into the existing direct test intents. Recording
     the design does not complete D1.
  3. Carry D5's selected mechanism and evidence into the frozen contracts:
     selected skill/native command, runtime-attributed completed execution,
     separate admission receipt and stock current-turn advisory input. The
     2026-09-16 screen resolves feasibility through real Radio/session code;
     it does not implement the collaboration adapter or complete T001.
     Preserve the delivery, uncertainty and client-access rules in plan.md.
     Do not use the rejected upstream auto-dispatch queue, add MCP or require
     upstream changes. Keep the required production fault/lifecycle cases in
     T002/T003 and preserve ordinary owner-message/job semantics in D6.
  4. Resolve D6 and publish only necessary versioned contract/schema changes.
     Synchronize direct requirement, design, architecture, configuration,
     release, security, test and G11 artifacts with the selected mechanism.
  5. Run canonical validation, inspect semantic consistency, and confirm every
     accepted requirement has implementation scope and acceptance intent.
- Definition of done:
  - D1-D6 are closed, requirements and numeric limits are unambiguous,
    required interfaces are frozen, feasibility is demonstrated, and T002 is
    eligible. Draft audit/validation alone does not complete this task.

### T002 - Implement the bundled collaboration plugin

- Depends on: [T001]
- Impacts:
  - Requirements: [FR-RADIO-012-COLLABORATION, FR-CONFIGURATION-POLICY-007-RADIO]
  - Specs: [SPEC-RADIO-004-AGENT-COLLABORATION]
  - Interfaces: [IFC-RADIO-PROVIDER-001, IFC-RADIO-AGENT-DRIVER-001, IFC-ENVIRONMENT-RADIO-SESSION-001]
  - Tests: [TC-ACC-RADIO-004, TC-CON-RADIO-004, TC-SEC-RADIO-005]
- Steps:
  1. Package the plugin outside default images; implement minimal integration,
     effective configuration, compatibility checks and automatic activation.
     Establish the disabled/no-effects boundary first.
  2. Implement selected instructions/context, exact participant discovery and
     configured authenticated room create/reuse/membership/close operations.
  3. Implement source-attributed direct/reply/group messaging, current-recipient
     authorization, bounded queues and durable per-recipient delivery outcomes.
     Implement the selected native protocol/receipt handling and distinct
     advisory-input adapter, including writer/expiry fences, accepted recipient
     snapshots, FIFO holds and attempt-before-send recovery. Preserve pending
     approvals and existing owner-job tracking.
  4. Implement the common provider contract through Slack: private mirrors,
     publication ordering, attributed owner input, unsupported capabilities,
     and bounded visibility/recovery behavior.
  5. Implement message and room expiry, traffic/churn limits, configuration
     revocation, plugin deactivation, ownership-proven resource collection,
     restart/upgrade recovery and re-enablement.
  6. Run meaningful focused Rust/contract/security tests against these boundaries
     and map actual automation to the direct test intents.
- Definition of done:
  - Every accepted behavior is implemented within the frozen footprint,
    identity, provider, lifecycle and authority contracts, including useful
    communication and automatic cleanup without separate user installation.

### T003 - Qualify the product and submit G11

- Depends on: [T002]
- Impacts:
  - Requirements: [HLR-PLATFORM-009, FR-RADIO-012-COLLABORATION, FR-CONFIGURATION-POLICY-007-RADIO, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
  - Specs: [SPEC-RADIO-004-AGENT-COLLABORATION]
  - Tests: [TC-ACC-RADIO-004, TC-CON-RADIO-004, TC-SEC-RADIO-005]
- Steps:
  1. Execute all three direct test intents on the changed supported release,
     host and runtime cells, including live Slack and real recipient input.
  2. Demonstrate useful advisory exchanges under different project definitions;
     verify owner visibility/input and agent-presented unresolved disagreement.
  3. Qualify installed bundle/default-image boundaries, configuration-only
     activation, mixed-project isolation, failure/upgrade recovery, and final
     resource reclamation. Include all deterministic crash/race and misuse cases.
  4. Run full canonical validation and required product checks. Record one
     concise WP-022/G11 report with exact versions/commands, outcomes, measured
     bounds, automation links, and any failed or unproven required case.
- Definition of done:
  - G11 has reviewable evidence for all requirements and useful outcomes.
    Missing live or supported-host evidence remains explicitly unproven;
    no transport-only success or schema check substitutes for product acceptance.
