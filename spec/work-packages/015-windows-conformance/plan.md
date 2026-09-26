---
type: feature-plan
feature_id: '015'
title: Native Windows conformance and distribution
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-25'
spec_ref: spec/work-packages/015-windows-conformance/spec.md
requirements_impacted:
- FR-PLATFORM-002-PLATFORM
- FR-PLATFORM-003-RELEASE
- HLR-PLATFORM-004
- HLR-PLATFORM-006
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-OPS-002
- NFR-PLATFORM-OPS-003
- NFR-PLATFORM-PERF-001
- NFR-PLATFORM-PERF-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-REL-002
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
interfaces_touched: []
risk_level: high
rollout_strategy: big-bang
---

# Implementation plan: Native Windows conformance and distribution

## Summary of approach

Qualify the actual Windows product, not isolated contracts: from clean install,
initialize Spacesuit itself, build its project image, acquire its repository,
apply all project inputs/auth/configuration/instructions/skills, enter through
the actual VS Code Dev Containers flow, run the repository development suite
inside the exact managed container, stop, reopen, update, recover, and clean
only owned resources. Also qualify native PowerShell completion and packaging.

## Architecture and design

The release PATH repair removes the special case that reuses an existing
trailing separator when appending the owned entry. Appending its own separator
lets the existing removal operation preserve every prior entry, including
empty entries. It adds no process, store, interface, abstraction, dependency
or runtime artifact; the existing Rust setup executable remains the owner.

### System-level impacts

- Hard work-package dependencies: WP-001 through WP-013 and WP-016.
- Entry gates: G1.
- Gate contributions: G3.
- This package may make only the bounded additive Rust integration edits defined in the work-package registry when required by its owned implementation; it cannot refactor or change behavior owned by WP-002 or WP-003.
- Contribution gates are outputs and never package start conditions.
- No module may create a grant, redefine another module data owner, or bypass a frozen interface.
- Failure handling preserves durable state and refuses ambiguous or unsupported mutation.

### Module-level impacts

- `platform`: qualify native PowerShell completion and its package lifecycle
  through the platform release contract.
- `host-control`: implement only the behavior and owned data assigned by its module README and detailed SPEC.

### Owned code and evidence surfaces

- `packaging/windows/**`
- `tests/evidence/windows/**`
- `docs/getting-started/windows.md`
- `spec/reports/work-packages/WP-015/**`
- `spec/reports/gates/G3/**`

## Interface and contract changes

- ``: implement and test without a breaking change unless a separately reviewed contract amendment lands first.

## Data model and migrations

- New state is versioned, atomic, redacted, ownership-bound, and covered by old/new reader fixtures where applicable.
- A migration is explicit and previewable; it cannot silently enable authority, change repository identity, delete durable state, or expose a secret.
- Recovery artifacts remain available until post-state verification and acknowledgement.

## Testing strategy (mandatory)

### End-to-end and integration

- `UC-INSTALL-001`: run the applicable primary, alternate, failure, recovery, and unsupported paths.
- `UC-OPEN-001`: run the applicable primary, alternate, failure, recovery, and unsupported paths.
- `UC-RECOVERY-001`: run the applicable primary, alternate, failure, recovery, and unsupported paths.
- `TC-ACC-PLATFORM-001`: implement the package-local automation for its exact preconditions, steps, expected outcomes, data, and evidence fields; leave the canonical TESTCASE linkage for WP-017.
- `TC-ACC-PLATFORM-002`: implement the package-local automation for its exact preconditions, steps, expected outcomes, data, and evidence fields; leave the canonical TESTCASE linkage for WP-017.
- `TC-PERF-PLATFORM-001`: implement the package-local automation for its exact preconditions, steps, expected outcomes, data, and evidence fields; leave the canonical TESTCASE linkage for WP-017.
- `TC-PERF-PLATFORM-002`: implement the package-local automation for its exact preconditions, steps, expected outcomes, data, and evidence fields; leave the canonical TESTCASE linkage for WP-017.
- `TC-SEC-PLATFORM-009`: implement the package-local automation for its exact preconditions, steps, expected outcomes, data, and evidence fields; leave the canonical TESTCASE linkage for WP-017.
- `TC-ACC-CONFIGURATION-POLICY-001`: rely on the accepted `WP-002` package result as a dependency; do not rerun or copy its test corpus.
- `TC-ACC-HOST-CONTROL-001`: rely on the accepted WP-003 foundation slice and
  perform this package's declared Windows conformance; do not copy WP-003
  tests.
- `TC-SEC-PLATFORM-002`: rely on the accepted `WP-001` package result as a dependency; do not rerun or copy its test corpus.

### Unit and contract

- Provider and consumer fixtures cover: .
- Fault injection covers every controller-owned mutating boundary; stable errors and canonical values use golden fixtures.

### Non-functional verification

- Use this real native Windows 10 x64 host with Docker Desktop Linux containers
  and the installed VS Code Dev Containers workflow. Prove project image,
  remote acquisition, every declared projection, online Codex readiness,
  launch/native-connect/Dev Containers identity reuse, repository checks inside the
  container, stop/reopen durability, recovery, update, and owned cleanup.
- Compare PowerShell completion with the frozen help registry under partial,
  quoted, spaced, Unicode, metacharacter, drive-letter, and UNC inputs; prove
  completion invokes no Spacesuit operation and uninstall preserves user files.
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

- Risk: provider limitations tempt a silent approximation. Mitigation: typed preflight and strict unsupported errors before mutation or credentials.
- Risk: failure corrupts or crosses durable state. Mitigation: immutable identity, ownership receipts, journal replay, and fault injection.
- Risk: evidence or docs overstate maturity. Mitigation: claim-to-test mapping and gate-controlled status labels.

## Checklist

- [x] Hard dependencies and entry gates are accepted.
- [x] Interfaces and schemas are versioned with passing contract fixtures.
- [x] Every impacted requirement has canonical TESTCASE coverage; package automation and eligible predecessor evidence match the ownership graph.
- [x] Security review and negative tests pass for every package-owned origin.
- [x] Owned docs, status labels, and package reports are synchronized.
- [x] Full validation and repository policy scans pass.
