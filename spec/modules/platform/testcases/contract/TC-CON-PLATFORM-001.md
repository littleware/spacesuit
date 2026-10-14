---
id: TC-CON-PLATFORM-001
aliases: []
type: testcase
title: Migrate every public contract without silent authority or data changes
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-13'
level: contract
verifies: [FR-CONFIGURATION-POLICY-005-CHANGE, FR-PLATFORM-003-RELEASE, IFC-PLATFORM-PUBLIC-CONTENT-001, NFR-PLATFORM-OPS-002]
spec_refs: [SPEC-CONFIGURATION-POLICY-001-PLAN, SPEC-PLATFORM-001-RELEASE, SPEC-PLATFORM-002-DOCUMENTATION]
use_case_refs: [UC-RECOVERY-001]
automated_by: []
---

# TC-CON-PLATFORM-001: Migrate every public contract without silent authority or data changes

## Preconditions

- Representative supported prior releases provide configuration, state,
  interface, output, evidence, compatibility, public-content, and release
  fixtures.
- Durable workspace and authority snapshots exist before each migration.

## Steps

1. Preview each supported migration and record source and target versions, data scopes, authority delta, backups, and rollback disposition.
2. Run new-reader/old-writer and old-reader/new-writer combinations for the declared window.
3. Interrupt migration at each write boundary and recover from the retained artifact.
4. Attempt unknown versions, breaking schemas without migration, capability-enabling deltas, repository-source changes, durable deletion, and secret exposure.
5. Repeat successful migration and verify idempotency, then execute documented rollback where supported.
6. Validate the public-content provider schema against Draft 2020-12; round-trip
   manifests through every consumer; reject duplicate page, claim, path,
   anchor, and asset export identities, orphaned references, missing owners,
   unversioned runnable examples, missing evidence bindings, and incomplete
   asset provenance. Verify the exact closed headline and subline and reject a
   manifest-declared public surface containing Unicode `U+2014`, `&mdash;`,
   `&#8212;`, or `&#x2014;`.

## Expected results

- No migration runs silently, broadens authority, changes repository identity, deletes durable state, or exposes a secret.
- Unknown or unsafe versions fail with a recovery path.
- Interrupted and repeated migrations preserve acknowledged state and converge to the documented version.
- Every shipped example and fixture validates against its publishing release.
- Page, claim, and asset IDs migrate explicitly, and README, documentation, and
  future website consumers resolve the same canonical record without semantic
  drift.

## Test data

- Version-pair matrix, migration backups, interrupted-write fault points,
  authority snapshots, durable workspace sentinels, public-content manifests,
  and positive, boundary, duplicate, orphan, and invalid-provenance schema
  fixtures.

## Evidence / observability

- Preview and result records, schema validation and consumer conformance logs,
  manifest fingerprints, versioned snapshots, recovery/rollback proof,
  workspace comparisons, and zero silent grant, claim, or data changes.
