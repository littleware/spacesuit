---
id: FR-BACKEND-DOCKER-004-PLATFORM
aliases: []
type: fr
title: Adapt paths ports ownership and inspection
status: draft
module: backend-docker
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-08-16'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-004]
depends_on: []
applies_nfr: [NFR-PLATFORM-OPS-001, NFR-PLATFORM-REL-002]
---

# FR-BACKEND-DOCKER-004-PLATFORM: Adapt paths ports ownership and inspection

## Requirement statement

The system SHALL preserve typed macOS and native Windows path semantics,
allocate collision-free ports and resources, prove the provider capabilities
needed for single-primary-container admission and kernel enforcement, inspect
effective state, and clean only exact owned objects across every required
local runtime cell.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Required path matrix
```gherkin
Given spaces Unicode long case symlink and supported platform-specific paths are declared
When each required real cell realizes them
Then observed read/write behavior matches the requested access without silent rewrite
```

### AC-2: Unrepresentable path
```gherkin
Given a declared sharing permission UNC symlink case or path type cannot be realized safely
When provider path validation runs
Then DKR_PATH_UNREPRESENTABLE blocks runtime mutation without rewriting the path
```

### AC-3: Ownership mismatch during cleanup
```gherkin
Given a discovered resource has the expected name but its immutable identity differs from the recorded receipt
When cleanup evaluates that resource
Then DKR_OWNERSHIP_MISMATCH is reported and the resource is retained
```

### AC-4: Race-safe port allocation
```gherkin
Given two concurrent environments request automatic host ports and another request names a fixed occupied port
When allocations are committed
Then the automatic requests receive distinct recorded ports and the fixed collision fails without rebinding broadly
```

### AC-5: Restricted provider cell
```gherkin
Given a restricted plan requires a verified policy-containment verdict
When Docker Desktop or OrbStack capability discovery and admission run
Then the provider proves namespace setup and identity atomic IPv4 and IPv6 nftables installation event and settings observation admission supervision helper removal restart and restore re-gating and the protocol-opaque exec attach tunnel or the cell fails as unsupported or unverifiable
```

## Data requirements

- Inputs: Typed host-path declarations and filesystem facts, target runtime-cell
  claims, automatic or fixed port requests, runtime inventory, ownership
  receipts, required platform-cell identity, and complete network-enforcement
  capability observations.
- Outputs: Realized path mappings, atomic allocation receipts, effective-state
  inspection facts, enforcement-capability report, helper-destruction receipt,
  and an ownership-proven cleanup diff.
- Validation rules: Preserve path types and requested access exactly; reject
  unsafe sharing, case, symlink, UNC, or drive semantics; reserve ports
  atomically; require immutable resource identity to match its receipt before
  cleanup; and reject a verified restricted plan if any required enforcement
  capability is missing, false, stale, or ambiguous.

## Error handling

- `DKR_PATH_UNREPRESENTABLE` is non-retryable until the declaration or host sharing state changes.
- `DKR_OWNERSHIP_MISMATCH` forbids automatic cleanup of the disputed resource.
- Only dynamic port allocation may retry a collision; a requested fixed port fails deterministically and is never silently changed.

## Edge cases to test

1. Multiple Windows drives, drive-letter case variants, supported UNC paths, and long Unicode paths.
2. Case-insensitive collisions on macOS and Windows with case-sensitive container paths.
3. Symlink targets crossing an undeclared boundary or changing between validation and realization.
4. Concurrent automatic allocations, fixed-port contention, and a stale receipt naming a reused resource.
5. Enhanced Container Isolation or user-namespace behavior prevents the
   helper from joining or proving the final namespace.
6. Provider restart, checkpoint restore, automatic restart, proxy or VPN
   change, IPv6 change, or a late attachment bypasses the admission supervisor
   or escapes event observation.
7. A direct container port is published for app-server instead of the required
   protocol-opaque exec/attach tunnel to host loopback.

## Observability evidence

- Required-cell path-matrix results record requested and observed read/write semantics without host-path contents.
- Port-allocation receipts record address, port, owner, allocation mode, and release outcome.
- Provider inventory and immutable ownership receipts support an exact before/after cleanup residue diff.
- Per-cell enforcement-capability reports and fault-injection receipts prove
  one persistent primary container, zero persistent Spacesuit policy sidecars,
  helper removal, closed admission, and re-gating after every namespace change.

## Open questions

- None.
