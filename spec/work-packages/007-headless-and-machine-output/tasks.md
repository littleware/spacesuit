---
type: feature-tasks
feature_id: '007'
title: Headless and machine-output foundation
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-22'
plan_ref: spec/work-packages/007-headless-and-machine-output/plan.md
---

# Tasks: Headless and machine-output foundation

## T001 - Freeze the bounded boundary

- Depends on: []
- Confirm WP-003, WP-005, WP-006, and G1.
- Freeze the two interface subsets, pinned upstream `codex exec` behavior,
  literal-argv rules, owned files, limits, and deferred online/platform cells.
- Done when no step requires authentication projection, admitted network,
  pools, log services, or a test/evidence framework.

## T002 - Implement contracts and supervision

- Depends on: [T001]
- Implement strict input, limit, event, termination, operation, and machine
  values plus the shell-free bounded child supervisor.
- Preserve opaque upstream JSON order and keep diagnostics out of stdout.
- Add focused unit/contract tests beside the Rust implementation.
- Done when malformed input fails before launch and every terminal class is
  deterministic in tests.

## T003 - Connect the existing container and CLI boundaries

- Depends on: [T002]
- Add one ownership-checked TTY-free Docker exec spawn.
- Add minimal `spacesuit codex` and `spacesuit exec` normalization and the
  shared machine renderer.
- Exercise only the pinned official headless interface established from
  upstream source; do not add an SDK, protocol client, shell, or fallback.
- Done when hostile literal arguments remain literal and the process is
  proven inside the selected primary container.

## T004 - Verify, merge, and report

- Depends on: [T003]
- Run format, Clippy, all Rust tests, focused specification tooling validation, and bounded
  repository/secret/content checks.
- Run one disposable native-Windows Docker smoke and verify exact cleanup.
- Squash-merge one WP-007 PR, run one quick two-cell Mac Cargo workflow within
  the shared budget, and write one concise package result.
- Done when every bounded check passes and deferred capabilities remain
  unclaimed.
