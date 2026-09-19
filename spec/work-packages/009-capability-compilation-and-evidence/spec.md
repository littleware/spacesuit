---
type: feature-spec
feature_id: 009
title: Capability compilation and evidence
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-22'
modules_touched: [configuration-policy, host-control, network-control]
interfaces_touched: [IFC-BACKEND-DOCKER-PROVIDER-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-KUBERNETES-TARGETS-ACCESS-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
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
use_cases_impacted: [UC-AUTHORITY-001, UC-RECOVERY-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Capability compilation and evidence

## Context and problem statement

WP-009 delivers this outcome: Connect the hierarchical grant model, including
explicit low-level runtime security and GPU authority, to backend support,
realization, verification, transition, and residual-authority evidence without
presets or silent weakening.

It may start only after every hard work-package dependency and entry gate listed below is complete or accepted. The gates it contributes to are outputs, not start conditions. A failed or unavailable prerequisite blocks the package; it does not authorize reduced scope, silent fallback, or a weaker realization.

## Goals and non-goals

### Goals

- Connect the hierarchical grant model to backend support, realization, verification, transition, and residual-authority evidence without presets or silent weakening.
- Preserve the initialization-template selected-backend raw host grant as
  explicit authored authority, report its host-administrative consequences,
  separately compile closed native mediation with no raw transport, and
  preserve a strict host deny without an endpoint or implicit fallback.
- Deliver only through the frozen module specifications and interfaces listed in this package.
- Produce automated, real-platform, secret-free evidence for the exact package cells and gate contributions named below.

### Non-goals

- Named security modes, capability presets, or a separate approval ledger.
- Backend fragments that add grants.
- Claiming a denial from requested configuration alone.
- Named runtime-security profiles or provider defaults that replace explicit
  privileged, capability, seccomp, namespace, SYS_PTRACE, or GPU decisions.

## Stakeholders and actors

- Product owner and gate approver: `@emyhrer`
- Package implementer and reviewers
- Developers using native macOS and Windows hosts
- Official native Codex client and environment app-server/runtime where applicable
- Selected Docker provider and kubeconfig projection where applicable

## User journeys and scenarios (source of truth for E2E behavior)

### Scenario 1: Capability compilation and evidence succeeds

```gherkin
Given WP-002 is complete and WP-003 is complete and WP-005 is complete and WP-008 is complete and WP-016 is complete and G4 is accepted
When every capability including each runtime-security leaf and GPU subtree has requested/effective/realized/verified/residual state and safe transitions remove stale grants before reuse
Then the package records a successful outcome without broadening any frozen contract
And every declared test and required package cell produces reviewable evidence
```

### Scenario 2: Required behavior fails or is unverifiable

```gherkin
Given the package is collecting evidence for G5
When provider defaults broaden authority, generated host-engine access is hidden as an ambient default, strict host denial remains reachable or unverifiable, runtime-security or GPU intent is substituted, private-engine discovery is incompatible, an unsupported denial launches, a stale grant survives transition, or reporting hides expanded authority
Then the package records a failed or blocked contribution without weakening the resolved plan
And no dependent package or contributed gate is unlocked
```

## Requirements (mandatory)

### Functional and quality requirements

- `FR-CONFIGURATION-POLICY-002-PLAN`
- `FR-CONFIGURATION-POLICY-003-CAPABILITY`
- `FR-CONFIGURATION-POLICY-004-TARGETS`
- `FR-CONFIGURATION-POLICY-005-CHANGE`
- `FR-CONFIGURATION-POLICY-006-AUTHORITY`
- `HLR-PLATFORM-003`
- `NFR-PLATFORM-OPS-001`
- `NFR-PLATFORM-OPS-002`
- `NFR-PLATFORM-PERF-002`
- `NFR-PLATFORM-PRIV-001`
- `NFR-PLATFORM-REL-001`
- `NFR-PLATFORM-REL-002`
- `NFR-PLATFORM-SEC-001`
- `NFR-PLATFORM-SEC-002`

### Data requirements

- Exclusively owned implementation, documentation, and report surfaces: crates/spacesuit-core/src/policy/**, crates/spacesuit-core/src/authority/**, crates/spacesuit-cli/src/commands/extensions/policy/**, docs/concepts/capability-model.md, spec/reports/work-packages/WP-009/**.
- This package registers commands through its owned `crates/spacesuit-cli/src/commands/extensions/policy/**` surface and may make only the bounded additive Rust integration edits defined in the work-package registry; it cannot refactor or change behavior owned by WP-002 or WP-003.
- Direct Rust tests live beside the behavior they exercise or in an existing
  integration-test root. This package creates no evidence runner, package
  verifier, generated result corpus, parallel state store, or test-only
  runtime component.
- State and evidence use versioned typed contracts; secret values and user content never enter test reports.
- Reference-provider facts cover rootless/rootful mode, storage driver,
  active-or-null snapshotter, private-engine privilege requirements, every
  runtime-security control, and GPU no/all/specific behavior without exposing
  custom seccomp content or raw device identities.
- Retention follows the applicable durability, log, diagnostic, and release-evidence contracts.
- Canonical requirements, interfaces, specifications, and ADRs are read-only inputs unless a separately reviewed planning change names the exact mutation.

### Error handling requirements

- A missing hard dependency or entry-gate report yields `blocked`; a failed, skipped, or unverifiable criterion blocks this package contribution to G5.
- Unsupported provider behavior is diagnosed before credential-bearing work and is never approximated.
- Partial mutations are reconciled through exact ownership and journal receipts.

## Dependencies and constraints

### Hard work-package dependencies

- `WP-002`
- `WP-003`
- `WP-005`
- `WP-008`
- `WP-016`

### Entry gates

- `G4` must be accepted before this package starts.

### Gate contributions

- `G5` consumes this package evidence; `G5` is not an entry prerequisite for this package.

### Required cells and evidence scope

- Run capability golden, support, transition, suppression, and
  residual-authority matrices against typed reference-provider fixtures and
  every governed origin available after G4. Include low-level
  runtime-security/GPU pairwise and combination fixtures plus private-engine
  daemon/storage/snapshotter/privilege compatibility, the exact rendered
  initialization-template raw host grant, its closed mediated variant, and its
  strict explicit host-deny variant; publish complete per-origin provider obligations for WP-011 and
  WP-012.
- A later provider package replays shared suites on its own origins; an earlier package never claims evidence for a provider that does not yet exist.
- One branch, worktree, issue, and pull request are used for this package.

## Open questions

- None. A newly discovered choice that changes scope, security, platform support, interfaces, ownership, or acceptance behavior requires a planning change before implementation continues.

## Acceptance evidence

### Direct TESTCASE automation obligations

- `TC-ACC-CONFIGURATION-POLICY-001`
- `TC-CON-CONFIGURATION-POLICY-001`
- `TC-SEC-PLATFORM-001`
- `TC-SEC-PLATFORM-008`

### Reused TESTCASE evidence

- `TC-ACC-ENVIRONMENT-001` is owned by `WP-004`. Its accepted package result is a dependency input; this package does not rerun or copy that test corpus.
- `WP-003` contributes the accepted foundation slice of
  `TC-ACC-HOST-CONTROL-001`. This package relies on that slice and proves its
  own authority behavior through its direct obligations; it does not copy
  WP-003 tests.
- `TC-ACC-PLATFORM-001` is owned by `WP-014`. Its accepted package result is a dependency input; this package does not rerun or copy that test corpus.
- `TC-ACC-PROJECTIONS-001` is owned by `WP-008`. Its accepted package result is a dependency input; this package does not rerun or copy that test corpus.
- `TC-SEC-PLATFORM-009` is owned by `WP-001`. Its accepted package result is a dependency input; this package does not rerun or copy that test corpus.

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

- WP-009 owned implementation, fixtures, package-local automation, package report, owned documentation synchronization, and declared gate contributions for the requirement and interface IDs above.

## MODIFIED

- Package-local automation is added only for the direct obligations: TC-ACC-CONFIGURATION-POLICY-001, TC-CON-CONFIGURATION-POLICY-001, TC-SEC-PLATFORM-001, TC-SEC-PLATFORM-008. Canonical TESTCASE artifacts remain unchanged until WP-017 synchronizes links from frozen reports.
- Predecessor TESTCASE artifacts and reports remain unchanged; this package records only its direct test outcomes.
- No requirement, interface, detailed specification, or ADR behavior changes are authorized by this implementation package.

## REMOVED

- None. Any removal requires an owner-ratified scope and trace amendment.
