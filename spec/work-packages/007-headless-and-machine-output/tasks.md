---
type: feature-tasks
feature_id: '007'
title: Headless and machine-output foundation
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-14'
plan_ref: spec/work-packages/007-headless-and-machine-output/plan.md
---

# Tasks: Headless and machine-output foundation

### T001 - Freeze the bounded boundary

- Depends on: []
- Impacts:
  - Requirements: [FR-CODEX-004-HEADLESS, FR-HOST-CONTROL-001-COMMAND]
  - Specs: [SPEC-CODEX-001-SESSION, SPEC-HOST-CONTROL-001-OPERATIONS]
  - Interfaces: [IFC-CODEX-SESSION-001, IFC-HOST-CONTROL-OPERATIONS-001]
  - Tests: [TC-CON-CODEX-001, TC-CON-HOST-CONTROL-001, TC-ACC-HOST-CONTROL-001]
- Steps:
  1. Confirm WP-003, WP-005, WP-006, and G1.
  2. Freeze the two interface subsets, pinned upstream `codex exec` behavior,
     literal-argv rules, owned files, limits, and deferred online/platform
     cells.
- Definition of done:
  - No step requires authentication projection, admitted network, pools, log
    services, or a test/evidence framework.

### T002 - Implement contracts and supervision

- Depends on: [T001]
- Impacts:
  - Requirements: [FR-CODEX-004-HEADLESS, FR-HOST-CONTROL-001-COMMAND]
  - Specs: [SPEC-CODEX-001-SESSION, SPEC-HOST-CONTROL-001-OPERATIONS]
  - Interfaces: [IFC-CODEX-SESSION-001, IFC-HOST-CONTROL-OPERATIONS-001]
  - Tests: [TC-CON-CODEX-001, TC-CON-HOST-CONTROL-001, TC-ACC-HOST-CONTROL-001]
- Steps:
  1. Implement strict input, limit, event, termination, operation, and machine
     values plus the shell-free bounded child supervisor.
  2. Preserve opaque upstream JSON order and keep diagnostics out of stdout.
  3. Add focused unit/contract tests beside the Rust implementation.
- Definition of done:
  - Malformed input fails before launch and every terminal class is
    deterministic in tests.

### T003 - Connect the existing container and CLI boundaries

- Depends on: [T002]
- Impacts:
  - Requirements: [FR-CODEX-004-HEADLESS, FR-HOST-CONTROL-001-COMMAND]
  - Specs: [SPEC-CODEX-001-SESSION, SPEC-HOST-CONTROL-001-OPERATIONS]
  - Interfaces: [IFC-CODEX-SESSION-001, IFC-HOST-CONTROL-OPERATIONS-001]
  - Tests: [TC-CON-CODEX-001, TC-CON-HOST-CONTROL-001, TC-ACC-HOST-CONTROL-001]
- Steps:
  1. Add one ownership-checked TTY-free Docker exec spawn.
  2. Verify the Docker transport boundary in TC-CON-CODEX-001. Preserve a
     natural numeric result and report unknown completion when a local signal,
     cancellation or abort leaves the remote outcome unconfirmed.
  3. Add minimal `spacesuit codex` and `spacesuit exec` normalization and the
     shared machine renderer.
  4. Exercise only the pinned official headless interface established from
     upstream source; do not add an SDK, protocol client, shell, or fallback.
- Definition of done:
  - Hostile literal arguments remain literal and the process is proven inside
    the selected primary container.

### T004 - Verify, merge, and report

- Depends on: [T003]
- Impacts:
  - Requirements: [FR-CODEX-004-HEADLESS, FR-HOST-CONTROL-001-COMMAND]
  - Specs: [SPEC-CODEX-001-SESSION, SPEC-HOST-CONTROL-001-OPERATIONS]
  - Interfaces: [IFC-CODEX-SESSION-001, IFC-HOST-CONTROL-OPERATIONS-001]
  - Tests: [TC-CON-CODEX-001, TC-CON-HOST-CONTROL-001, TC-ACC-HOST-CONTROL-001]
- Steps:
  1. Run format, Clippy, all Rust tests, focused specification tooling validation, and
     bounded repository/secret/content checks.
  2. Run one disposable native-Windows Docker smoke and verify exact cleanup.
  3. Squash-merge one WP-007 PR, run one quick two-cell Mac Cargo workflow
     within the shared budget, and write one concise package result.
- Definition of done:
  - Every bounded check passes and deferred capabilities remain unclaimed.
