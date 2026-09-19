---
type: feature-spec
feature_id: '003'
title: Host-control foundation
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-26'
modules_touched: [host-control, platform]
interfaces_touched: [IFC-HOST-CONTROL-OPERATIONS-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
requirements_impacted:
- FR-HOST-CONTROL-001-COMMAND
- FR-HOST-CONTROL-002-LIFECYCLE
- FR-HOST-CONTROL-003-OWNERSHIP
- HLR-PLATFORM-001
- HLR-PLATFORM-005
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-OPS-002
- NFR-PLATFORM-OPS-003
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-REL-002
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
use_cases_impacted: [UC-OPEN-001, UC-RECOVERY-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Host-control foundation

## Context and problem statement

This package is reopened by the 2026-08-24 usable-project amendment. The
one-file initializer and command router omitted the required Dev Containers
entry and the real `launch` developer journey with optional native connection.

WP-003 delivers this outcome: provide the small daemonless native Rust command,
process, identity, ownership, journal, lock, admission, and provider-neutral
foundations used by later packages. It does not implement those later packages'
environment, workspace, provider, concurrency, operations, or Radio behavior.

It may start only after every hard work-package dependency and entry gate listed below is complete or accepted. The gates it contributes to are outputs, not start conditions. A failed or unavailable prerequisite blocks the package; it does not authorize reduced scope, silent fallback, or a weaker realization.

## Goals and non-goals

### Goals

- Provide the daemonless native Rust command, process, identity, ownership,
  journal, lock, admission-supervisor, and provider-neutral foundations needed
  by the next work packages.
- Implement the six-file project initializer and the typed `launch` foundation
  so CLI attach and VS Code Dev Containers use one realization path.
- Deliver only through the frozen module specifications and interfaces listed in this package.
- Produce automated, real-platform, secret-free evidence for the exact package cells and gate contributions named below.

### Non-goals

- A resident privileged daemon or shell-string command runner.
- Module-specific Docker, external-target, workspace, or Codex business behavior.
- Real-provider lifecycle, resource-limit, pool, lease, log-retention,
  diagnostics, update, cleanup, or Radio behavior assigned to later packages.
- Mutation or cleanup selected only by mutable names or labels.

## Stakeholders and actors

- Product owner and gate approver: `@emyhrer`
- Package implementer and reviewers
- Developers using native macOS and Windows hosts
- Official native Codex client and environment app-server/runtime where applicable
- Selected Docker provider and kubeconfig projection where applicable

## User journeys and scenarios (source of truth for E2E behavior)

### Scenario 1: Host-control foundation succeeds

```gherkin
Given WP-002 is complete and G1 is accepted
When native commands and provider operations use typed subprocesses, immutable identities, exact ownership receipts, recoverable journals, and stable human/machine outcomes
Then the package records a successful outcome without broadening any frozen contract
And every declared test and required package cell produces reviewable evidence
```

### Scenario 2: Required behavior fails or is unverifiable

```gherkin
Given the package is collecting evidence for G2, G3
When a governed workload influenced by project input reaches a host runner, a conflicting mutation escapes locking, an ambiguous resource is changed, or process/terminal semantics differ silently by host
Then the package records a failed or blocked contribution without weakening the resolved plan
And no dependent package or contributed gate is unlocked
```

## Requirements (mandatory)

### Functional and quality requirements

- `FR-HOST-CONTROL-001-COMMAND`
- `FR-HOST-CONTROL-002-LIFECYCLE`
- `FR-HOST-CONTROL-003-OWNERSHIP`
- `HLR-PLATFORM-001`
- `HLR-PLATFORM-005`
- `NFR-PLATFORM-OPS-001`
- `NFR-PLATFORM-OPS-002`
- `NFR-PLATFORM-OPS-003`
- `NFR-PLATFORM-PRIV-001`
- `NFR-PLATFORM-REL-001`
- `NFR-PLATFORM-REL-002`
- `NFR-PLATFORM-SEC-001`
- `NFR-PLATFORM-SEC-002`

### Data requirements

- Exclusively owned implementation, documentation, and evidence surfaces:
  `crates/spacesuit-cli/src/commands/foundation/**`,
  `crates/spacesuit-cli/src/commands/mod.rs`,
  `crates/spacesuit-core/src/backend/**`,
  `crates/spacesuit-core/src/host_control/**`,
  `crates/spacesuit-core/src/process/**`, `docs/guides/host-integration.md`,
  and `spec/reports/work-packages/WP-003/**`.
- WP-003 owns the trusted admission-supervisor state machine and journal seam. It consumes, but does not redefine, the namespace-bound `NetworkNamespaceAdmissionBinding` and `NetworkAdmissionDecision` from `IFC-NETWORK-CONTROL-ENFORCEMENT-001`.
- WP-003 consumes the WP-002 resolved-plan and CLI-extension seams. It owns
  backend provider/facade and host-control behavior without redefining the
  shared workspace or configuration contract.
- WP-003 may make only the bounded additive Rust integration edits defined in
  the work-package registry to register its owned modules and commands; it may
  not refactor or change WP-002-owned behavior.
- State and evidence use versioned typed contracts; secret values and user content never enter test reports.
- Retention follows the applicable durability, log, diagnostic, and release-evidence contracts.
- Canonical requirements, interfaces, specifications, and ADRs are read-only inputs unless a separately reviewed planning change names the exact mutation.
- `spec/system/interfaces/host-control/init-template.yaml` is the frozen
  read-only initialization source. WP-003 implements it without adding a
  third output or alternate template. Read-only Docker context discovery
  selects Docker Desktop or OrbStack unless the caller supplies an explicit
  backend and context; source and packaged binaries behave identically.

### Error handling requirements

- A missing hard dependency or entry-gate report yields `blocked`; a failed, skipped, or unverifiable criterion blocks this package contribution to G2, G3.
- Unsupported provider behavior is diagnosed before credential-bearing work and is never approximated.
- Partial mutations are reconciled through exact ownership and journal receipts.

## Dependencies and constraints

### Hard work-package dependencies

- `WP-002`

### Entry gates

- `G1` must be accepted before this package starts.

### Gate contributions

- `G2` consumes this package evidence; `G2` is not an entry prerequisite for this package.
- `G3` consumes this package evidence; `G3` is not an entry prerequisite for this package.

### Required cells and evidence scope

- Run native Windows tests for the package-owned process, path, lock, journal,
  ownership, initialization, admission, and typed fake-provider behavior. After
  merge, run one bounded manual macOS arm64/amd64 smoke workflow under the
  project-wide USD 20 cap. Full macOS conformance remains WP-014 work on the
  owner's physical Mac.
- Prove bare `spacesuit` and explicit `spacesuit launch` normalize to the same
  non-attaching request. Prove `spacesuit launch --connect` uses that same
  realization, starts the image-owned app-server, and then attaches the native
  Codex client. Prove omitted `--session` selects literal `default` and an
  explicit `--session` selects a named independent environment. Prove
  `spacesuit init` atomically creates
  only its previewed `.devcontainer/spacesuit.yaml`,
  `.devcontainer/spacesuit.compose.yaml`, `.devcontainer/devcontainer.json`,
  and `.devcontainer/.gitignore`,
  returns the dedicated initialization result without an environment identity,
  refuses conflicts at any destination file, preserves any other
  existing `.devcontainer` content, and performs zero environment/credential/
  Codex-session access. Remote branch, explicit-ref, detached-
  commit, and local-only renders must match the frozen bytes and digest rules.
- Exercise successful init through the same CLI handler from both an ordinary
  source build and a packaged binary. The generated project selects the
  documented stable official image tag; no release-specific image identity is
  compiled into or required by the executable.
- A later provider package adds the shared TESTCASE clauses for its own real
  origins; WP-003 never claims provider, lifecycle, concurrency, resource,
  operations, or Radio evidence for behavior that does not yet exist.
- Exercise the provider-neutral admission supervisor with a fresh one-use nonce. Prove that project entrypoints, hooks, attach/exec, credentials, Codex, and Radio remain closed until the exact namespace binding, helper exit and removal, final authority, and current external denial proof pass. Any restart, restore, namespace recreation, late attachment, or stale receipt closes admission and requires a new epoch.
- One `codex/wp-003-host-control-foundation` branch and one pull request are
  used. The primary worktree is used because the canonical `spec/` tree is
  intentionally local and ignored.

## Open questions

- None. `init-template.yaml` freezes the sole default template, exact
  six-file manifest, deterministic substitutions, and shared Compose/Dev
  Containers service.
  Any proposed expansion requires a separately reviewed planning change.

## Acceptance evidence

### Package-owned slices of shared TESTCASEs

- `TC-ACC-HOST-CONTROL-001`: request normalization, `launch`, and six-file
  atomic init clauses in step 1, journal recovery in step 2 through a typed fake provider,
  immutable ownership comparison from step 4 without real cleanup, and the
  provider-neutral admission-supervisor clauses in step 8.
- `TC-CON-HOST-CONTROL-001`: only the contract version, common envelope,
  initialization, lifecycle/journal, ownership, stable-error, and admission
  records implemented by this package. Later operation families remain with
  their owning packages.
- `TC-SEC-PLATFORM-005`: only the fail-closed recorded-versus-observed
  ownership decision using typed fake observations. Real Docker, Kubernetes,
  destructive-scope and cleanup scenarios remain with WP-005, WP-011, WP-012,
  and WP-016; independent-environment concurrency remains with WP-013.

`TC-PERF-PLATFORM-002` has no WP-003 functional requirement in its `verifies`
set and is not a WP-003 obligation. Its environment, concurrency, log,
operations, and Radio clauses remain with their owning later packages.

### Reused TESTCASE evidence

- `TC-ACC-CODEX-001` is owned by `WP-001`. Its accepted package result is a dependency input; this package does not rerun or copy that test corpus.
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

- WP-003 owned implementation, fixtures, package-local automation, package report, owned documentation synchronization, and declared gate contributions for the requirement and interface IDs above.

## MODIFIED

- Ordinary Rust tests cover only the package-owned slices named above. No
  separate runner, verifier, fixture hierarchy, or raw evidence corpus is
  created. Canonical TESTCASE artifacts remain unchanged until WP-017
  synchronizes links from concise package reports.
- Predecessor TESTCASE artifacts and reports remain unchanged; this package records only its direct test outcomes.
- No requirement, interface, detailed specification, or ADR behavior changes are authorized by this implementation package.

## REMOVED

- None. Any removal requires an owner-ratified scope and trace amendment.
