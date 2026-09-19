---
type: feature-spec
feature_id: '014'
title: macOS conformance and distribution
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-22'
modules_touched: [platform, host-control]
interfaces_touched: []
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
use_cases_impacted: [UC-INSTALL-001, UC-OPEN-001, UC-RECOVERY-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: macOS conformance and distribution

## Context and problem statement

WP-014 delivers this outcome: Qualify Apple Silicon and Intel macOS as first-class native hosts across OrbStack and Docker Desktop, Bash/Zsh completion, Finder-originated paths, Developer ID signing, notarization/stapling/Gatekeeper, ownership-safe uninstall, update, recovery, and sustained dogfood.

It may start only after every hard work-package dependency and entry gate listed below is complete or accepted. The gates it contributes to are outputs, not start conditions. A failed or unavailable prerequisite blocks the package; it does not authorize reduced scope, silent fallback, or a weaker realization.

## Goals and non-goals

### Goals

- Qualify Apple Silicon and Intel macOS as first-class native hosts across
  OrbStack and Docker Desktop, including generated Bash/Zsh completion,
  Finder-originated paths, Developer ID signing, notarization, stapling,
  Gatekeeper, ownership-safe uninstall, update, recovery, and sustained dogfood.
- Deliver only through the frozen module specifications and interfaces listed in this package.
- Produce automated, real-platform, secret-free evidence for the exact package cells and gate contributions named below.

### Non-goals

- Inferring Intel support from Apple Silicon or one runtime from the other.
- Using optional candidate evidence for a required local runtime.
- Publishing an unsigned, unnotarized, or unverifiable package as v1.

## Stakeholders and actors

- Product owner and gate approver: `@emyhrer`
- Package implementer and reviewers
- Developers using native macOS and Windows hosts
- Official native Codex client and environment app-server/runtime where applicable
- Selected Docker provider and kubeconfig projection where applicable

## User journeys and scenarios (source of truth for E2E behavior)

### Scenario 1: macOS conformance and distribution succeeds

```gherkin
Given WP-001 is complete and WP-002 is complete and WP-003 is complete and WP-004 is complete and WP-005 is complete and WP-006 is complete and WP-007 is complete and G1 is accepted
When every required common and macOS-specific outcome passes on both architectures and both runtimes with help-aligned Bash/Zsh completion, exact Finder path handling, signed/notarized/stapled/Gatekeeper-accepted packaging, owned-only uninstall, and sustained real-project use
Then the package records a successful outcome without broadening any frozen contract
And every declared test and required package cell produces reviewable evidence
```

### Scenario 2: Required behavior fails or is unverifiable

```gherkin
Given the package is collecting evidence for G2
When a required cell is skipped/substituted, completion diverges or executes an operation, Finder input widens a path, native terminal/path/restart behavior diverges, or signature/notarization/stapling/Gatekeeper/install/update/uninstall evidence is incomplete
Then the package records a failed or blocked contribution without weakening the resolved plan
And no dependent package or contributed gate is unlocked
```

## Requirements (mandatory)

### Functional and quality requirements

- `FR-PLATFORM-002-PLATFORM`
- `FR-PLATFORM-003-RELEASE`
- `HLR-PLATFORM-004`
- `HLR-PLATFORM-006`
- `NFR-PLATFORM-OPS-001`
- `NFR-PLATFORM-OPS-002`
- `NFR-PLATFORM-OPS-003`
- `NFR-PLATFORM-PERF-001`
- `NFR-PLATFORM-PERF-002`
- `NFR-PLATFORM-PRIV-001`
- `NFR-PLATFORM-REL-001`
- `NFR-PLATFORM-REL-002`
- `NFR-PLATFORM-SEC-001`
- `NFR-PLATFORM-SEC-002`

### Data requirements

- Exclusively owned implementation, documentation, and evidence surfaces:
  packaging/macos/**, tests/evidence/macos/**,
  crates/spacesuit-cli/src/bin/spacesuit-setup.rs,
  crates/spacesuit-cli/src/commands/completion.rs,
  crates/spacesuit-cli/src/commands/native_path.rs, the bounded path-parser
  registrations in existing CLI command modules, .github/workflows/quick-macos.yml,
  docs/getting-started/macos.md, spec/reports/work-packages/WP-014/**, and
  spec/reports/gates/G2/**. These CLI edits implement only the already-ratified
  macOS completion, Finder-path, and native setup behavior and do not change an
  interface or another package's semantics.
- This package may make only the bounded additive Rust integration edits defined in the work-package registry when required by its owned implementation; it cannot refactor or change behavior owned by WP-002 or WP-003.
- State and evidence use versioned typed contracts; secret values and user content never enter test reports.
- Completion artifacts are generated from the frozen command registry and
  installed/uninstalled only in owned locations. Finder-selected or dragged
  paths use the ordinary typed path and runtime-sharing contract. Package trust
  evidence covers Developer ID signature, Apple notarization, stapling, and
  Gatekeeper on both required architectures.
- Retention follows the applicable durability, log, diagnostic, and release-evidence contracts.
- Canonical requirements, interfaces, specifications, and ADRs are read-only inputs unless a separately reviewed planning change names the exact mutation.

### Error handling requirements

- A missing hard dependency or entry-gate report yields `blocked`; a failed, skipped, or unverifiable criterion blocks this package contribution to G2.
- Unsupported provider behavior is diagnosed before credential-bearing work and is never approximated.
- Partial mutations are reconciled through exact ownership and journal receipts.

## Dependencies and constraints

### Hard work-package dependencies

- `WP-001`
- `WP-002`
- `WP-003`
- `WP-004`
- `WP-005`
- `WP-006`
- `WP-007`

### Entry gates

- `G1` must be accepted before this package starts.

### Gate contributions

- `G2` consumes this package evidence; `G2` is not an entry prerequisite for this package.

### Required cells and evidence scope

- Use real Apple Silicon and Intel hosts; separately record exact macOS build, runtime, architecture, Codex pair, image, plan, hardware, package, and test revision for G2.
- On every macOS host/runtime row, exercise Bash and Zsh completion, typed and
  Finder-originated path equivalence, signature/notarization/stapling/
  Gatekeeper assessment, update, and foreign-file-preserving uninstall.
- A later provider package replays shared suites on its own origins; an earlier package never claims evidence for a provider that does not yet exist.
- One branch, worktree, issue, and pull request are used for this package.

## Open questions

- None. A newly discovered choice that changes scope, security, platform support, interfaces, ownership, or acceptance behavior requires a planning change before implementation continues.

## Acceptance evidence

### Direct TESTCASE automation obligations

- `TC-ACC-PLATFORM-001`
- `TC-ACC-PLATFORM-002`
- `TC-PERF-PLATFORM-001`
- `TC-PERF-PLATFORM-002`
- `TC-SEC-PLATFORM-009`

### Reused TESTCASE evidence

- `TC-ACC-CONFIGURATION-POLICY-001` is owned by `WP-002`. Its accepted package result is a dependency input; this package does not rerun or copy that test corpus.
- `WP-003` contributes the accepted foundation slice of
  `TC-ACC-HOST-CONTROL-001`. This package relies on that slice and performs its
  own declared macOS conformance; it does not copy WP-003 tests.
- `TC-SEC-PLATFORM-002` is owned by `WP-001`. Its accepted package result is a dependency input; this package does not rerun or copy that test corpus.

### Acceptance commands

All commands use only repository files created by this package or inherited from completed hard dependencies.

```text
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

Record one concise secret-free Markdown result from the commands above. Gate owners may summarize completed prerequisite results; no raw-result corpus or generated report hierarchy is required.

## Spec delta

## ADDED

- WP-014 owned implementation, fixtures, package-local automation, package report, owned documentation synchronization, and declared gate contributions for the requirement and interface IDs above.
- Bash/Zsh completion, Finder path, macOS trust-chain, and owned-only uninstall
  fixtures and evidence.

## MODIFIED

- Package-local automation is added only for the direct obligations: TC-ACC-PLATFORM-001, TC-ACC-PLATFORM-002, TC-PERF-PLATFORM-001, TC-PERF-PLATFORM-002, TC-SEC-PLATFORM-009. Canonical TESTCASE artifacts remain unchanged until WP-017 synchronizes links from frozen reports.
- Predecessor TESTCASE artifacts and reports remain unchanged; this package records only its direct test outcomes.
- No requirement, interface, detailed specification, or ADR behavior changes are authorized by this implementation package.

## REMOVED

- None. Any removal requires an owner-ratified scope and trace amendment.
