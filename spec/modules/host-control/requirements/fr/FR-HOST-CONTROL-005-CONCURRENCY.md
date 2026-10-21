---
id: FR-HOST-CONTROL-005-CONCURRENCY
aliases: []
type: fr
title: Coordinate top-level concurrency and allocations
status: active
module: host-control
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-10-20'
derived_from: [HLR-PLATFORM-004, HLR-PLATFORM-005]
depends_on: []
applies_nfr: [NFR-PLATFORM-PERF-002, NFR-PLATFORM-REL-001]
---

# FR-HOST-CONTROL-005-CONCURRENCY: Coordinate top-level concurrency and allocations

## Requirement statement

The system SHALL serialize conflicting mutations while allowing independent top-level environments to allocate disjoint workspaces, networks, ports, names, storage, credentials, engines, external-target boundaries, and state concurrently.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Independent concurrency
```gherkin
Given two revisions of one project start at the same time
When resources and ports are allocated
Then workspace network engine registry external-target boundary credentials and state remain independent
```

### AC-2: Conflicting mutation
```gherkin
Given two mutations target the same environment or exclusive allocation
When both attempt to acquire authority concurrently
Then exactly one acquires the lock and the other receives OPS_CONFLICT without partial mutation
```

## Data requirements

- Inputs: Operation and environment IDs, mutation class, requested target claims, current lock records, provider allocation inventory, and deterministic allocator seed or entropy source.
- Outputs: Acquired or refused lock record, reserved disjoint allocations, collision evidence, and release or stale-lock recovery record.
- Validation rules: Scope locks to the smallest safe owner, make allocation and publication reservation atomic, permit read-only operations when safe, and never use names or prefixes as cross-environment authority.

## Error handling

- `OPS_CONFLICT` is retryable only after the recorded holder releases, expires, or is safely reconciled. Allocation collisions retry with a fresh candidate only for automatic allocation requests.
- Fixed claims and conflicting destructive mutations never change targets silently to make a retry succeed.

## Edge cases to test

1. safe status and inspection while a mutation lock is held.
2. two automatic allocators choose the same initial port, name, or subnet.
3. controller crash after reservation but before provider creation.
4. case-equivalent project or environment identities on a case-insensitive host.

## Observability evidence

- Logs: `operation_id` and `environment_id` from concurrent-operation and allocation receipts.
- Metrics: `cross_environment_access_count` counts successful cross-environment sentinel probes.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- Concurrent operation timelines, lock owner and expiry records, allocation reservation receipts, provider inventories for two revisions, collision retry traces, and zero cross-environment sentinel access.

## Open questions

- None.
