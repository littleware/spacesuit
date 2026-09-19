---
id: FR-CONFIGURATION-POLICY-005-CHANGE
aliases: []
type: fr
title: Classify plan changes and configuration evolution
status: draft
module: configuration-policy
owners: ['@emyhrer']
priority: must
risk: medium
created: '2026-07-20'
updated: '2026-07-20'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-005]
depends_on: []
applies_nfr: [NFR-PLATFORM-OPS-002, NFR-PLATFORM-REL-001]
---

# FR-CONFIGURATION-POLICY-005-CHANGE: Classify plan changes and configuration evolution

## Requirement statement

The system SHALL classify each plan change as hot, restart, recreate, rebuild,
or immutable and emit only a fully redacted diff while making schema migration
explicit, previewable, source-control friendly, and never silent.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Preview change
```gherkin
Given a current plan and a valid changed configuration are available
When a plan diff is requested
Then every changed field has provenance action affected scope and stale-grant removal requirement
```

### AC-2: Unsupported migration
```gherkin
Given a document uses an unsupported schema version
When normal operation is requested
Then the operation refuses and offers a separate preview that preserves the original file
```

### AC-3: Diff is safe to emit
```gherkin
Given changed configuration provenance or stale grants originate at host-private paths
When a plan diff or dry-run preview is emitted
Then every record is marked redacted provenance and IDs are digests and each change path is canonical structural canonical capability or digest-only
```

## Data requirements

- Inputs: Current resolved plan, newly compiled candidate plan, source provenance, supported schema-version window, and explicit migration rules.
- Outputs: A redacted field-level plan diff with digest-only old/new provenance
  and stale-removal IDs, safe canonical/digested paths, required action,
  affected durability scopes, stale-grant removal requirements, and a
  non-mutating migration preview when applicable.
- Validation rules: Every diff, change, and stale-removal record is closed and
  carries `redacted: true`. Capability fields use `CanonicalCapabilityPath`;
  filesystem syntax, URIs, traversal, unknown capability roots, and arbitrary
  path/value strings are invalid. Compute the maximum lifecycle action
  deterministically; migrations never edit the source during preview or enable
  a capability, change repository identity, or delete state implicitly.

## Error handling

- Unsupported schema versions return `CFG_SCHEMA_INVALID` during normal operation and offer only a separate preview when a declared migration path exists.
- A candidate plan that fails capability or target validation produces no actionable diff and leaves the current plan and source file unchanged.

## Edge cases to test

1. permission tightening requires stale-grant removal before verification.
2. `latest` resolves differently only for a new session and does not mutate the active pair.
3. a rebuild-class image change and a recreate-class workspace change occur together.
4. migration preview is interrupted or run repeatedly against the same source bytes.
5. Windows and Unix source-path sentinels are attempted in change path,
   provenance source/pointer, stale capability, or removal ID fields.

## Observability evidence

- Golden field-level diffs, maximum-action ordering tests, stale-grant manifests, before/after source hashes proving preview is non-mutating, and migration fixtures proving grants and retained scopes do not change silently.

## Open questions

- None.
