---
type: feature-spec
feature_id: '002'
title: Configuration and resolved plan
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-14'
modules_touched: [configuration-policy, platform]
interfaces_touched: [IFC-CONFIGURATION-POLICY-PLAN-001]
requirements_impacted:
- FR-CONFIGURATION-POLICY-001-CONFIG
- FR-CONFIGURATION-POLICY-002-PLAN
- FR-CONFIGURATION-POLICY-003-CAPABILITY
- FR-CONFIGURATION-POLICY-004-TARGETS
- FR-CONFIGURATION-POLICY-005-CHANGE
- FR-CONFIGURATION-POLICY-006-AUTHORITY
- HLR-PLATFORM-003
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
use_cases_impacted: [UC-AUTHORITY-001, UC-OPEN-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Configuration and resolved plan

## Context and problem statement

The owner authorized the 2026-12-14 GitHub default amendment under the
accepted WP-001/G1 prerequisite. A connected GitHub account can differ from
the project's CLI identity. Enable Codex's GitHub connector by default for
new and existing projects. Allow owners to opt out and use authenticated
`gh`. No CLI token is required for connector use. This change covers the
existing project compiler, schema, tests, configuration reference, Git guide
and examples. Include the resolved flag in the existing local comparison
under FR-PROJECTIONS-005-REFRESH AC-8. Authentication, grants and workspace
acquisition stay separate.

The owner-directed 2026-09-10 correction makes the existing YOLO initialization
settings the effective defaults for omitted Codex permission keys. This bounded
amendment is eligible under the accepted WP-001/G1 prerequisite and changes
only public-project expansion, its direct contract tests, and configuration
documentation. Explicit project values retain precedence.

This package is reopened by the 2026-08-24 usable-project amendment. The
earlier result proved parsing and schema behavior but did not prove that the
complete project contract survived compilation for runtime consumption.
Schema acceptance without an owning runtime consumer is not completion.

WP-002 delivers this outcome: Ship the strict public configuration contract and one deterministic immutable redacted plan consumed by every module and backend.

It may start only after every hard work-package dependency and entry gate listed below is complete or accepted. The gates it contributes to are outputs, not start conditions. A failed or unavailable prerequisite blocks the package; it does not authorize reduced scope, silent fallback, or a weaker realization.

## Goals and non-goals

### Goals

- Ship the strict public configuration contract and one deterministic immutable redacted plan consumed by every module and backend.
- Keep `.devcontainer/spacesuit.yaml` limited to documented user choices while
  privately expanding it into the typed runtime plan. Cover repository/ref,
  Compose build preference, environment and seed inputs, read-only/read-write
  mounts, Git/SSH/GitHub authentication, Codex settings, optional custom
  commit attribution, and update policy,
  `spacesuit_context`, skills, kubeconfig, network, container engine/GPU, and
  Radio. Compose owns the image selection; host backend selection, runtime
  plans, and provider state remain outside the project file.
- Keep the Codex baseline image-owned and arbitrary version selection out of
  project configuration and invocation overrides. Retain only a boolean
  connection-time official-release update policy.
- Apply typed invocation overrides with direct flag, invocation overlay,
  project file, then safe-default precedence.
- Accept correctly typed token literals and whole-value `env://`/`op://`
  references, redact them before canonicalization, and retain only opaque
  resolution bindings in component plans.
- Deliver only through the frozen module specifications and interfaces listed in this package.
- Produce automated, real-platform, secret-free evidence for the exact package cells and gate contributions named below.

### Non-goals

- Provider resource mutation or secret delivery during compilation.
- Capability presets, named security modes, or flat grant overrides.
- Runtime Codex download, app-server restart, context-file materialization, or
  container creation; this package only compiles their typed descriptors.
- Unlimited backward compatibility or silent source-file migration.

## Stakeholders and actors

- Product owner and gate approver: `@emyhrer`
- Package implementer and reviewers
- Developers using native macOS and Windows hosts
- Official native Codex client and environment app-server/runtime where applicable
- Selected Docker provider and kubeconfig projection where applicable

## User journeys and scenarios (source of truth for E2E behavior)

### Scenario 1: Configuration and resolved plan succeeds

```gherkin
Given WP-001 is complete and G1 is accepted
When valid configuration and fresh typed provider facts compile identically on supported hosts into one redacted plan with complete provenance
Then the package records a successful outcome without broadening any frozen contract
And every declared test and required package cell produces reviewable evidence
```

### Scenario 2: Required behavior fails or is unverifiable

```gherkin
Given the package is collecting evidence for G2, G3
When unknown, contradictory, colliding, unsupported, unverifiable, or missing required authority input is accepted or causes any host source, backend mutation, project execution, or credential delivery
Then the package records a failed or blocked contribution without weakening the resolved plan
And no dependent package or contributed gate is unlocked
```

## Requirements (mandatory)

### Functional and quality requirements

- `FR-CONFIGURATION-POLICY-001-CONFIG`
- `FR-CONFIGURATION-POLICY-002-PLAN`
- `FR-CONFIGURATION-POLICY-003-CAPABILITY`
- `FR-CONFIGURATION-POLICY-004-TARGETS`
- `FR-CONFIGURATION-POLICY-005-CHANGE`
- `FR-CONFIGURATION-POLICY-006-AUTHORITY`
- `HLR-PLATFORM-001`
- `HLR-PLATFORM-003`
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
  `.gitignore`, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`,
  `crates/spacesuit-core/Cargo.toml`, `crates/spacesuit-core/src/lib.rs`,
  `crates/spacesuit-core/src/configuration/**`,
  `crates/spacesuit-cli/Cargo.toml`, `crates/spacesuit-cli/src/main.rs`,
  `crates/spacesuit-cli/src/commands/**`,
  `schemas/spacesuit.project.schema.json`, `schemas/spacesuit.schema.json`,
  `tests/fixtures/configuration/**`, `docs/reference/configuration.md`,
  `.devcontainer/spacesuit.example.yaml`,
  `.github/workflows/quick-macos.yml`, and
  `spec/reports/work-packages/WP-002/**`.
- WP-002 creates the smallest Cargo workspace, core library entrypoint, and
  CLI command/extension seam needed by the configuration product slice. It
  does not create a backend facade, provider implementation, daemon, store,
  generator, or test infrastructure beyond ordinary Rust tests.
- The workspace/crate manifests, core library root, and CLI command router are
  shared additive integration points after WP-002 under the bounded exception
  in `spec/work-packages/README.md`; later packages cannot refactor or change
  behavior owned by WP-002 through that exception.
- State and evidence use versioned typed contracts; secret values and user content never enter test reports.
- Retention follows the applicable durability, log, diagnostic, and release-evidence contracts.
- Canonical requirements, interfaces, specifications, and ADRs are read-only inputs unless a separately reviewed planning change names the exact mutation.

### Error handling requirements

- A missing hard dependency or entry-gate report yields `blocked`; a failed, skipped, or unverifiable criterion blocks this package contribution to G2, G3.
- Unsupported provider behavior is diagnosed before credential-bearing work and is never approximated.
- Parsing and compilation are read-only and emit no partial plan or mutation.

## Dependencies and constraints

### Hard work-package dependencies

- `WP-001`

### Entry gates

- `G1` must be accepted before this package starts.

### Gate contributions

- `G2` consumes this package evidence; `G2` is not an entry prerequisite for this package.
- `G3` consumes this package evidence; `G3` is not an entry prerequisite for this package.

### Required cells and evidence scope

- Run deterministic configuration, path, case, Unicode, drive, declared-UNC, link, line-ending, and serialization fixtures on native macOS and Windows; no provider resource is required.
- For every public project field, prove the redacted component plan retains
  one typed descriptor and names its owning consumer. A descriptor-drop
  sentinel must fail. This package does not claim the later real-provider
  effect, but it cannot report completion with a field that disappears after
  parsing.
- A later provider package replays shared suites on its own origins; an earlier package never claims evidence for a provider that does not yet exist.
- Hosted macOS checks are bounded smoke checks only: the shared workflow runs
  the three Cargo acceptance commands once on Apple Silicon and Intel with an
  eight-minute per-cell timeout. Full macOS qualification remains WP-014-owned.
- One branch, worktree, issue, and pull request are used for this package.

## Open questions

- None. A newly discovered choice that changes scope, security, platform support, interfaces, ownership, or acceptance behavior requires a planning change before implementation continues.

## Acceptance evidence

### Direct TESTCASE automation obligations

- `TC-ACC-CONFIGURATION-POLICY-001`
- `TC-CON-CONFIGURATION-POLICY-001`
- `TC-CON-PLATFORM-001`
- `TC-SEC-PLATFORM-001`

### Predecessor result

- The accepted WP-001/G1 result establishes eligibility only. WP-002 does not
  replay the feasibility test or copy its artifacts.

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

- WP-002 owned implementation, fixtures, package-local automation, package report, owned documentation synchronization, and declared gate contributions for the requirement and interface IDs above.

## MODIFIED

- The GitHub default changes FR-CONFIGURATION-POLICY-001-CONFIG AC-13,
  SPEC-CONFIGURATION-POLICY-001-PLAN, IFC-CONFIGURATION-POLICY-PLAN-001
  INV-5 and its schema identifier, and TC-CON-CONFIGURATION-POLICY-001.
  The public document stays at schema 1. Existing templates inherit the
  default through project expansion.

- The 2026-09-10 correction names exactly
  `FR-CONFIGURATION-POLICY-001-CONFIG` AC-12,
  `SPEC-CONFIGURATION-POLICY-001-PLAN`,
  `IFC-CONFIGURATION-POLICY-PLAN-001` INV-5, and
  `TC-CON-CONFIGURATION-POLICY-001` for the missing-key default clarification.
  No schema shape, module boundary, environment grant, or existing thread
  permission is changed.
- Owner-approved 2026-08-28 contract amendment keeps native provider mechanics
  out of project settings; makes `container` optional; adds the narrow
  `container.compose_build` launch preference; nests engine/GPU beneath
  `container`; introduces ordered `spacesuit_context` sources; scopes Codex
  auto-update and statusline; and advances
  `IFC-CONFIGURATION-POLICY-PLAN-001` to 4.0.0.
- The same bounded amendment treats `agents.codex.commit_attribution` as one
  optional Spacesuit-owned identity retained at `codex.commitAttribution`,
  rejects the removed raw upstream field, and never emits it into
  `config.toml` or `codex_git_commit`.
- Package-local automation is added only for the direct obligations: TC-ACC-CONFIGURATION-POLICY-001, TC-CON-CONFIGURATION-POLICY-001, TC-CON-PLATFORM-001, TC-SEC-PLATFORM-001. Canonical TESTCASE artifacts remain unchanged until WP-017 synchronizes links from frozen reports.
- Predecessor TESTCASE artifacts and reports remain unchanged and are not
  replayed by this package.
- The directly named requirement, interface, specification, and testcase
  artifacts are updated only for the approved compact-project amendment.

## REMOVED

- Project-authored native-provider mechanics and arbitrary context targets or
  precedence.
