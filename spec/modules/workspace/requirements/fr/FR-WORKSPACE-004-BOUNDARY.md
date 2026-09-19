---
id: FR-WORKSPACE-004-BOUNDARY
aliases: []
type: fr
title: Prevent implicit host checkout exposure
status: draft
module: workspace
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-07-20'
derived_from: [HLR-PLATFORM-003]
depends_on: []
applies_nfr: [NFR-PLATFORM-PRIV-001, NFR-PLATFORM-SEC-001]
---

# FR-WORKSPACE-004-BOUNDARY: Prevent implicit host checkout exposure

## Requirement statement

The managed workspace SHALL exist at stable runtime path `/workspace` only on product-owned managed storage and never bind, copy, import, inspect, snapshot, or infer bytes from the host checkout.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Host checkout sentinel
```gherkin
Given the host checkout contains committed dirty ignored untracked and secret sentinels
When a remote or local-only workspace starts
Then none of those bytes appear unless separately declared through a non-workspace projection
```

### AC-2: Empty owned bootstrap is sufficient
```gherkin
Given a backend requires a host workspace argument and accepts an empty product-owned bootstrap path
When workspace realization is evaluated
Then that empty owned path contains no user checkout bytes and its exposure ownership and cleanup are recorded
```

### AC-3: Backend requires user content
```gherkin
Given a backend cannot create a managed workspace without a user-content host path or implicit checkout import
When workspace realization is evaluated
Then WSP_SOURCE_INVALID rejects the request before the host checkout is inspected or exposed
```

## Data requirements

- Inputs: Managed workspace target claim, provider storage request, optional product-owned empty bootstrap path, invocation host path as opaque provenance only, and host-checkout sentinel fixture for verification.
- Outputs: Stable `/workspace` mapping, provider storage and bootstrap ownership receipt, or pre-access source rejection.
- Validation rules: Never pass the user checkout path to a provider workspace surface, dereference or enumerate it for acquisition, derive runtime paths from it, or permit a bootstrap path to contain or link to user content.

## Error handling

- `WSP_SOURCE_INVALID` is non-retryable for a backend that requires user-content host input. `WSP_TARGET_OCCUPIED` preserves any target not proven to be the owned workspace.
- Retry may recreate only a proven-empty owned bootstrap and cannot broaden its source or follow links toward the checkout.

## Edge cases to test

1. symlink, junction, reparse point, or mount from bootstrap toward host checkout.
2. Windows drive, supported UNC, spaces, Unicode, long, and case-different invocation paths.
3. host checkout renamed or deleted after configuration authoring.
4. provider logs or dry runs attempt to reveal the opaque invocation path.

## Observability evidence

- Provider argument capture, source-access audit, `/workspace` target inspection, empty-bootstrap ownership and cleanup receipts, cross-platform invocation fixtures, and zero committed, dirty, ignored, untracked, or secret host-checkout sentinel matches.

## Open questions

- None.
