---
type: feature-tasks
feature_id: 009
title: Capability compilation and evidence
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-22'
plan_ref: spec/work-packages/009-capability-compilation-and-evidence/plan.md
---

# Tasks: Capability compilation and evidence

## Task list

### T001 - Confirm entry gate and package contracts
- Depends on: []
- Impacts:
  - Requirements: ["FR-CONFIGURATION-POLICY-002-PLAN", "FR-CONFIGURATION-POLICY-003-CAPABILITY", "FR-CONFIGURATION-POLICY-004-TARGETS", "FR-CONFIGURATION-POLICY-005-CHANGE", "FR-CONFIGURATION-POLICY-006-AUTHORITY", "HLR-PLATFORM-003", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-CONFIGURATION-POLICY-001-PLAN", "SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-NETWORK-CONTROL-001-ENFORCEMENT"]
  - Interfaces: ["IFC-BACKEND-DOCKER-PROVIDER-001", "IFC-KUBERNETES-TARGETS-ACCESS-001", "IFC-CONFIGURATION-POLICY-PLAN-001", "IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001"]
  - Tests: ["TC-ACC-CONFIGURATION-POLICY-001", "TC-ACC-ENVIRONMENT-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PROJECTIONS-001", "TC-CON-CONFIGURATION-POLICY-001", "TC-SEC-PLATFORM-001", "TC-SEC-PLATFORM-008", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Verify every hard work-package dependency is complete and every entry-gate report is accepted.
  2. Freeze interface fingerprints, requirement/test IDs, package cells, fixtures, and owned paths.
  3. Record any discovered planning conflict before code changes.
- Definition of done:
  - The package front door, contracts, matrix, and evidence destinations are exact and unblocked.

### T002 - Implement the typed vertical behavior
- Depends on: ["T001"]
- Impacts:
  - Requirements: ["FR-CONFIGURATION-POLICY-002-PLAN", "FR-CONFIGURATION-POLICY-003-CAPABILITY", "FR-CONFIGURATION-POLICY-004-TARGETS", "FR-CONFIGURATION-POLICY-005-CHANGE", "FR-CONFIGURATION-POLICY-006-AUTHORITY", "HLR-PLATFORM-003", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-CONFIGURATION-POLICY-001-PLAN", "SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-NETWORK-CONTROL-001-ENFORCEMENT"]
  - Interfaces: ["IFC-BACKEND-DOCKER-PROVIDER-001", "IFC-KUBERNETES-TARGETS-ACCESS-001", "IFC-CONFIGURATION-POLICY-PLAN-001", "IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001"]
  - Tests: ["TC-ACC-CONFIGURATION-POLICY-001", "TC-ACC-ENVIRONMENT-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PROJECTIONS-001", "TC-CON-CONFIGURATION-POLICY-001", "TC-SEC-PLATFORM-001", "TC-SEC-PLATFORM-008", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Create or update only the owned implementation surfaces.
  2. Use the resolved plan and typed interfaces for every module/provider interaction.
  3. Compile the restrictive runtime-security baseline, each explicit
     privilege/security-context leaf, dedicated SYS_PTRACE, and typed GPU
     grants into canonical path records and immutable component intent.
  4. Compare rootless/rootful, storage-driver, snapshotter, private-engine
     requirements, runtime-security, and GPU facts without fallback.
  5. Add structured errors, journal/ownership integration, redaction, and bounded observability.
- Definition of done:
  - The package outcome works through typed fakes and local integration fixtures with no silent fallback.

### T003 - Automate contracts negative behavior and failure recovery
- Depends on: ["T002"]
- Impacts:
  - Requirements: ["FR-CONFIGURATION-POLICY-002-PLAN", "FR-CONFIGURATION-POLICY-003-CAPABILITY", "FR-CONFIGURATION-POLICY-004-TARGETS", "FR-CONFIGURATION-POLICY-005-CHANGE", "FR-CONFIGURATION-POLICY-006-AUTHORITY", "HLR-PLATFORM-003", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-CONFIGURATION-POLICY-001-PLAN", "SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-NETWORK-CONTROL-001-ENFORCEMENT"]
  - Interfaces: ["IFC-BACKEND-DOCKER-PROVIDER-001", "IFC-KUBERNETES-TARGETS-ACCESS-001", "IFC-CONFIGURATION-POLICY-PLAN-001", "IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001"]
  - Tests: ["TC-ACC-CONFIGURATION-POLICY-001", "TC-ACC-ENVIRONMENT-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PROJECTIONS-001", "TC-CON-CONFIGURATION-POLICY-001", "TC-SEC-PLATFORM-001", "TC-SEC-PLATFORM-008", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Implement only the direct package-local TESTCASE automation obligations
     and their contract fixtures beside the production Rust behavior or in an
     existing integration-test root; leave canonical linkage to WP-017. Do not
     create an evidence runner, package verifier, generated result corpus, or
     test-only runtime component.
  2. Add negative fixtures for generic SYS_PTRACE/GPU bypass, capability
     conflicts, provider-default broadening, specific-to-all GPU widening, and
     private-engine fact/authority incompatibility. Compile the exact rendered
     initialization-template selected-backend raw host grant, a closed native
     mediated variant, and the strict host-deny variant; reject hidden-default
     provenance, missing broad-grant reporting, endpoint or mediation drift,
     raw paths under mediation, child-before-enrollment start, and any
     deny-to-mediated-or-raw widening.
  3. Inject failures at mutating boundaries and prove recovery/durability.
  4. Use predecessor package reports only to confirm completed dependencies; do not replay unrelated predecessor test suites.
- Definition of done:
  - All direct package-local automation and eligible read-only replay evidence pass deterministically without parallel TESTCASE ownership.

### T004 - Run package checks and record concise outcomes
- Depends on: ["T003"]
- Impacts:
  - Requirements: ["FR-CONFIGURATION-POLICY-002-PLAN", "FR-CONFIGURATION-POLICY-003-CAPABILITY", "FR-CONFIGURATION-POLICY-004-TARGETS", "FR-CONFIGURATION-POLICY-005-CHANGE", "FR-CONFIGURATION-POLICY-006-AUTHORITY", "HLR-PLATFORM-003", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-CONFIGURATION-POLICY-001-PLAN", "SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-NETWORK-CONTROL-001-ENFORCEMENT"]
  - Interfaces: ["IFC-BACKEND-DOCKER-PROVIDER-001", "IFC-KUBERNETES-TARGETS-ACCESS-001", "IFC-CONFIGURATION-POLICY-PLAN-001", "IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001"]
  - Tests: ["TC-ACC-CONFIGURATION-POLICY-001", "TC-ACC-ENVIRONMENT-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PROJECTIONS-001", "TC-CON-CONFIGURATION-POLICY-001", "TC-SEC-PLATFORM-001", "TC-SEC-PLATFORM-008", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Run the package-owned tests and required platform cells directly.
  2. Record concise secret-free commands, versions, outcomes, required skips, and failures in the package report.
  3. Update an owned public status surface when one is listed; otherwise record claim impacts in the package report for the owning package.
- Definition of done:
  - Every required package cell has reviewable evidence and every owned status statement matches current maturity.

### T005 - Validate package and publish gate contribution
- Depends on: ["T004"]
- Impacts:
  - Requirements: ["FR-CONFIGURATION-POLICY-002-PLAN", "FR-CONFIGURATION-POLICY-003-CAPABILITY", "FR-CONFIGURATION-POLICY-004-TARGETS", "FR-CONFIGURATION-POLICY-005-CHANGE", "FR-CONFIGURATION-POLICY-006-AUTHORITY", "HLR-PLATFORM-003", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-CONFIGURATION-POLICY-001-PLAN", "SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-NETWORK-CONTROL-001-ENFORCEMENT"]
  - Interfaces: ["IFC-BACKEND-DOCKER-PROVIDER-001", "IFC-KUBERNETES-TARGETS-ACCESS-001", "IFC-CONFIGURATION-POLICY-PLAN-001", "IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001"]
  - Tests: ["TC-ACC-CONFIGURATION-POLICY-001", "TC-ACC-ENVIRONMENT-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PROJECTIONS-001", "TC-CON-CONFIGURATION-POLICY-001", "TC-SEC-PLATFORM-001", "TC-SEC-PLATFORM-008", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Run all acceptance commands from spec.md.
  2. Run focused specification tooling validation and the package-required security, performance, link, license, secret, and repository checks.
  3. Freeze the immutable package report and submit only the declared contribution to each gate owner.
- Definition of done:
  - All checks pass, the package report is frozen, and the declared contributions are ready for aggregation by their gate owners.
