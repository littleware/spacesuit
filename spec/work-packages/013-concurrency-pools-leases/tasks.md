---
type: feature-tasks
feature_id: '013'
title: Independent environment isolation
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-23'
plan_ref: spec/work-packages/013-concurrency-pools-leases/plan.md
---

# Tasks: Independent environment isolation

## T001 - Confirm the bounded test cell

- Confirm `WP-005`, `WP-011`, and `G6` are complete/accepted.
- Select the native Windows 10 Docker Desktop context and immutable test image.
- Confirm no worker-pool, lease, scheduler, command, runner, or corpus work is
  in scope.

## T002 - Run the two-environment isolation check

- Add one focused Rust integration test to the existing Docker provider smoke
  suite.
- Run two ordinary, distinctly owned environments together and verify pairwise
  container, durable-volume, workspace, state, and control-path separation.
- Remove the first through ordered ownership-authorized cleanup and prove the
  second is unchanged; then remove the second and prove no owned residue.
- If and only if the check fails, apply the smallest correction to the existing
  owning code and rerun it.

## T003 - Validate and close

- Run formatting, workspace Clippy, and workspace tests.
- Optionally replay the focused test on a suitable cloud Mac within the
  aggregate owner-approved budget.
- Record one concise secret-free WP-013 result and G8 contribution.
- Stop on any cross-environment effect; do not weaken or reinterpret the test.
