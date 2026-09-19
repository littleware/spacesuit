---
type: feature-plan
feature_id: '013'
title: Independent environment isolation
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-23'
spec_ref: spec/work-packages/013-concurrency-pools-leases/spec.md
requirements_impacted:
- FR-HOST-CONTROL-005-CONCURRENCY
- HLR-PLATFORM-004
- HLR-PLATFORM-005
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-PERF-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
interfaces_touched: [IFC-BACKEND-DOCKER-PROVIDER-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-WORKSPACE-MANAGED-STATE-001]
risk_level: medium
rollout_strategy: test-first
---

# Implementation plan: Independent environment isolation

## Approach

Use the existing Docker provider and lifecycle APIs to create two distinctly
owned environments on one selected backend. Run them together, write and read
unique workspace sentinels, inspect their ordinary container and durable-volume
ownership, remove one environment with ordered cleanup, and prove the other
remains unchanged before removing it.

This is a verification package. If the test passes, no production subsystem is
added. If it exposes a concrete collision, fix only the responsible existing
identity, allocation, lifecycle, or cleanup code and rerun the same test.

## Exact checks

1. Both environments can exist and run simultaneously.
2. Container, workspace-volume, Codex-session-volume, workspace, environment,
   creation-nonce, and ownership identities are pairwise distinct.
3. Each environment reads its own sentinel and cannot read the other's through
   its normal workspace path or controller-issued operations.
4. Stop and cleanup of environment A leaves environment B running with the
   same receipt-bound resources and sentinel.
5. Cleanup of B leaves no resources owned by either test identity.

The check uses host-engine `deny`; it does not claim hostile isolation after a
user explicitly grants raw host-administrative engine authority.

## Owned changes

- Extend the existing Docker foundation smoke test by one focused ignored live
  test.
- Make no product-code change unless that test demonstrates a specific defect.
- Record one concise WP-013/G8 result; create no runner, corpus, pool module,
  command extension, lease store, or scheduler.

## Validation

Run the focused live Windows Docker Desktop test, then the standard workspace
format, lint, and test commands. A small cloud-mac replay is optional when it
materially reduces risk and remains inside the aggregate owner-approved budget;
it cannot stand in for a WP-014 cell it does not faithfully provide.

## Deferred behavior

Reusable worker pools and all related leases, heartbeats, capacity, expiry,
quarantine, and reset-before-reuse behavior are deferred under `SCOPE-036`.
They are not dormant interfaces in this package.
