---
type: feature-plan
feature_id: '014'
title: macOS conformance and distribution
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-23'
spec_ref: spec/work-packages/014-macos-conformance/spec.md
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

# Implementation plan: macOS conformance and distribution

## Summary of approach

Deliver the package outcome through contract fixtures, negative tests, and the exact package-cell evidence scope. Generate Bash/Zsh completion from the command registry, route Finder-originated paths through the typed path pipeline, and bind Developer ID, notarization, stapling, Gatekeeper, install/update, and owned-only uninstall receipts to each package artifact.

## Architecture and design

### Issue 113 DMG creation diagnostic (2026-09-23)

The latest physical replay's first package build exited before a DMG existed,
without a diagnostic; subsequent creation and package smoke passed. Under the
existing package error-handling and T003 scope, expose `hdiutil create` output
on stderr and report its nonzero exit status with the retained staging path.
Preserve JSON-only stdout, existing failure semantics, and staged files. Do not
add a retry or claim the original cause is established. Check shell syntax and
the failure branch, then run the existing native hosted package precheck. This
changes one existing packaging command and adds no component or dependency.

### Issue 113 package-smoke cleanup correction (2026-09-23)

Under existing T003, correct only `tests/platform/macos/package-smoke.sh`:
retry normal DMG detach at most three times, remove scratch only after success,
and otherwise retain the mount and report cleanup failure. Preserve any earlier
test failure. This fixes the physical replay's cleanup error without changing
the product or package trust policy. Validate shell syntax, run the existing
hosted package precheck on both architectures, and record the exact outcomes
in the existing WP-014 report and pull request. No new harness or dependency.
The existing optional package-precheck job may take 30 minutes for both the
ordinary Rust checks and a separate release build; Rust-only runs retain their
15-minute limit. The first Intel replay exhausted 15 minutes after its Rust
checks passed, so the complete package run requires this bounded CI correction.

### System-level impacts

- Hard work-package dependencies: WP-001, WP-002, WP-003, WP-004, WP-005, WP-006, WP-007.
- Entry gates: G1.
- Gate contributions: G2.
- This package may make only the bounded additive Rust integration edits defined in the work-package registry when required by its owned implementation; it cannot refactor or change behavior owned by WP-002 or WP-003.
- Contribution gates are outputs and never package start conditions.
- No module may create a grant, redefine another module data owner, or bypass a frozen interface.
- Failure handling preserves durable state and refuses ambiguous or unsupported mutation.

### Module-level impacts

- `platform`: qualify Bash/Zsh completion, Finder path handling, the complete
  macOS package trust chain, and ownership-safe uninstall through the platform
  release contract.
- `host-control`: implement only the behavior and owned data assigned by its module README and detailed SPEC.

### Owned code and evidence surfaces

- `packaging/macos/**`
- `tests/evidence/macos/**`
- `crates/spacesuit-cli/src/bin/spacesuit-setup.rs`
- `crates/spacesuit-cli/src/commands/completion.rs`
- `crates/spacesuit-cli/src/commands/native_path.rs`
- Bounded native-path parser registrations in existing CLI command modules
- `.github/workflows/quick-macos.yml`
- `docs/getting-started/macos.md`
- `spec/reports/work-packages/WP-014/**`
- `spec/reports/gates/G2/**`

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
  perform this package's declared macOS conformance; do not copy WP-003 tests.
- `TC-SEC-PLATFORM-002`: rely on the accepted `WP-001` package result as a dependency; do not rerun or copy its test corpus.

### Unit and contract

- Provider and consumer fixtures cover: .
- Fault injection covers every controller-owned mutating boundary; stable errors and canonical values use golden fixtures.

### Non-functional verification

- Use real Apple Silicon and Intel hosts; separately record exact macOS build, runtime, architecture, Codex pair, image, plan, hardware, package, and test revision for G2.
- Compare Bash/Zsh completion with the frozen help registry and prove it is
  side-effect free; compare typed and Finder path decisions; reject unstapled,
  tampered, expired, or Gatekeeper-rejected packages and any uninstall that
  would remove an unowned file.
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

- [ ] Hard dependencies and entry gates are accepted.
- [ ] Interfaces and schemas are versioned with passing contract fixtures.
- [ ] Every impacted requirement has canonical TESTCASE coverage; package automation and eligible predecessor evidence match the ownership graph.
- [ ] Security review and negative tests pass for every package-owned origin.
- [ ] Owned docs, status labels, and package reports are synchronized.
- [ ] Full validation and repository policy scans pass.
