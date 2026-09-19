---
id: TC-CON-RADIO-002
aliases: []
type: testcase
title: Freeze the Radio extensions to plan host control and projections
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-08-14'
level: contract
verifies: [FR-CONFIGURATION-POLICY-007-RADIO, FR-HOST-CONTROL-008-RADIO, FR-PROJECTIONS-006-RADIO, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-PROJECTIONS-MATERIALIZATION-001]
spec_refs: [SPEC-CONFIGURATION-POLICY-001-PLAN, SPEC-HOST-CONTROL-001-OPERATIONS, SPEC-PROJECTIONS-001-MATERIALIZATION, SPEC-RADIO-001-CORE]
use_case_refs: [UC-RADIO-001]
automated_by: []
---

# TC-CON-RADIO-002: Freeze the Radio extensions to plan host control and projections

## Contract under test

- The Radio-specific records in `IFC-CONFIGURATION-POLICY-PLAN-001`,
  `IFC-HOST-CONTROL-OPERATIONS-001`, and
  `IFC-PROJECTIONS-MATERIALIZATION-001`.

## Preconditions

- WP-020 owns canonical positive, boundary, disabled, suppressed,
  wrong-caller, stale-binding, durability, and attachment fixtures for the
  three production Radio extensions.
- The pre-Radio contract suites and reports owned by WP-002, WP-003, and WP-008
  are immutable inputs; this test does not add obligations to their earlier
  gates or alter their evidence.

## Steps

1. Validate all three provider-root schemas against JSON Schema Draft 2020-12
   and resolve every internal reference.
2. Compile omitted, disabled, enabled, and ancestor-suppressed Radio
   configuration. Verify only explicit enabled configuration can produce the
   canonical Radio component plan and that disabled/suppressed cases resolve no
   credential, connector, binding, state, spool, staging, or driver effect.
3. Round-trip each Radio host-control operation with its exact caller, scope,
   pairing/binding fields, plan-fingerprint rule, result family, and destructive
   authorization rule. Exercise the canonical `radio-state`, `radio-spool`,
   and `radio-staging` durability dispositions, including the adapter-private
   ingress partition inside the TTL-bound spool.
4. Round-trip one immutable Radio attachment projection for the exact
   projection, job, binding, attachment, owned source, digest, size, controlled
   absolute target, expiry, and plan fingerprint. Round-trip one
   `RadioResultDropPlan` and `RadioResultArtifactReceipt` with the exact fixed
   job root, owned root handle, constant 10/100-MiB/250-MiB result ceilings,
   expiry, and plan fingerprint.
5. Reject provider fields or tokens in the plan, provider/agent-originated host
   actions, stale or cross-binding operations, invalid durability pairs,
   writable or arbitrary attachment targets, user-selected result roots,
   nested/linked/cross-job/changed/over-limit result receipts, provider
   URL/token fields, host-path substitutions, plan drift, and every unknown
   field or version.
6. Regenerate bindings and compare provider fingerprints and old/new reader
   behavior for the declared Radio contract version.

## Expected results

- Radio is enabled only by explicit configuration and every resolved effect is
  plan-bound, redacted, and absent beneath a disabled ancestor.
- Only the local trusted controller can invoke the closed Radio lifecycle
  operations; uninstall alone requires separate destructive authorization.
- A projected attachment is read-only, bounded, job- and binding-specific, and
  contains no provider credential, URL, raw host path, or authority-bearing
  field.
- A result root is controller-derived and job-scoped; only controller-validated
  direct regular children can become outbound descriptors.
- The Radio extensions change only WP-020-owned fixtures and evidence; no
  predecessor gate acquires a dependency on production Radio.

## Test data

- Three schema bundles; plan, operation, durability, and projection matrices;
  stale/cross-binding and disabled/suppressed fixtures; provider/host secret
  sentinels; compatibility fixtures; and generated bindings.

## Evidence / observability

- Schema logs, per-consumer conformance matrix, round-trip snapshots,
  fingerprints, zero-effect spies, wrong-caller rejections, durability matrix,
  and zero-secret/path-leak scans.
