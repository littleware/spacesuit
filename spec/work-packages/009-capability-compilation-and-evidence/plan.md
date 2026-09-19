---
type: feature-plan
feature_id: 009
title: Capability compilation and evidence
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-22'
spec_ref: spec/work-packages/009-capability-compilation-and-evidence/spec.md
requirements_impacted:
- FR-CONFIGURATION-POLICY-002-PLAN
- FR-CONFIGURATION-POLICY-003-CAPABILITY
- FR-CONFIGURATION-POLICY-004-TARGETS
- FR-CONFIGURATION-POLICY-005-CHANGE
- FR-CONFIGURATION-POLICY-006-AUTHORITY
- HLR-PLATFORM-003
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-OPS-002
- NFR-PLATFORM-PERF-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-REL-002
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
interfaces_touched: [IFC-BACKEND-DOCKER-PROVIDER-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-KUBERNETES-TARGETS-ACCESS-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
risk_level: high
rollout_strategy: staged
---

# Implementation plan: Capability compilation and evidence

## Summary of approach

Deliver the smallest coherent authority slice in stages: canonical capability
paths, provider support decisions, requested/effective/realized/verified/
residual comparison, then transitions. Direct tests exercise the production
Rust API without a parallel runner or generated corpus. Provider-specific
replay starts only after that provider package exists.

## Architecture and design

### System-level impacts

- Hard work-package dependencies: WP-002, WP-003, WP-005, WP-008, WP-016.
- Entry gates: G4.
- Gate contributions: G5.
- This package registers commands through its owned `crates/spacesuit-cli/src/commands/extensions/policy/**` surface and may make only the bounded additive Rust integration edits defined in the work-package registry; it cannot refactor or change behavior owned by WP-002 or WP-003.
- Contribution gates are outputs and never package start conditions.
- No module may create a grant, redefine another module data owner, or bypass a frozen interface.
- Failure handling preserves durable state and refuses ambiguous or unsupported mutation.

### Module-level impacts

- `configuration-policy`: implement only the behavior and owned data assigned by its module README and detailed SPEC.
- `host-control`: implement only the behavior and owned data assigned by its module README and detailed SPEC.
- `network-control`: implement only the behavior and owned data assigned by its module README and detailed SPEC.

### Owned code and evidence surfaces

- `crates/spacesuit-core/src/policy/**`
- `crates/spacesuit-core/src/authority/**`
- `crates/spacesuit-cli/src/commands/extensions/policy/**`
- `docs/concepts/capability-model.md`
- `spec/reports/work-packages/WP-009/**`

## Interface and contract changes

- `IFC-BACKEND-DOCKER-PROVIDER-001`: implement and test without a breaking change unless a separately reviewed contract amendment lands first.
- `IFC-KUBERNETES-TARGETS-ACCESS-001`: implement and test without a breaking change unless a separately reviewed contract amendment lands first.
- `IFC-CONFIGURATION-POLICY-PLAN-001`: implement and test without a breaking change unless a separately reviewed contract amendment lands first.
- `IFC-HOST-CONTROL-OPERATIONS-001`: implement and test without a breaking change unless a separately reviewed contract amendment lands first.
- `IFC-NETWORK-CONTROL-ENFORCEMENT-001`: implement and test without a breaking change unless a separately reviewed contract amendment lands first.

## Data model and migrations

- New state is versioned, atomic, redacted, ownership-bound, and covered by old/new reader fixtures where applicable.
- A migration is explicit and previewable; it cannot silently enable authority, change repository identity, delete durable state, or expose a secret.
- Recovery artifacts remain available until post-state verification and acknowledgement.

## Testing strategy (mandatory)

### End-to-end and integration

- `UC-AUTHORITY-001`: run the applicable primary, alternate, failure, recovery, and unsupported paths.
- `UC-RECOVERY-001`: run the applicable primary, alternate, failure, recovery, and unsupported paths.
- `TC-ACC-CONFIGURATION-POLICY-001`: implement the package-local automation for its exact preconditions, steps, expected outcomes, data, and evidence fields; leave the canonical TESTCASE linkage for WP-017.
- `TC-CON-CONFIGURATION-POLICY-001`: implement the package-local automation for its exact preconditions, steps, expected outcomes, data, and evidence fields; leave the canonical TESTCASE linkage for WP-017.
- `TC-SEC-PLATFORM-001`: implement the package-local automation for its exact preconditions, steps, expected outcomes, data, and evidence fields; leave the canonical TESTCASE linkage for WP-017.
- `TC-SEC-PLATFORM-008`: implement the package-local automation for its exact preconditions, steps, expected outcomes, data, and evidence fields; leave the canonical TESTCASE linkage for WP-017.
- `TC-ACC-ENVIRONMENT-001`: rely on the accepted `WP-004` package result as a dependency; do not rerun or copy its test corpus.
- `TC-ACC-HOST-CONTROL-001`: rely on the accepted WP-003 foundation slice and
  prove this package's authority behavior through its direct obligations; do
  not copy WP-003 tests.
- `TC-ACC-PLATFORM-001`: rely on the accepted `WP-014` package result as a dependency; do not rerun or copy its test corpus.
- `TC-ACC-PROJECTIONS-001`: rely on the accepted `WP-008` package result as a dependency; do not rerun or copy its test corpus.
- `TC-SEC-PLATFORM-009`: rely on the accepted `WP-001` package result as a dependency; do not rerun or copy its test corpus.

### Unit and contract

- Provider and consumer fixtures cover: IFC-BACKEND-DOCKER-PROVIDER-001, IFC-KUBERNETES-TARGETS-ACCESS-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001.
- Contract fixtures cover the restrictive runtime-security baseline,
  privileged/no-new-privileges/capability/seccomp/namespace/SYS_PTRACE
  combinations, GPU no/all/specific grants, and
  rootless/rootful/storage/snapshotter/private-engine requirement facts. They
  also compile the exact initialization-template selected-backend raw host
  grant, a closed native mediated mode, and a strict host deny, proving exact
  provenance, endpoint and mediation continuity, broad authority reporting,
  child-before-start enrollment, and no inferred provider grant.
- Fault injection covers every controller-owned mutating boundary; stable errors and canonical values use golden fixtures.

### Non-functional verification

- Run capability golden, support, transition, suppression, and
  residual-authority matrices, including runtime-security, GPU, and private-
  engine compatibility, against typed reference-provider fixtures and every
  governed origin available after G4. Include all six host
  deny/mediated/raw by private deny/allow combinations, and publish complete per-origin provider
  obligations for WP-011 and WP-012.
- Security claims require denied behavior to fail from every origin that this package actually realizes; later provider packages replay the same suite on their own origins.
- Performance, resource, log, privacy, durability, compatibility, and documentation checks use the numeric and matrix contracts in their NFRs.

## Observability and operations

- Human output names the component, safe next action, exact versions, plan fingerprint, and affected owned resources.
- JSON/JSONL evidence remains schema-valid and separate from diagnostic stderr.
- Logs and bundles obey content exclusion, redaction, consent, 16-MiB segment, 7-day, 256-MiB environment, and 2-GiB global limits.

## Phasing and rollout

1. Reconfirm hard dependencies, entry gates, requirement ownership, and unchanged interface fingerprints.
2. Land contract fixtures, fakes, negative tests, and fault-injection seams.
3. Implement the smallest vertical behavior behind no public support claim.
4. Pass shared unit/integration suites and every package-owned real cell.
5. Update only owned documentation and evidence paths, freeze the package report, and submit its declared gate contributions.

## Risks and mitigations

- Risk: provider limitations tempt a silent approximation, especially around
  privilege/security-context, GPU, and engine/storage behavior. Mitigation:
  typed preflight, leaf-level authority evidence, and strict unsupported errors
  before mutation or credentials.
- Risk: failure corrupts or crosses durable state. Mitigation: immutable identity, ownership receipts, journal replay, and fault injection.
- Risk: evidence or docs overstate maturity. Mitigation: claim-to-test mapping and gate-controlled status labels.

## Checklist

- [ ] Hard dependencies and entry gates are accepted.
- [ ] Interfaces and schemas are versioned with passing contract fixtures.
- [ ] Every impacted requirement has canonical TESTCASE coverage; package automation and eligible predecessor evidence match the ownership graph.
- [ ] Security review and negative tests pass for every package-owned origin.
- [ ] Owned docs, status labels, and package reports are synchronized.
- [ ] Full validation and repository policy scans pass.
