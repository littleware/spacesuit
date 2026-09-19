---
id: FR-CONFIGURATION-POLICY-004-TARGETS
aliases: []
type: fr
title: Validate global target claims and paths
status: draft
module: configuration-policy
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-07-20'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-004]
depends_on: []
applies_nfr: [NFR-PLATFORM-REL-002, NFR-PLATFORM-SEC-001]
---

# FR-CONFIGURATION-POLICY-004-TARGETS: Validate global target claims and paths

## Requirement statement

The system SHALL normalize all filesystem, socket, port, namespace, and resource-name claims together and reject exact, case-equivalent, ancestor, descendant, reserved, and allocation collisions independent of declaration order.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Disjoint claims
```gherkin
Given all component targets are representable and globally disjoint
When target validation runs
Then one deterministic ordered claim set is emitted for provider realization
```

### AC-2: Overlapping targets
```gherkin
Given two declarations claim an ancestor and descendant or case-equivalent destination
When target validation runs in either input order
Then CFG_TARGET_COLLISION identifies both owners and no source is read or target created
```

## Data requirements

- Inputs: Every module's typed target claim, destination filesystem comparison rules, reserved target registry, and current allocation facts.
- Outputs: One deterministic ordered disjoint claim set, or a collision report naming both claim IDs, owners, normalized targets, and collision class.
- Validation rules: Compare paths, sockets, ports, namespaces, and resource names under their target-specific rules; declaration order never resolves overlap and validation reads no claimed source bytes.

## Error handling

- `CFG_TARGET_COLLISION` is non-retryable until a claim changes and reports every conflicting owner without selecting a winner.
- Unavailable allocation facts fail read-only discovery; no tentative target is created while validation is incomplete.

## Edge cases to test

1. exact, case-equivalent, ancestor, descendant, and reserved path collisions.
2. fixed-port collision versus automatic-port allocation.
3. equivalent namespace or provider resource names declared in reversed order.
4. Unicode, drive, UNC, symlink-resolved, and case-mode target fixtures where applicable.

## Observability evidence

- Permutation-stable ordered claim snapshots, pairwise collision reports with both owners, platform normalization fixtures, allocator race evidence, and source-access proof showing validation occurred before reads or creation.

## Open questions

- None.
