---
type: feature-tasks
feature_id: '011'
title: Docker authority private engine and cleanup
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-23'
plan_ref: spec/work-packages/011-docker-and-registry/plan.md
---

# Tasks: Docker authority private engine and cleanup

## T001 - Exact runtime and engine authority

- Bind one selected Docker target and discovered daemon/storage facts.
- Realize host deny/raw and private deny/allow as independent decisions.
- Prove raw is reported as expanded authority and deny exposes no host endpoint.

## T002 - Runtime security and private engine

- Realize and inspect the supported closed runtime-security values exactly.
- Run the environment-private rootless engine with owned state/socket volumes.
- Under a restricted host-deny plan, start that engine only after network
  enforcement and stop it with the primary on admission-health loss.
- Realize and inspect exact Windows Docker Desktop NVIDIA GPU grants.
- Reject mediated host access, unsupported GPU vendors/runtimes/platforms, and
  unsupported runtime widening before project mutation.

## T003 - Ordered ownership cleanup

- Add the destructive authorization and closed cleanup scopes.
- Preflight the full recorded resource set and stopped lifecycle.
- Re-prove ownership and remove at most six resources in fixed dependency
  order without force; stop on uncertainty and return an exact receipt.
- Test scope widening, ownership mismatch, command order, and receipt order.

## T004 - Validate and close

- Run the focused live Windows Docker Desktop lifecycle/cleanup check and
  verify zero owned containers, volumes, and networks remain.
- Run a hardware-positive NVIDIA GPU check when the reference host has an
  adapter; otherwise record the visible Docker start failure and verify exact
  zero-residue cleanup without claiming hardware execution.
- Replay applicable G5 denials from a privileged host-network child of the
  private engine and verify joint health-loss shutdown.
- Run formatting, full workspace Clippy, and full workspace tests.
- Synchronize the Docker guide and record one concise secret-free WP-011/G6
  result for owner review.
