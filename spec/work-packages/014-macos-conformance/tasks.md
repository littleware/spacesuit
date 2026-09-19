---
type: feature-tasks
feature_id: '014'
title: macOS conformance and distribution
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-14'
plan_ref: spec/work-packages/014-macos-conformance/plan.md
---

# Tasks: macOS conformance and distribution

## Task list

### T001 - Confirm entry gate and package contracts
- Depends on: []
- Impacts:
  - Requirements: ["FR-PLATFORM-002-PLATFORM", "FR-PLATFORM-003-RELEASE", "HLR-PLATFORM-004", "HLR-PLATFORM-006", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-PLATFORM-001-RELEASE"]
  - Interfaces: []
  - Tests: ["TC-ACC-CONFIGURATION-POLICY-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PLATFORM-002", "TC-PERF-PLATFORM-001", "TC-PERF-PLATFORM-002", "TC-SEC-PLATFORM-002", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Verify every hard work-package dependency is complete and every entry-gate report is accepted.
  2. Freeze interface fingerprints, requirement/test IDs, package cells, fixtures, and owned paths.
  3. Record any discovered planning conflict before code changes.
- Definition of done:
  - The package front door, contracts, matrix, and evidence destinations are exact and unblocked.

### T002 - Implement the typed vertical behavior
- Depends on: ["T001"]
- Impacts:
  - Requirements: ["FR-PLATFORM-002-PLATFORM", "FR-PLATFORM-003-RELEASE", "HLR-PLATFORM-004", "HLR-PLATFORM-006", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-PLATFORM-001-RELEASE"]
  - Interfaces: []
  - Tests: ["TC-ACC-CONFIGURATION-POLICY-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PLATFORM-002", "TC-PERF-PLATFORM-001", "TC-PERF-PLATFORM-002", "TC-SEC-PLATFORM-002", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Create or update only the owned implementation surfaces.
  2. Generate and package Bash/Zsh completion, normalize Finder-originated
     inputs through the typed path contract, and implement Developer ID,
     notarization, stapling, Gatekeeper, update, and owned-only uninstall flows.
  3. Use the resolved plan and typed interfaces for every module/provider interaction.
  4. Add structured errors, journal/ownership integration, redaction, and bounded observability.
- Definition of done:
  - The package outcome works through typed fakes and local integration fixtures with no silent fallback.

### T003 - Automate contracts negative behavior and failure recovery
- Depends on: ["T002"]
- Impacts:
  - Requirements: ["FR-PLATFORM-002-PLATFORM", "FR-PLATFORM-003-RELEASE", "HLR-PLATFORM-004", "HLR-PLATFORM-006", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-PLATFORM-001-RELEASE"]
  - Interfaces: []
  - Tests: ["TC-ACC-CONFIGURATION-POLICY-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PLATFORM-002", "TC-PERF-PLATFORM-001", "TC-PERF-PLATFORM-002", "TC-SEC-PLATFORM-002", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Implement only the direct package-local TESTCASE automation obligations and their contract fixtures; leave canonical linkage to WP-017.
  2. Add Bash/Zsh parser parity and no-execution negatives, Finder path
     encoding/link/sharing negatives, macOS trust-chain negatives, and
     foreign-file-preserving uninstall fixtures on both architectures.
  3. Inject failures at mutating boundaries and prove recovery/durability.
  4. Use predecessor package reports only to confirm completed dependencies; do not replay unrelated predecessor test suites.
- Definition of done:
  - All direct package-local automation and eligible read-only replay evidence pass deterministically without parallel TESTCASE ownership.

### T004 - Run package checks and record concise outcomes
- Depends on: ["T003"]
- Impacts:
  - Requirements: ["FR-PLATFORM-002-PLATFORM", "FR-PLATFORM-003-RELEASE", "HLR-PLATFORM-004", "HLR-PLATFORM-006", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-PLATFORM-001-RELEASE"]
  - Interfaces: []
  - Tests: ["TC-ACC-CONFIGURATION-POLICY-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PLATFORM-002", "TC-PERF-PLATFORM-001", "TC-PERF-PLATFORM-002", "TC-SEC-PLATFORM-002", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Run the package-owned tests and required platform cells directly.
  2. Record concise secret-free commands, versions, outcomes, required skips, and failures in the package report.
  3. Update an owned public status surface when one is listed; otherwise record claim impacts in the package report for the owning package.
- Definition of done:
  - Every required package cell has reviewable evidence and every owned status statement matches current maturity.

### T005 - Validate package and publish gate contribution
- Depends on: ["T004"]
- Impacts:
  - Requirements: ["FR-PLATFORM-002-PLATFORM", "FR-PLATFORM-003-RELEASE", "HLR-PLATFORM-004", "HLR-PLATFORM-006", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-PLATFORM-001-RELEASE"]
  - Interfaces: []
  - Tests: ["TC-ACC-CONFIGURATION-POLICY-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PLATFORM-002", "TC-PERF-PLATFORM-001", "TC-PERF-PLATFORM-002", "TC-SEC-PLATFORM-002", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Run all acceptance commands from spec.md.
  2. Run focused specification tooling validation and the package-required security, performance, link, license, secret, and repository checks.
  3. Freeze the immutable package report and submit only the declared contribution to each gate owner.
- Definition of done:
  - All checks pass, the package report is frozen, and the owner records an accepted, blocked, or rejected G2 verdict without automatically starting dependents.
