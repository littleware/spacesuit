---
type: feature-tasks
feature_id: '005'
title: Workspace and foundational Docker lifecycle
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-24'
plan_ref: spec/work-packages/005-workspace-and-lifecycle/plan.md
---

# Tasks: Workspace and foundational Docker lifecycle

## T001 - Freeze the boundary

- Depends on: []
- Confirm WP-002 through WP-004 are complete and G1 is accepted.
- Freeze the workspace schema fingerprint, exact requirement/test slices,
  Docker foundation boundary, owned paths, and stable error codes.
- Reject any implementation plan that requires the full WP-011 provider or
  WP-009/WP-010 enforcement. Keep authenticated fetch behind the typed opaque
  credential handle owned by WP-008.
- Done when the package is executable without a circular dependency or a
  deferred-capability claim.

## T002 - Implement workspace contracts

- Depends on: [T001]
- Embed and validate the frozen workspace schema.
- Implement strict Rust contract values, typed Git remote/ref validation,
  deterministic workspace-plan compilation, redaction, and pre-I/O rejection.
- Add direct positive, boundary, unknown-field, and negative tests.
- Done when `TC-CON-WORKSPACE-001`'s WP-005 slice passes.

## T003 - Implement the foundational Docker lifecycle

- Depends on: [T002]
- Add the minimal Rust provider crate and explicit-target shell-free Docker
  invocation.
- Journal intent, create/inspect the exact owned workspace volume and primary
  container, and return typed receipts through the existing WP-003 seam.
- Reconcile uncertain outcomes and reject mismatched or unowned observations.
- Add the narrow captured exec channel that WP-006 extends for supervised
  stdio; reject every advanced request not owned here.
- Done when provider commands and observations remain exact and no host path or
  ambient target can enter the request.

## T004 - Materialize and preserve the workspace

- Depends on: [T003]
- Create local-only Git on `main` or independently clone the declared
  credential-free public HTTPS remote and exact/default ref in owned staging
  before publishing the exact volume ready. Reject invalid, undeclared, failed,
  authenticated, SSH, submodule, or LFS acquisition before Docker mutation.
  WP-008 completes those latter acquisition paths using only its selected
  opaque credential, key, and known-host projections.
- Prove stop/start and controller restart reuse without changing dirty,
  untracked, ignored, committed, or Git metadata state.
- Add host-checkout sentinel, failure-boundary, idempotency, and ownership
  negative tests.
- Done when the bounded `TC-ACC-WORKSPACE-001`, host-control, and security
  slices pass without destructive fallback.

## T005 - Verify and report

- Depends on: [T004]
- Run format, Clippy, and all Rust tests.
- Run one disposable native Windows Docker Desktop smoke and verify exact owned
  cleanup.
- Run focused specification validation and repository/secret/content checks.
- Squash-merge one WP-005 PR, run one post-merge quick Mac Cargo smoke under
  the aggregate cap, and write one concise package result.
- Done when local-only and public remote acquisition pass and every genuinely
  deferred behavior remains explicitly unclaimed.
