---
id: FR-PROJECTIONS-006-RADIO
aliases: []
type: fr
title: Project only bounded owned Radio attachments
status: draft
module: projections
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-14'
updated: '2026-08-14'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-007]
depends_on: [FR-PROJECTIONS-001-INPUTS, FR-PROJECTIONS-005-REFRESH]
applies_nfr: [NFR-PLATFORM-PRIV-002, NFR-PLATFORM-SEC-003]
---

# FR-PROJECTIONS-006-RADIO: Project only bounded owned Radio attachments

## Requirement statement

The projections module SHALL materialize an authorized Radio attachment only
from a completed controller-owned staging handle into an owned, read-only,
job-scoped environment target bound to the exact attachment ID and digest;
SHALL create exactly one system-owned writable result-drop root at the fixed
controlled location for that job; and SHALL never project a provider
credential, bearer URL, untrusted source path, arbitrary destination,
executable grant, or attachment/result root from another binding, job,
project, or expired TTL.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Valid job attachment

```gherkin
Given host control supplies a complete owned staging handle and descriptor for the exact Radio job
When projections validates its digest size target and binding
Then it materializes the bytes read-only at the controlled job attachment root
And returns a secret-free receipt bound to the exact IDs and digest
```

### AC-2: Escaping or stale attachment

```gherkin
Given a descriptor is expired mismatched incomplete writable cross-job cross-project or names an arbitrary path URL or credential
When projection validation runs
Then no environment target is created and only proven-owned partial output is removed
```

### AC-3: Disabled Radio

```gherkin
Given Radio is disabled or the binding plan no longer matches
When an attachment descriptor is presented
Then no source is read and no target or receipt is created
```

### AC-4: Fixed result-drop root

```gherkin
Given an authorized Radio job starts under the exact binding and plan
When projections creates its result-drop root
Then the target is derived only from the controlled Radio job root and job ID
And only the environment may write it while the controller retains an opaque owned root handle for bounded post-turn enumeration
```

## Data requirements

- Inputs: projection/job/binding/attachment IDs, opaque owned staging handle,
  content digest, byte length, controlled absolute environment target,
  read-only constant, result-root identity, frozen result limits, expiry, and
  plan fingerprint.
- Outputs: materialization receipt and owned read-only input target with an optional
  sanitized inert display label marked untrusted; no raw original filename,
  provider URL/token, host path, or message body; plus an owned result-root
  receipt and controller-validated result artifact receipts.
- Validation rules: controlled input and result roots, exact
  identity/digest/size, active TTL/binding/plan, regular bytes, no
  link/reparse/device semantics, direct result children only, and frozen
  count/per-file/aggregate result limits.

## Error handling

- Missing, partial, changed, expired, mismatched, or unowned staging fails
  closed without a fallback path or broader source read.

## Edge cases to test

1. Staging handle replay across two jobs.
2. Link or reparse swap before materialization.
3. Digest/length changes during copy.
4. Radio is disabled after download but before publication.
5. Result-root path substitution, nested result, symlink swap, and aggregate
   limit crossing.

## Observability evidence

- Ownership and read-only inspection, source/target identity digests, byte
  counts, receipts, cross-binding negative matrix, and provider-token scans.

## Open questions

- None; exact candidate limits are frozen in `RadioV1Limits` and verified by
  WP-020 after owner G0 acceptance.
