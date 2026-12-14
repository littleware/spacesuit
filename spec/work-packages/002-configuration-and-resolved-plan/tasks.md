---
type: feature-tasks
feature_id: '002'
title: Configuration and resolved plan
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-14'
plan_ref: spec/work-packages/002-configuration-and-resolved-plan/plan.md
---

# Tasks: Configuration and resolved plan

## Task list

### T001 - Confirm entry gate and package contracts
- Depends on: []
- Impacts:
  - Requirements: ["FR-CONFIGURATION-POLICY-001-CONFIG", "FR-CONFIGURATION-POLICY-002-PLAN", "FR-CONFIGURATION-POLICY-003-CAPABILITY", "FR-CONFIGURATION-POLICY-004-TARGETS", "FR-CONFIGURATION-POLICY-005-CHANGE", "FR-CONFIGURATION-POLICY-006-AUTHORITY", "HLR-PLATFORM-003", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-CONFIGURATION-POLICY-001-PLAN", "SPEC-PLATFORM-001-RELEASE"]
  - Interfaces: ["IFC-CONFIGURATION-POLICY-PLAN-001"]
  - Tests: ["TC-ACC-CONFIGURATION-POLICY-001", "TC-CON-CONFIGURATION-POLICY-001", "TC-CON-PLATFORM-001", "TC-SEC-PLATFORM-001"]
- Steps:
  1. Verify every hard work-package dependency is complete and every entry-gate report is accepted.
  2. Freeze the interface fingerprint, direct requirement/test IDs, fixtures,
     acceptance commands, and owned paths.
  3. Record any discovered planning conflict before code changes.
- Definition of done:
  - The package front door, direct contracts, tests, and owned paths are exact
    and unblocked.

### T002 - Implement the typed vertical behavior
- Depends on: ["T001"]
- Impacts:
  - Requirements: ["FR-CONFIGURATION-POLICY-001-CONFIG", "FR-CONFIGURATION-POLICY-002-PLAN", "FR-CONFIGURATION-POLICY-003-CAPABILITY", "FR-CONFIGURATION-POLICY-004-TARGETS", "FR-CONFIGURATION-POLICY-005-CHANGE", "FR-CONFIGURATION-POLICY-006-AUTHORITY", "HLR-PLATFORM-003", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-CONFIGURATION-POLICY-001-PLAN", "SPEC-PLATFORM-001-RELEASE"]
  - Interfaces: ["IFC-CONFIGURATION-POLICY-PLAN-001"]
  - Tests: ["TC-ACC-CONFIGURATION-POLICY-001", "TC-CON-CONFIGURATION-POLICY-001", "TC-CON-PLATFORM-001", "TC-SEC-PLATFORM-001"]
- Steps:
  1. Create or update only the owned implementation surfaces.
  2. Use the resolved plan and typed interfaces for every module/provider interaction.
  3. Add strict loading, structured errors, canonical serialization,
     deterministic fingerprints, redaction, and bounded diagnostics.
  4. Keep the public file project-facing, apply typed invocation overrides,
     redact it, and privately expand every selected project descriptor into its
     owning component plan. Reject backend/build/user/instruction-target
     fields, project-selected Codex versions, and every accepted descriptor
     with no typed owner. Retain optional image/resources, nested engine/GPU,
     ordered Spacesuit context sources, Codex auto-update, the optional
     Spacesuit-owned commit-attribution identity, and client-scoped statusline
     descriptors. Reject the removed raw upstream attribution field and never
     copy the typed identity into `codex.configuration`.
- Definition of done:
  - The package outcome works through typed fakes and local integration fixtures with no silent fallback.

### T003 - Automate contracts negative behavior and failure recovery
- Depends on: ["T002"]
- Impacts:
  - Requirements: ["FR-CONFIGURATION-POLICY-001-CONFIG", "FR-CONFIGURATION-POLICY-002-PLAN", "FR-CONFIGURATION-POLICY-003-CAPABILITY", "FR-CONFIGURATION-POLICY-004-TARGETS", "FR-CONFIGURATION-POLICY-005-CHANGE", "FR-CONFIGURATION-POLICY-006-AUTHORITY", "HLR-PLATFORM-003", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-CONFIGURATION-POLICY-001-PLAN", "SPEC-PLATFORM-001-RELEASE"]
  - Interfaces: ["IFC-CONFIGURATION-POLICY-PLAN-001"]
  - Tests: ["TC-ACC-CONFIGURATION-POLICY-001", "TC-CON-CONFIGURATION-POLICY-001", "TC-CON-PLATFORM-001", "TC-SEC-PLATFORM-001"]
- Steps:
  1. Implement only the direct package-local TESTCASE automation obligations and their contract fixtures; leave canonical linkage to WP-017.
  2. Exercise malformed, unknown, contradictory, non-monotonic, collision,
     descriptor-drop, secret-leak, and cross-platform canonicalization cases
     before any I/O.
  3. Use predecessor package reports only to confirm completed dependencies; do not replay unrelated predecessor test suites.
- Definition of done:
  - All direct package-local automation and eligible read-only replay evidence pass deterministically without parallel TESTCASE ownership.

### T004 - Run package checks and record concise outcomes
- Depends on: ["T003"]
- Impacts:
  - Requirements: ["FR-CONFIGURATION-POLICY-001-CONFIG", "FR-CONFIGURATION-POLICY-002-PLAN", "FR-CONFIGURATION-POLICY-003-CAPABILITY", "FR-CONFIGURATION-POLICY-004-TARGETS", "FR-CONFIGURATION-POLICY-005-CHANGE", "FR-CONFIGURATION-POLICY-006-AUTHORITY", "HLR-PLATFORM-003", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-CONFIGURATION-POLICY-001-PLAN", "SPEC-PLATFORM-001-RELEASE"]
  - Interfaces: ["IFC-CONFIGURATION-POLICY-PLAN-001"]
  - Tests: ["TC-ACC-CONFIGURATION-POLICY-001", "TC-CON-CONFIGURATION-POLICY-001", "TC-CON-PLATFORM-001", "TC-SEC-PLATFORM-001"]
- Steps:
  1. Run the package-owned tests and required platform cells directly.
  2. Record concise secret-free commands, versions, outcomes, required skips, and failures in the package report.
  3. Update an owned public status surface when one is listed; otherwise record claim impacts in the package report for the owning package.
- Definition of done:
  - Every required package cell has reviewable evidence and every owned status statement matches current maturity.

### T005 - Validate package and publish gate contribution
- Depends on: ["T004"]
- Impacts:
  - Requirements: ["FR-CONFIGURATION-POLICY-001-CONFIG", "FR-CONFIGURATION-POLICY-002-PLAN", "FR-CONFIGURATION-POLICY-003-CAPABILITY", "FR-CONFIGURATION-POLICY-004-TARGETS", "FR-CONFIGURATION-POLICY-005-CHANGE", "FR-CONFIGURATION-POLICY-006-AUTHORITY", "HLR-PLATFORM-003", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-CONFIGURATION-POLICY-001-PLAN", "SPEC-PLATFORM-001-RELEASE"]
  - Interfaces: ["IFC-CONFIGURATION-POLICY-PLAN-001"]
  - Tests: ["TC-ACC-CONFIGURATION-POLICY-001", "TC-CON-CONFIGURATION-POLICY-001", "TC-CON-PLATFORM-001", "TC-SEC-PLATFORM-001"]
- Steps:
  1. Run all acceptance commands from spec.md.
  2. Run focused specification tooling validation and the package-required security, performance, link, license, secret, and repository checks.
  3. Record one concise package result and submit only the declared
     contribution to each gate owner.
- Definition of done:
  - All checks pass, the package report is frozen, and the declared contributions are ready for aggregation by their gate owners.

### T006 - Apply configurable Codex permission defaults
- Depends on: ["T005"]
- Impacts:
  - Requirements: ["FR-CONFIGURATION-POLICY-001-CONFIG"]
  - Specs: ["SPEC-CONFIGURATION-POLICY-001-PLAN"]
  - Interfaces: ["IFC-CONFIGURATION-POLICY-PLAN-001"]
  - Tests: ["TC-CON-CONFIGURATION-POLICY-001"]
- Steps:
  1. Validate the owner-directed default clarification before implementation.
  2. Default missing approval and sandbox keys in public-project expansion.
  3. Test omission, partial configuration, and preservation of explicit values.
  4. Document YAML overrides, run the package acceptance commands and full
     specification tooling validation, and record the bounded result.
- Definition of done:
  - New project configurations resolve to YOLO defaults unless explicitly
    overridden, and the resolved values reach existing Codex materialization.

### T007 - Enable the GitHub connector by default
- Depends on: ["T006"]
- Impacts:
  - Requirements: ["FR-CONFIGURATION-POLICY-001-CONFIG"]
  - Specs: ["SPEC-CONFIGURATION-POLICY-001-PLAN"]
  - Interfaces: ["IFC-CONFIGURATION-POLICY-PLAN-001"]
  - Tests: ["TC-CON-CONFIGURATION-POLICY-001"]
- Steps:
  1. Validate the owner-approved amendment and versioned contract.
  2. Implement the optional boolean and its expansion. Test omission, both
     choices, overrides, malformed inputs, preservation of adjacent settings
     and refresh when only the compiled default changed.
  3. Document account selection, repository grants, opt-out and migration.
     Validate both examples without a CLI token. Run the package commands
     and full specification tooling checks. Record the result.
- Definition of done:
  - The connector defaults on and explicit opt-outs reach Codex without
    changing credentials or other app settings.
