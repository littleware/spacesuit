---
type: feature-tasks
feature_id: '025'
title: Controller-owned periodic Codex updates
status: draft
owners: ['@emyhrer']
created: '2026-10-01'
updated: '2026-10-01'
plan_ref: spec/work-packages/025-periodic-codex-updates/plan.md
---

# Dependency-ordered tasks

### T001 - Resolve the boundary and reconcile the contract

- Depends on: []
- Confirm the activation boundary and resolve the exact fixed-runtime versus
  managed-package conflict identified in spec.md.
- Author only the direct configuration, runtime, image, Codex, security and
  testcase amendments, recording implementation eligibility without accepting
  unfinished WP-024 or release gates.
- Run full trusted specification validation in this checkout before Rust changes.
- Done when the contract is coherent, its safety boundary is explicit, and
  implementation entry is recorded. Status: pending owner boundary decision.

### T002 - Implement background preparation and image reuse

- Depends on: [T001]
- Extend the existing Controller/shared updater and current storage only.
- Preserve explicit false, remove connection-time discovery, implement bounded
  cadence, stable-package verification, shared cache and immutable image variants.
- Done when preparation leaves running work usable and a fresh environment
  reuses the verified baseline without reinstalling its Codex package.

### T003 - Integrate serialized activation and recovery

- Depends on: [T002]
- Reuse lifecycle admission, existing durable intent and exact provider checks.
- Implement the selected boundary, manual preparation/status, service/route
  recovery, retained package handling, bounded cleanup and actionable failures.
- Done when races and interruption preserve owned state without forced swaps,
  uncertain-effect replay, unrelated cleanup or unbounded retries.

### T004 - Validate and open the implementation draft

- Depends on: [T003]
- Run the plan's targeted and workspace checks and the five acceptance journeys.
- Record exact commands, concise results, cleanup and every unverified claim.
- Review the complete delta, push only this package's branch and open a draft
  against #166; retarget to main after that dependency merges.
- Done when the draft accurately distinguishes implementation, passing evidence,
  failed checks and remaining owner/manual qualification.
