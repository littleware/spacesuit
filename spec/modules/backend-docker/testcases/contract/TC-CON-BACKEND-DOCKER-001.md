---
id: TC-CON-BACKEND-DOCKER-001
aliases: []
type: testcase
title: Freeze and verify IFC-BACKEND-DOCKER-PROVIDER-001
status: draft
module: backend-docker
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-08'
level: contract
verifies: [FR-BACKEND-DOCKER-001-REALIZE, FR-BACKEND-DOCKER-002-ENGINE, FR-BACKEND-DOCKER-004-PLATFORM, IFC-BACKEND-DOCKER-PROVIDER-001, NFR-PLATFORM-OPS-002]
spec_refs: [SPEC-BACKEND-DOCKER-001-PROVIDER]
use_case_refs: []
automated_by: []
---

# TC-CON-BACKEND-DOCKER-001: Freeze and verify IFC-BACKEND-DOCKER-PROVIDER-001

Current G6 contract execution covers the four deny/raw and private deny/allow
combinations. Reserved mediated and GPU shapes may be round-tripped as
compatibility data, but they have no positive runtime-realization cell.

## Contract under test

- Contract ID: IFC-BACKEND-DOCKER-PROVIDER-001; provider-root schema.json bundle.

## Preconditions

- The provider schema bundle for IFC-BACKEND-DOCKER-PROVIDER-001 and every declared consumer revision are fixed.
- Positive, boundary, unknown-field, unknown-version, invalid-enum, missing-field, and stable-error fixtures exist.
- Canonical serialization and compatibility rules are available to all consumers in both supported host builds.

## Steps

1. Validate the provider-root schema against Draft 2020-12 and resolve every internal reference.
2. Round-trip canonical positive and boundary fixtures through every provider and consumer implementation.
3. Feed malformed, unsupported-version, unknown-field, contradictory, and
   stable-error fixtures to each reader and compare outcomes. Exercise every
   canonical Docker scope/disposition pair on request intents, resource
   handles, inspection facts, and destructive-scope authorization; reject all
   invalid pairings and `controller-journal`. Exercise host raw with every raw
   endpoint kind, mediated with only the closed native binding, and deny
   without endpoint or mediation identity. Reject mode/field inversions, raw
   transports or Docker-compatible APIs under mediation, and end-to-end
   endpoint, policy, or evidence identity drift. Use the exact rendered
   initialization-template selected-backend raw grant as a positive fixture,
   a closed mediated fixture, and a strict explicit deny as the
   negative-authority fixture.
4. Run old-reader/new-writer and new-reader/old-writer fixtures for every supported compatibility pair.
5. Exercise rootless/rootful identities, storage drivers, active and null
   snapshotters, plus supported/unsupported/unverifiable private-engine
   discovery and its exact privilege requirements. Reject missing facts,
   requirements outside resolved authority, and preflight-to-create drift.
6. Round-trip every runtime-security field and GPU grant. Reject `ALL` or
   `SYS_PTRACE` in generic capability-add, capability add/drop conflicts,
   unacknowledged unconfined seccomp, missing custom-profile digest, unknown or
   widened namespaces, and GPU vendor/device/function substitution.
   Bind the qualified development seccomp profile using the existing custom
   digest and inspect its exact policy content. Reject changed/unknown profile
   digests. Prove that an unchanged retained Docker-default container is reused
   without replacement when the creation default changes.
7. Round-trip the required network-enforcement capability report. Reject any
   fixture that omits shared-namespace setup, namespace inspection, atomic
   nftables, both address families, event/provider-state observation,
   admission supervision, setup-instance-removal proof, restart/restore re-gating, or
   the protocol-opaque exec/attach tunnel.
8. Regenerate typed bindings and compare schema fingerprints, committed fixtures, redaction behavior, and generated-contract drift.
   Compare all ten common envelope definitions with host-control and independently
   rehash both published fingerprints. Accept the shared Radio component and
   reject unknown components or a mismatched fingerprint. WP-026's existing
   `acceptance.py check` executes this bounded schema check; its K31 requires
   working Radio journeys on both concrete providers after runtime extraction.

## Expected results

- All consumers accept exactly the same valid values and reject the same invalid or unsupported values with stable typed errors.
- Canonical public values round-trip without semantic loss and never serialize secret bytes or host-private paths.
- Every Docker provider surface accepts the same canonical durability pairs,
  never accepts the controller journal, and keeps destructive authority
  separate from retention. Raw and mediated endpoint identity is byte-stable
  in canonical form from plan through observation; mediated also preserves its
  closed binding and deny carries neither. Daemon mode,
  storage driver, snapshotter, private-engine requirements, runtime-security,
  and GPU values survive round trip without omission, widening, or fallback.
- The initialization-template raw grant is reported as explicit
  host-administrative authority, never an ambient provider default or an
  isolation claim. Mediation is policy-mediated only when all raw paths are
  absent and child admission is validate-enroll-then-start. The strict deny
  carries no endpoint and requires complete negative evidence from every
  governed origin.
- A valid restricted fixture has one persistent primary container, zero
  persistent control-plane sidecars, one-use admission, conclusive helper
  destruction, and re-gating for every recreated namespace.
- The contract exposes no v1 shared-volume grant and cannot serialize
  cross-environment volume ownership as a supported value.
- Additive and breaking changes follow the declared versioning policy; unsupported major versions fail rather than degrade.
- The provider-root fingerprint changes if and only if the published contract bundle changes.

## Test data

- Schema bundle, canonical positive and negative fixtures, rootless/rootful and
  storage/snapshotter matrices, runtime-security and GPU pairwise/conflict
  fixtures, unknown-sharing-field fixtures, four active deny/raw host/private
  combinations plus reserved
  mediated compatibility values, admission/helper/restart/restore
  fixtures, enforcement-capability reports, compatibility-pair fixtures,
  generated bindings, and secret/path/raw-device sentinels.

## Evidence / observability

- Schema validation log, per-consumer conformance report, round-trip snapshots, compatibility matrix, fingerprint, and zero redaction leaks.
