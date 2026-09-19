---
id: TC-CON-WORKSPACE-001
aliases: []
type: testcase
title: Freeze and verify IFC-WORKSPACE-MANAGED-STATE-001
status: draft
module: workspace
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-07-20'
level: contract
verifies: [FR-WORKSPACE-001-ACQUIRE, FR-WORKSPACE-002-REFS, FR-WORKSPACE-003-DURABILITY, FR-WORKSPACE-004-BOUNDARY, IFC-WORKSPACE-MANAGED-STATE-001, NFR-PLATFORM-OPS-002]
spec_refs: [SPEC-WORKSPACE-001-MANAGED]
use_case_refs: []
automated_by: []
---

# TC-CON-WORKSPACE-001: Freeze and verify IFC-WORKSPACE-MANAGED-STATE-001

## Contract under test

- Contract ID: IFC-WORKSPACE-MANAGED-STATE-001; provider-root schema.json bundle.

## Preconditions

- The provider schema bundle for IFC-WORKSPACE-MANAGED-STATE-001 and every declared consumer revision are fixed.
- Positive, boundary, unknown-field, unknown-version, invalid-enum, missing-field, and stable-error fixtures exist.
- Canonical serialization and compatibility rules are available to all consumers in both supported host builds.

## Steps

1. Validate the provider-root schema against Draft 2020-12 and resolve every internal reference.
2. Round-trip canonical positive and boundary fixtures through every provider and consumer implementation.
3. Feed malformed, unsupported-version, unknown-field, contradictory, and
   stable-error fixtures to each reader and compare outcomes, including every
   typed ref kind plus omitted-ref advertised-default resolution, unknown,
   missing-kind, missing-value, and ambiguous untyped ref cases. Confirm the
   authored selector accepts omission while `WorkspacePlan` requires a
   resolved typed ref, exact commit, and ref-source provenance.
4. Verify `GitRemote` is a closed `{kind,url}` object and accepts HTTPS, SSH
   URI, and user-at-host SCP-like fixtures through Draft 2020-12 and the named
   Git-remote semantic validators. Reject raw `C:\repo`, `C:/repo`,
   `/srv/repo`, `./repo`, `../repo`, `\\server\share\repo`,
   `\\?\C:\repo`, and `file:///srv/repo` values, including those wrapped in a
   repository identity. Instrument credential, network, and storage boundaries
   and prove every invalid source is rejected before I/O.
5. Run old-reader/new-writer and new-reader/old-writer fixtures for every supported compatibility pair.
6. Regenerate typed bindings and compare schema fingerprints, committed fixtures, redaction behavior, and generated-contract drift.

## Expected results

- All consumers accept exactly the same valid values and reject the same invalid or unsupported values with stable typed errors.
- Canonical public values round-trip without semantic loss and never serialize secret bytes or host-private paths.
- Additive and breaking changes follow the declared versioning policy; unsupported major versions fail rather than degrade.
- The provider-root fingerprint changes if and only if the published contract bundle changes.

## Test data

- Schema bundle, typed HTTPS/SSH and rejected filesystem-source fixtures,
  credential/network/storage I/O spies, canonical positive and negative
  fixtures, compatibility-pair fixtures, generated bindings, and secret/path
  sentinels.

## Evidence / observability

- Schema validation log, pre-I/O invalid-source rejection evidence,
  per-consumer conformance report, round-trip snapshots, compatibility matrix,
  fingerprint, and zero redaction leaks.
