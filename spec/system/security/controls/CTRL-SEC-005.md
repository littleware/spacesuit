---
id: CTRL-SEC-005
aliases: []
type: security-control
title: Immutable ownership and scoped destructive mutation
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-07-20'
satisfies_nfrs: [NFR-PLATFORM-REL-001, NFR-PLATFORM-SEC-001]
compliance: []
scope: system
---

# CTRL-SEC-005: Immutable ownership and scoped destructive mutation

## Control intent

Prevent cleanup, reset, retry, and reconciliation from mutating unowned,
ambiguous, or unselected durable resources.

## Implementation guidance

- Journal intent before mutation and immutable provider identity and receipt
  after observation.
- Require environment identity, provider UID/ID, ownership nonce or equivalent,
  and recorded receipt to agree; names, prefixes, and labels alone are display
  metadata.
- Inspect unknown partial state before retry. Leave ambiguous resources
  untouched and report them.
- Preview each selected durability scope and require explicit destructive
  authorization before deleting durable state; omitted scopes remain intact.
- Use stable idempotency keys and bounded compensation only for controller-owned
  operations declared safe to repeat.

## Verification

- Execute `TC-SEC-PLATFORM-005` with forged labels, colliding names, stale
  receipts, interrupted creates, and unowned sentinels.

## Evidence

- Before/after inventories, journal and receipt chain, ownership comparison,
  authorization record, durable-scope hashes, and untouched sentinel proof.
