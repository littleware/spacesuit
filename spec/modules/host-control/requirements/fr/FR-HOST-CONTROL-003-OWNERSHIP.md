---
id: FR-HOST-CONTROL-003-OWNERSHIP
aliases: []
type: fr
title: Prove ownership before mutation and cleanup
status: draft
module: host-control
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-07-20'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-005]
depends_on: []
applies_nfr: [NFR-PLATFORM-REL-001, NFR-PLATFORM-SEC-001]
---

# FR-HOST-CONTROL-003-OWNERSHIP: Prove ownership before mutation and cleanup

## Requirement statement

The system SHALL authorize mutation, reset, garbage collection, and removal only for exact resources whose immutable owner ID, provider ID, creation nonce, and recorded receipt agree with current inspection.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Owned cleanup
```gherkin
Given a stopped ephemeral resource has matching immutable ownership proof
When authorized cleanup runs
Then only that exact resource is removed and an outcome receipt is appended
```

### AC-2: Forged or missing ownership
```gherkin
Given a name or mutable label matches but UID nonce or receipt does not
When cleanup evaluates the resource
Then OPS_OWNERSHIP_UNPROVEN stops deletion and reports review evidence
```

## Data requirements

- Inputs: Authorized mutation and scope, recorded ownership proof, provider ID, resource immutable ID or UID, creation nonce, receipt digest, and fresh provider inspection.
- Outputs: Per-resource ownership verdict, exact authorized mutation set, retained unproven set, and immutable mutation or refusal receipt.
- Validation rules: Require every immutable ownership field to agree; names, prefixes, mutable labels, handles, and proximity never authorize mutation; evaluate each resource independently.

## Error handling

- `OPS_OWNERSHIP_UNPROVEN` is non-retryable automatically and preserves the resource. A later retry requires new inspection or repaired recorded evidence, not a weaker comparison.
- A mismatch in one resource does not authorize or silently block unrelated proven-owned resources outside the requested atomic set.

## Edge cases to test

1. provider name or resource name reused after deletion.
2. missing or forged label on an otherwise similar resource.
3. matching labels with a different UID or creation nonce.
4. valid proof from another environment, provider, or plan revision.

## Observability evidence

- Recorded-versus-observed ownership comparison for every resource, provider inventory diffs, forged-label and reused-name fixtures, retained-resource proof, and exact mutation receipts for only the authorized IDs.

## Open questions

- None.
