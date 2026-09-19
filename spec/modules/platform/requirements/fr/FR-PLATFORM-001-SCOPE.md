---
id: FR-PLATFORM-001-SCOPE
aliases: []
type: fr
title: Govern release scope and gates
status: draft
module: platform
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-08-15'
derived_from: [HLR-PLATFORM-001, HLR-PLATFORM-004, HLR-PLATFORM-005, HLR-PLATFORM-006, HLR-PLATFORM-007]
depends_on: []
applies_nfr: [NFR-PLATFORM-OPS-002]
---

# FR-PLATFORM-001-SCOPE: Govern release scope and gates

## Requirement statement

The system SHALL classify every product outcome as v1, deferred, upstream, or
excluded and enforce the complete canonical required-gate registry, including
the Radio feasibility gate G1R and production gate G8R, with its exact
prerequisites and verdict rules.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Accepted gate
```gherkin
Given all required artifacts and real-cell evidence for a gate are complete
When the owner reviews the immutable gate report
Then the owner can record accepted and only the declared dependents become eligible
```

### AC-2: Gate is blocked
```gherkin
Given a prerequisite or required evidence source is unavailable and has not produced a pass or failure result
When the gate report is evaluated
Then the verdict is blocked and no scope or dependent work is waived or unlocked
```

### AC-3: Gate is rejected
```gherkin
Given a required criterion or cell failed was skipped or produced unverifiable evidence
When the gate report is evaluated
Then the verdict is rejected and no scope or dependent work is waived or unlocked
```

## Data requirements

- Inputs: Versioned scope dispositions, complete required-gate registry,
  dependency graph, required work-package revisions, required evidence
  inventory, and owner identity and verdict.
- Outputs: Deterministic eligibility state, immutable gate report, accepted/blocked/rejected verdict record, and exact list of newly eligible dependents.
- Validation rules: Every outcome has exactly one disposition; prerequisites are monotonic; optional evaluations cannot satisfy required evidence; only an owner-recorded accepted verdict unlocks declared dependents.

## Error handling

- `GATE_EVIDENCE_INCOMPLETE` yields blocked when required input is unavailable. `GATE_REQUIRED_CELL_FAILED` yields rejected for failed, skipped, or unverifiable required evidence.
- Gate evaluation may rerun only from a new immutable evidence set; it never edits scope or converts blocked/rejected to accepted automatically.

## Edge cases to test

1. optional evaluation offered as a substitute for a required row.
2. a later gate attempting to repair an earlier missing or rejected verdict.
3. the same work package or evidence revision listed under conflicting dispositions.
4. owner verdict recorded before the immutable report is complete.
5. Windows ARM64, Windows Server, Podman, remote Docker, Colima, Lima, or a
   general microVM backend presented as a v1 platform because an optional
   candidate was evaluated.
6. a company, foundation, separate organization, contributor license
   agreement, commercial account, or commercial control plane presented as a
   prerequisite for the complete open local v1 product.
7. bare interactive entry, project initialization, upstream IDE attachment,
   a custom IDE extension, a project-local Codex shim, and global Codex
   replacement lacking their distinct v1, deferred, or excluded dispositions.

## Observability evidence

- Scope and gate registry hashes, prerequisite graph evaluation, complete evidence inventory, immutable report digest, owner verdict identity and timestamp, and before/after eligibility list proving only declared dependents unlocked.

## Open questions

- None.
