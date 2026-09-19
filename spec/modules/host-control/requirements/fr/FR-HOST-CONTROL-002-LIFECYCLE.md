---
id: FR-HOST-CONTROL-002-LIFECYCLE
aliases: []
type: fr
title: Manage identity lifecycle and journal recovery
status: draft
module: host-control
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-08-16'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-005]
depends_on: []
applies_nfr: [NFR-PLATFORM-OPS-001, NFR-PLATFORM-REL-001]
---

# FR-HOST-CONTROL-002-LIFECYCLE: Manage identity lifecycle and journal recovery

## Requirement statement

The system SHALL assign immutable project, environment, operation, and resource identities and journal intent and observed receipts so lifecycle operations reconcile safely after any partial failure.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Idempotent retry
```gherkin
Given a controller process terminates after provider mutation but before final outcome
When the same operation is retried
Then journal and provider inspection reconcile the exact owned state without duplicate resources
```

### AC-2: Unknown partial state
```gherkin
Given a receipt is missing and provider state cannot be proven
When reconcile runs
Then the environment remains partial or failed and is not declared ready or cleaned blindly
```

### AC-3: Closed admission for every network namespace
```gherkin
Given a restricted local environment is created restarted restored or assigned a new network namespace
When the trusted admission supervisor starts with a fresh one-use nonce
Then project code Codex hooks exec and credentials remain blocked until the pinned setup helper has installed and proved the kernel policy exited and been removed and final external verification passes for that exact namespace
```

## Data requirements

- Inputs: Immutable project, environment, operation, admission-epoch, boot-nonce,
  and network-namespace IDs; resolved plan fingerprint; intended state
  transition; idempotency key; prior journal; helper and policy receipts; and
  current provider inspection facts.
- Outputs: Append-only intent, progress, helper-exit/removal, policy,
  admission-release, receipt, compensation, and terminal journal records plus
  reconciled lifecycle state.
- Validation rules: Journal intent durably before mutation, bind every receipt
  to the operation, plan, admission nonce, and namespace, inspect before
  repeating an uncertain step, never release admission from stale evidence,
  and never convert unknown partial state to ready or absent.

## Error handling

- `OPS_PARTIAL_STATE` requires inspection and explicit reconciliation. `OPS_BACKEND_FAILURE` is retryable only when the provider classifies the same idempotent step as safe.
- User hooks and external effects are never assumed idempotent; they require their declared retry or compensation rule.

## Edge cases to test

1. crash before provider call, after mutation, and before receipt persistence.
2. host or runtime restart during create, start, stop, and remove.
3. duplicate request delivery with the same and a different idempotency key.
4. corrupt final record with intact prior journal segments.
5. project entrypoint, credential, Codex, hook, attach, or exec races the setup helper.
6. helper fails, targets the wrong namespace, or remains after nominal success.
7. automatic restart, checkpoint restore, provider restart, late attachment,
   or namespace recreation attempts to reuse a prior admission receipt.

## Observability evidence

- Durable journal ordering, checksums and operation IDs, before/after provider inventories at every crash point, duplicate-resource counts, reconciled terminal state, and proof that unknown partial resources were retained for review.

## Open questions

- None.
