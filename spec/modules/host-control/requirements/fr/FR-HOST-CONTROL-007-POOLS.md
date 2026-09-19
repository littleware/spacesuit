---
id: FR-HOST-CONTROL-007-POOLS
aliases: []
type: fr
title: Lease and reset reusable worker pools
status: draft
module: host-control
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-07-20'
derived_from: [HLR-PLATFORM-005]
depends_on: [FR-HOST-CONTROL-005-CONCURRENCY]
applies_nfr: [NFR-PLATFORM-OPS-001, NFR-PLATFORM-PERF-002, NFR-PLATFORM-REL-001]
---

# FR-HOST-CONTROL-007-POOLS: Lease and reset reusable worker pools

This requirement is deferred under `SCOPE-036` and is not assigned to the
current execution graph. WP-013 does not implement or accept any part of it.

## Requirement statement

The system SHALL operate bounded reusable worker pools through atomic leases, bounded heartbeats, stale-holder recovery, quarantine, inspection, and a verified reset before every reassignment.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Clean worker reuse
```gherkin
Given a worker lease is released after a completed run
When the worker is considered for another run
Then reset and inspection prove prior workspace credentials processes mounts network and retained state absent before a new lease becomes active
```

### AC-2: Stale lease
```gherkin
Given a worker holder stops heartbeating beyond the configured lease bound
When pool recovery runs
Then the lease becomes stale and the worker is quarantined inspected and reset before any new lease is issued
```

### AC-3: Reset cannot be proven
```gherkin
Given reset or post-reset inspection fails or is unverifiable
When the pool evaluates that worker
Then the worker remains quarantined and pool capacity decreases without assigning it to another run
```

### AC-4: No recursive environment
```gherkin
Given a pool provisions or reuses a worker
When the worker executes a headless run
Then it remains a resource of one top-level environment and exposes no operation that creates another managed environment
```

## Data requirements

- Inputs: Pool capacity and explicit reset-scope policy, worker identities and
  ownership proofs, lease holder and expiry, heartbeat timestamps, prior run
  receipts, and current provider inspection. Resettable scopes include named
  `service-state`; `controller-journal` is never reset by worker reuse.
- Outputs: Pool and worker state, atomic lease record, quarantine reason, reset receipt, post-reset verification, and capacity change.
- Validation rules: Enforce configured capacity, issue at most one active lease
  per worker, recover only after the bounded stale threshold, reject
  `controller-journal` in reset scopes, and require exact selected-scope cleanup
  proof before reassignment.

## Error handling

- `OPS_CONFLICT` refuses a second active lease. `OPS_PARTIAL_STATE` or `OPS_OWNERSHIP_UNPROVEN` quarantines the worker and forbids automatic reuse.
- Heartbeat or inspection retries are bounded; expiration never by itself proves the prior workload stopped or its data was removed.

## Edge cases to test

1. heartbeat arrives at the expiry boundary while recovery acquires the lease lock.
2. holder process exits but descendant compute remains running.
3. reset succeeds while credential or network residue remains observable.
4. all workers are quarantined and callers wait or fail under bounded queue policy.

## Observability evidence

- Lease and heartbeat timelines, atomic holder transitions, pre/post reset inventories and sentinels, quarantine records, capacity and queue bounds, stale-recovery fault injection, and proof that no recursive environment operation occurred.

## Open questions

- None.
