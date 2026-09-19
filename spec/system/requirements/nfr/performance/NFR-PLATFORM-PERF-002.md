---
id: NFR-PLATFORM-PERF-002
aliases: []
type: nfr
title: Bound idle and concurrent resource consumption
status: draft
category: performance
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-07-21'
derived_from: [HLR-PLATFORM-001, HLR-PLATFORM-004, HLR-PLATFORM-005]
applies_to:
  modules: [host-control, workspace, codex, environment, network-control, backend-docker, kubernetes-targets, radio]
  interfaces: [IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001]
compliance: []
---

# NFR-PLATFORM-PERF-002: Bound idle and concurrent resource consumption

## Requirement statement

The system SHALL place every runnable environment, service, build, engine,
session, and run under explicit resource and storage accounting; enforce
configured bounds or reject them as unsupported; and avoid unbounded resident
controller, log, cache, retry, or orphan growth.

## Applicability and scope

- Applies to CPU, memory, process count, disk, volumes, image and layer
  storage, caches, logs, network connections, ports, concurrent sessions,
  concurrent runs, retries, and cleanup residue.
- A stopped environment has no runnable compute and retains only its declared
  durable or replaceable storage scopes. The native controller has no resident
  daemon after an operation unless an explicit active session, route, follow,
  or explicitly enabled Radio operation requires a bounded helper or
  user-scoped service.
- Does not treat a configured host engine or agent-managed Kubernetes cluster
  as exclusively owned capacity; it reports what cannot be attributed or limited.

## Verification approach (mandatory)

- Acceptance: run idle, representative load, two-revision concurrency,
  prolonged session, disk-growth, stop, and complete cleanup scenarios
  on every required local runtime.
- Integration: compare requested limits with backend-observed cgroup or
  orchestrator controls, storage attribution, process inventories, helpers,
  operations, and post-failure residue.
- Unit/static analysis: bound queues, retries, backoff, output buffers, log
  rotation, operation counts, allocation arithmetic, cache keys, and garbage-
  collection selection.
- Runtime guardrails: preflight capacity where supported, enforce configured
  limits externally, emit threshold diagnostics, refuse unsafe overcommit when
  required, and never reclaim unowned resources.

## Evidence

- Every active resource maps to an environment/run owner and an observed or
  explicitly unattributable usage record.
- Configured hard CPU, memory, process, and storage limits are either verified
  in realized state or rejected before credential-bearing work.
- Stopped environments show zero runnable owned compute; completed operations
  leave no unintended resident helper; cleanup leaves zero proven-owned
  ephemeral residue.
- Active and closed logs obey the 16-MiB segment, 7-day closed-segment,
  256-MiB-per-environment, and 2-GiB-global hard limits, and no ordinary attach
  performs an unconditional full-workspace scan.

## Notes

- Provider overhead is measured separately from project-requested resources so
  optional backend cost can be compared without relabeling it as application
  use.
