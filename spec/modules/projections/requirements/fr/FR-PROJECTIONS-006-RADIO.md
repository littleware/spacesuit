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
updated: '2026-10-08'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-007]
depends_on: [FR-PROJECTIONS-001-INPUTS, FR-PROJECTIONS-005-REFRESH]
applies_nfr: [NFR-PLATFORM-PRIV-002, NFR-PLATFORM-SEC-003]
---

# FR-PROJECTIONS-006-RADIO: Project only bounded owned Radio attachments

## Requirement statement

The projections module SHALL materialize an authorized Radio attachment only
from a completed controller-owned staging handle into an owned,
job-scoped environment target bound to the exact attachment ID and digest and
the provider's explicit file-trust contract; SHALL create exactly one owned
writable result-drop root at the fixed
controlled location for that job; and SHALL never project a provider
credential, bearer URL, untrusted source path, arbitrary destination,
executable grant, or attachment/result root from another binding, job,
project, or expired TTL.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Valid job attachment

```gherkin
Given host control supplies a complete owned staging handle and descriptor for the exact Radio job
When projections validates its digest size target and binding
Then it materializes the bytes at the controlled job attachment root under the declared file-trust contract
And returns a secret-free receipt bound to the exact IDs and digest
And Docker retains protected read-only publication while Kubernetes explicitly reports runtime-user-untrusted snapshot bytes
```

### AC-2: Escaping or stale attachment

```gherkin
Given a descriptor is expired mismatched incomplete violates its declared file-trust contract crosses job or project boundaries or names an arbitrary path URL or credential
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
  file-trust/read-only binding, result-root identity, frozen result limits, expiry, and
  plan fingerprint.
- Outputs: materialization receipt and owned input target with an optional
  sanitized inert display label marked untrusted; no raw original filename,
  provider URL/token, host path, or message body; plus an owned result-root
  receipt and controller-validated result artifact receipts.
- Validation rules: controlled input and result roots, exact
  identity/digest/size, active TTL/binding/plan, regular bytes, no
  link/reparse/device semantics, direct result children only, and frozen
  count/per-file/aggregate result limits.

`protected-publisher` (the default for existing Docker plans) requires read-only
publication. Kubernetes declares `runtime-user-untrusted`: the non-root session
endpoint returns a bounded inspected snapshot or visible race/failure, without
promising that the agent cannot edit its own input/output between operations.
Such bytes carry no authentication, routing, permission or lifecycle authority.
The session wire remains v3; shared authorization and exact cleanup remain.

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

- Ownership, declared file-trust and access inspection, source/target identity digests, byte
  counts, receipts, cross-binding negative matrix, and provider-token scans.

## Open questions

- None; exact candidate limits are frozen in `RadioV1Limits` and verified by
  WP-020 after owner G0 acceptance.
