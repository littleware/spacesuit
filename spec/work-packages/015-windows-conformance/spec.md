---
type: feature-spec
feature_id: '015'
title: Native Windows conformance and distribution
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-25'
modules_touched: [platform, host-control]
interfaces_touched: []
requirements_impacted:
- FR-PLATFORM-002-PLATFORM
- FR-PLATFORM-003-RELEASE
- HLR-PLATFORM-001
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

# Feature specification: Native Windows conformance and distribution

## Context and problem statement

This package is reopened by the 2026-08-24 usable-project amendment and its
prior G3 contribution is withdrawn. Packaging and Codex transport worked, but
the required project build, remote workspace, projections, lifecycle commands,
Dev Containers flow, and Spacesuit self-host journey were not tested.

WP-015 delivers this outcome: Qualify native Windows 10 x64 with Docker Desktop Linux containers, generated PowerShell completion, packaging, update, recovery, and sustained dogfood without WSL-only substitution.

It may start only after every hard work-package dependency and entry gate listed below is complete or accepted. The gates it contributes to are outputs, not start conditions. A failed or unavailable prerequisite blocks the package; it does not authorize reduced scope, silent fallback, or a weaker realization.

## Goals and non-goals

The September 25 WP-017 package check exposed loss of a pre-existing trailing
PATH separator during uninstall. Correct that Windows-only installer defect
under the existing `FR-PLATFORM-003-RELEASE` owned-only PATH requirement. Scope
is the existing setup executable's PATH editor and its regression coverage;
no requirement, interface, installer manifest or retained-state format changes.

### Goals

- Qualify native Windows 10 x64 with Docker Desktop Linux containers,
  help-aligned and side-effect-free PowerShell completion, packaging, update,
  recovery, and sustained dogfood without WSL-only substitution.
- Qualify Spacesuit as a real Spacesuit project: its checked-in project image,
  configuration, instructions, skills, and Dev Containers descriptor must
  produce a complete development environment and pass the declared repository
  workflows inside that exact managed container.
- Deliver only through the frozen module specifications and interfaces listed in this package.
- Produce automated, real-platform, secret-free evidence for the exact package cells and gate contributions named below.

### Non-goals

- Accepting WSL-only invocation as native Windows evidence.
- Windows containers or a Linux-host support claim.
- Silently normalizing unsupported drive, UNC, ACL, link, terminal, or path behavior.

## Stakeholders and actors

- Product owner and gate approver: `@emyhrer`
- Package implementer and reviewers
- Developers using native macOS and Windows hosts
- Official native Codex client and environment app-server/runtime where applicable
- Selected Docker provider and kubeconfig projection where applicable

## User journeys and scenarios (source of truth for E2E behavior)

### Scenario 1: Native Windows conformance and distribution succeeds

```gherkin
Given WP-001 through WP-013 and WP-016 are complete and G1 is accepted
When the common v1 outcome and Windows-specific PowerShell completion, path, terminal, runtime, package, update, recovery, and dogfood suites pass natively
Then the package records a successful outcome without broadening any frozen contract
And every declared test and required package cell produces reviewable evidence
```

### Scenario 2: Required behavior fails or is unverifiable

```gherkin
Given the package is collecting evidence for G3
When WSL substitutes for native execution, PowerShell completion diverges from help or invokes an operation, required path/terminal behavior is approximated, or package/install/update/uninstall evidence is incomplete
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

- Exclusively owned implementation, documentation, and evidence surfaces: packaging/windows/**, tests/evidence/windows/**, docs/getting-started/windows.md, spec/reports/work-packages/WP-015/**, spec/reports/gates/G3/**.
- This package may make only the bounded additive Rust integration edits defined in the work-package registry when required by its owned implementation; it cannot refactor or change behavior owned by WP-002 or WP-003.
- State and evidence use versioned typed contracts; secret values and user content never enter test reports.
- PowerShell completion is generated from the frozen command registry,
  installed explicitly in owned locations, executes no Spacesuit operation
  during completion, and is removed without altering user profile content.
- Retention follows the applicable durability, log, diagnostic, and release-evidence contracts.
- Canonical requirements, interfaces, specifications, and ADRs are read-only inputs unless a separately reviewed planning change names the exact mutation.

### Error handling requirements

- A missing hard dependency or entry-gate report yields `blocked`; a failed, skipped, or unverifiable criterion blocks this package contribution to G3.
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
- `WP-008`
- `WP-009`
- `WP-010`
- `WP-011`
- `WP-012`
- `WP-013`
- `WP-016`

### Entry gates

- `G1` must be accepted before this package starts.

### Gate contributions

- `G3` consumes this package evidence; `G3` is not an entry prerequisite for this package.

### Required cells and evidence scope

- Use a real native Windows 10 x64 host with Docker Desktop Linux containers and record the exact OS build, runtime, backend, Codex pair, image, plan, hardware, package, and test revision for G3. Windows 11 compatibility is not a substitute for or claim of this qualification.
- Use the actual VS Code Dev Containers extension or CLI entry against the
  checked-in Spacesuit project. From a clean state build the project image,
  acquire the repository, apply every declared projection and authentication
  input, open `/workspace`, run the project development checks, stop, and
  reopen. Provider inspection must show one primary development container and
  the same plan/environment identity across native CLI, Codex, and VS Code.
- Exercise PowerShell completion with partial, quoted, spaced, Unicode,
  metacharacter, drive-letter, and UNC input; compare its command/option set
  with help and prove completion-time execution has no side effects.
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
  own declared Windows conformance; it does not copy WP-003 tests.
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

- WP-015 owned implementation, fixtures, package-local automation, package report, owned documentation synchronization, and declared gate contributions for the requirement and interface IDs above.
- Native PowerShell completion parity, no-execution, install, update, and
  owned-only uninstall fixtures and evidence.

## MODIFIED

- Package-local automation is added only for the direct obligations: TC-ACC-PLATFORM-001, TC-ACC-PLATFORM-002, TC-PERF-PLATFORM-001, TC-PERF-PLATFORM-002, TC-SEC-PLATFORM-009. Canonical TESTCASE artifacts remain unchanged until WP-017 synchronizes links from frozen reports.
- Predecessor TESTCASE artifacts and reports remain unchanged; this package records only its direct test outcomes.
- No requirement, interface, detailed specification, or ADR behavior changes are authorized by this implementation package.

## REMOVED

- None. Any removal requires an owner-ratified scope and trace amendment.
