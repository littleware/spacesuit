---
id: NFR-PLATFORM-OPS-002
aliases: []
type: nfr
title: Evolve public contracts without silent breakage
status: draft
category: operability
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-07-20'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-005, HLR-PLATFORM-006]
applies_to:
  modules:
  - configuration-policy
  - host-control
  - workspace
  - projections
  - codex
  - environment
  - network-control
  - backend-docker
  - kubernetes-targets
  - radio
  interfaces: [IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001]
compliance: []
---

# NFR-PLATFORM-OPS-002: Evolve public contracts without silent breakage

## Requirement statement

The system SHALL version every public configuration, state, interface,
machine-output, evidence, and compatibility contract; reject unknown or unsafe
versions; and make every migration explicit, previewable, testable, and
recoverable without silent grant or data changes.

## Applicability and scope

- Applies to `spacesuit.yaml`, requested/resolved plans, component interfaces,
  lifecycle journal and ownership state, provider receipts, JSON/JSONL output,
  diagnostics and evidence schemas, Codex compatibility metadata, and release
  manifests, including Radio provider/app-server-client contracts, binding state, and
  spool migrations.
- Applies to additive and breaking changes, reader/writer compatibility,
  migration backups, dry runs, rollback disposition, and all consumers.
- Does not promise unlimited backward compatibility or mutate user-controlled
  source configuration without an explicit command.

## Verification approach (mandatory)

- Acceptance: install, use, upgrade, inspect, and where supported roll back
  representative prior supported versions with durable workspace state intact
  and unchanged effective authority unless the preview explicitly states it.
- Integration: run old-reader/new-writer and new-reader/old-writer contract
  fixtures for every supported compatibility pair and all backend consumers.
- Unit/static analysis: golden schemas, semantic-version checks, deterministic
  serialization, unknown-field/version rejection, migration idempotency, backup
  restoration, and generated-contract drift checks.
- Runtime guardrails: lock migrations, record source/target versions and plan
  fingerprints, write atomically, verify post-state, and retain the documented
  recovery artifact until success is acknowledged.

## Evidence

- Every breaking interface change has a major version, migration guidance,
  updated consumers, contract tests, and a release disposition.
- No migration silently enables a capability, changes a repository source,
  deletes a durable scope, or exposes a secret.
- Every shipped example and schema fixture validates against the release that
  publishes it.

## Notes

- Exact supported-version windows are release-policy data and must be declared
  before a release; they are not inferred from parser permissiveness.
