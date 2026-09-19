---
type: feature-tasks
feature_id: '003'
title: Host-control foundation
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-24'
plan_ref: spec/work-packages/003-host-control-foundation/plan.md
---

# Tasks: Host-control foundation

## Task list

### T001 - Confirm entry gate and package contracts
- Depends on: []
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-001-COMMAND", "FR-HOST-CONTROL-002-LIFECYCLE", "FR-HOST-CONTROL-003-OWNERSHIP", "HLR-PLATFORM-001", "HLR-PLATFORM-005", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-PLATFORM-001-RELEASE"]
  - Interfaces: ["IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001"]
  - Tests: ["TC-ACC-HOST-CONTROL-001", "TC-CON-HOST-CONTROL-001", "TC-SEC-PLATFORM-005"]
- Steps:
  1. Verify every hard work-package dependency is complete and every entry-gate report is accepted.
  2. Freeze interface fingerprints, requirement/test IDs, package cells,
     fixtures, owned paths, and the `spacesuit-default/9` six-file template
     contract and digests. Freeze the namespace-bound admission record,
     one-use nonce, supervisor gate, and invalidation events.
  3. Record any discovered planning conflict before code changes.
- Definition of done:
  - The package front door, contracts, matrix, and evidence destinations are exact and unblocked.

### T002 - Implement the typed vertical behavior
- Depends on: ["T001"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-001-COMMAND", "FR-HOST-CONTROL-002-LIFECYCLE", "FR-HOST-CONTROL-003-OWNERSHIP", "HLR-PLATFORM-001", "HLR-PLATFORM-005", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-PLATFORM-001-RELEASE"]
  - Interfaces: ["IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001"]
  - Tests: ["TC-ACC-HOST-CONTROL-001", "TC-CON-HOST-CONTROL-001", "TC-SEC-PLATFORM-005"]
- Steps:
  1. Create or update only the owned implementation surfaces.
  2. Use the resolved plan and typed interfaces for every module/provider interaction.
  3. Implement the dedicated init request/result and deterministic renderer
     for exactly the four frozen `.devcontainer` manifest entries, with no
     other files, environment identity, or forbidden I/O. Implement
     `launch` as the common realization path, with connection controlled only
     by its explicit boolean and Dev Containers using the non-attaching form;
     then add structured errors,
     typed subprocess boundary, identity/journal/lock and ownership primitives,
     stable errors, and redaction.
  4. Implement the trusted admission supervisor so every workload and
     credential gate stays closed until the current namespace-bound network
     decision opens it, and invalidate admission before any restart, restore,
     namespace replacement, or late attachment.
- Definition of done:
  - The package outcome works through typed fakes and local integration fixtures with no silent fallback.

### T003 - Automate contracts negative behavior and failure recovery
- Depends on: ["T002"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-001-COMMAND", "FR-HOST-CONTROL-002-LIFECYCLE", "FR-HOST-CONTROL-003-OWNERSHIP", "HLR-PLATFORM-001", "HLR-PLATFORM-005", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-PLATFORM-001-RELEASE"]
  - Interfaces: ["IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001"]
  - Tests: ["TC-ACC-HOST-CONTROL-001", "TC-CON-HOST-CONTROL-001", "TC-SEC-PLATFORM-005"]
- Steps:
  1. Implement only the package-owned TESTCASE slices named in `spec.md` as
     ordinary Rust tests; leave canonical linkage to WP-017.
  2. Inject failures only at WP-003-owned journal and atomic-init boundaries;
     compare bare versus explicit-launch dispatch, optional connection and
     named-session selection, and cover byte-exact remote,
     detached, explicit-ref, and local-only six-file initialization; `launch`
     request normalization and no-Codex behavior; template and image
     verification; project-ID, escaping, line-ending, byte-length and digest
     rules; atomic non-overwrite behavior; and zero network, backend,
     environment, credential, or Codex-session access.
  3. Race entrypoints, hooks, attach/exec, credentials, Codex, and Radio against
     helper failure or survival, wrong namespace, restart, restore, namespace
     recreation, late attachment, stale nonce, and stale receipt.
  4. Use predecessor package reports only to confirm completed dependencies; do not replay unrelated predecessor test suites.
- Definition of done:
  - All direct package-local automation and eligible read-only replay evidence pass deterministically without parallel TESTCASE ownership.

### T004 - Run package checks and record concise outcomes
- Depends on: ["T003"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-001-COMMAND", "FR-HOST-CONTROL-002-LIFECYCLE", "FR-HOST-CONTROL-003-OWNERSHIP", "HLR-PLATFORM-001", "HLR-PLATFORM-005", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-PLATFORM-001-RELEASE"]
  - Interfaces: ["IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001"]
  - Tests: ["TC-ACC-HOST-CONTROL-001", "TC-CON-HOST-CONTROL-001", "TC-SEC-PLATFORM-005"]
- Steps:
  1. Run full package tests on native Windows and the one bounded post-merge
     macOS smoke workflow.
  2. Record concise secret-free commands, versions, outcomes, required skips, and failures in the package report.
  3. Update an owned public status surface when one is listed; otherwise record claim impacts in the package report for the owning package.
- Definition of done:
  - Every required package cell has reviewable evidence and every owned status statement matches current maturity.

### T005 - Validate package and publish gate contribution
- Depends on: ["T004"]
- Impacts:
  - Requirements: ["FR-HOST-CONTROL-001-COMMAND", "FR-HOST-CONTROL-002-LIFECYCLE", "FR-HOST-CONTROL-003-OWNERSHIP", "HLR-PLATFORM-001", "HLR-PLATFORM-005", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-PLATFORM-001-RELEASE"]
  - Interfaces: ["IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001"]
  - Tests: ["TC-ACC-HOST-CONTROL-001", "TC-CON-HOST-CONTROL-001", "TC-SEC-PLATFORM-005"]
- Steps:
  1. Run all acceptance commands from spec.md.
  2. Run focused specification tooling validation and the package-required security, performance, link, license, secret, and repository checks.
  3. Freeze the immutable package report and submit only the declared contribution to each gate owner.
- Definition of done:
  - All checks pass, the package report is frozen, and the declared contributions are ready for aggregation by their gate owners.
