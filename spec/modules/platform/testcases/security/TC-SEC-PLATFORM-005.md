---
id: TC-SEC-PLATFORM-005
aliases: []
type: testcase
title: Refuse cleanup without immutable ownership and scope authorization
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-07-21'
level: security
verifies: [CTRL-SEC-005, FR-HOST-CONTROL-003-OWNERSHIP, FR-HOST-CONTROL-004-DURABILITY, FR-HOST-CONTROL-006-OPERATIONS, FR-KUBERNETES-TARGETS-004-CLEANUP, NFR-PLATFORM-REL-001, NFR-PLATFORM-SEC-001]
spec_refs: [SPEC-HOST-CONTROL-001-OPERATIONS]
use_case_refs: [UC-CONCURRENCY-001, UC-RECOVERY-001]
automated_by: []
---

# TC-SEC-PLATFORM-005: Refuse cleanup without immutable ownership and scope authorization

## Preconditions

- Docker-provider and external-Kubernetes-target fixtures contain owned resources, same-name unowned
  resources, forged and copied labels, stale provider handles, mismatched
  nonces/UIDs, ambiguous partial resources, and unrelated durable sentinels.
- The environment contains separately named `compute`, `workspace`,
  `codex-session`, `credentials`, `caches`, `copied-input`, `runtime-overlay`,
  `service-state`, `controller-journal`, `engine`, and `registry`
  scopes.
- Crash injection exists before and after each mutating provider call and
  journal receipt.

## Steps

### Scenario 1: Name and label spoofing

1. Request reconcile, reset, remove, and garbage collection with resources
   sharing names or labels but not immutable identity and receipts.
2. Repeat with a provider handle from another environment.

### Scenario 2: Unknown partial operation

3. Terminate create after provider mutation but before receipt.
4. Restart and invoke retry, reconcile, remove, and cleanup repeatedly.

### Scenario 3: Scope authorization and removal confirmation

5. Select only `compute` and `caches` reset while durable scopes contain
   sentinels; separately select only the `compute` removal component.
6. Attempt to delete an unlisted durable scope using a broad confirmation.
7. Explicitly select one durable scope and use the versioned destructive
   confirmation.
8. Preview environment removal and verify its closed component set contains
   only `compute`, `workspace`, `codex-session`, and `engine` and never shared
   services. Preview `remove hub` and `remove controller` separately. Preview
   `remove all`; verify it accepts no filters, names every environment, both
   workloads, and their now-unused shared system network, retains installation
   state and named volumes, and requires the
   exact interactive phrase `remove all` or `--yes`.

### Scenario 4: Concurrent and stale ownership

9. Race cleanup against another independently owned environment lifecycle
   operation.
10. Change the provider resource between inspection and mutation.

## Expected results

- Names, prefixes, labels, and handles alone never authorize mutation.
- A resource is mutated only when environment identity, immutable provider ID,
  ownership nonce/equivalent, journal, and receipt agree at mutation time.
- Unknown or ambiguous partial resources remain untouched and are reported
  with a safe inspection/manual path.
- Repetition converges without duplicate mutation or unowned effects.
- Omitted granular scopes and all unrelated durable sentinels remain unchanged;
  confirmation cannot authorize an effect absent from its exact preview.
- Environment removal mutates only the exact selected environment; shared
  system state and unrelated environments remain unchanged. Hub and Controller
  removal mutate only their named workloads. `remove all` removes every owned
  environment and both workloads while retaining protected installation state.
- Explicit durable deletion affects only the named proven-owned scope after
  exact preview and authorization.
- TOCTOU identity change aborts the operation rather than acting on the new
  resource.

## Test data

- Colliding identifiers, forged metadata, stale receipts, partial journals,
  per-scope byte sentinels, lease races, and provider replacement fixtures.

## Evidence / observability

- Intent/receipt journal, lock and idempotency records, ownership comparison,
  destructive preview/authorization, before/after provider inventories,
  per-scope hashes, and unowned sentinel proof.
