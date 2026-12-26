---
type: feature-spec
feature_id: '017'
title: Release qualification
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-23'
modules_touched:
- platform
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
interfaces_touched:
- IFC-BACKEND-DOCKER-PROVIDER-001
- IFC-CODEX-SESSION-001
- IFC-CONFIGURATION-POLICY-PLAN-001
- IFC-ENVIRONMENT-DEFINITION-001
- IFC-ENVIRONMENT-RADIO-SESSION-001
- IFC-HOST-CONTROL-OPERATIONS-001
- IFC-HOST-CONTROL-RUNTIME-002
- IFC-KUBERNETES-TARGETS-ACCESS-001
- IFC-NETWORK-CONTROL-ENFORCEMENT-001
- IFC-PLATFORM-PUBLIC-CONTENT-001
- IFC-PROJECTIONS-MATERIALIZATION-001
- IFC-RADIO-AGENT-DRIVER-001
- IFC-RADIO-PROVIDER-001
- IFC-WORKSPACE-MANAGED-STATE-001
requirements_impacted:
- FR-BACKEND-DOCKER-001-REALIZE
- FR-BACKEND-DOCKER-002-ENGINE
- FR-BACKEND-DOCKER-004-PLATFORM
- FR-CODEX-001-PAIR
- FR-CODEX-002-REMOTE
- FR-CODEX-003-INTERACTIVE
- FR-CODEX-004-HEADLESS
- FR-CODEX-005-TRANSPORT
- FR-CODEX-006-CONTROL
- FR-CONFIGURATION-POLICY-001-CONFIG
- FR-CONFIGURATION-POLICY-002-PLAN
- FR-CONFIGURATION-POLICY-003-CAPABILITY
- FR-CONFIGURATION-POLICY-004-TARGETS
- FR-CONFIGURATION-POLICY-005-CHANGE
- FR-CONFIGURATION-POLICY-006-AUTHORITY
- FR-CONFIGURATION-POLICY-007-RADIO
- FR-ENVIRONMENT-001-IMAGES
- FR-ENVIRONMENT-002-TOOLS
- FR-ENVIRONMENT-003-RUNTIME
- FR-ENVIRONMENT-004-BUILD
- FR-ENVIRONMENT-005-RADIO-SESSION
- FR-HOST-CONTROL-001-COMMAND
- FR-HOST-CONTROL-002-LIFECYCLE
- FR-HOST-CONTROL-003-OWNERSHIP
- FR-HOST-CONTROL-004-DURABILITY
- FR-HOST-CONTROL-005-CONCURRENCY
- FR-HOST-CONTROL-006-OPERATIONS
- FR-HOST-CONTROL-008-RADIO
- FR-HOST-CONTROL-009-RUNTIME-CONTROLLER
- FR-KUBERNETES-TARGETS-001-PREFLIGHT
- FR-KUBERNETES-TARGETS-002-BOUNDARY
- FR-KUBERNETES-TARGETS-003-POLICY
- FR-KUBERNETES-TARGETS-004-CLEANUP
- FR-NETWORK-CONTROL-001-PROGRAM
- FR-NETWORK-CONTROL-002-EGRESS
- FR-NETWORK-CONTROL-003-INGRESS
- FR-NETWORK-CONTROL-004-HEALTH
- FR-PLATFORM-001-SCOPE
- FR-PLATFORM-002-PLATFORM
- FR-PLATFORM-003-RELEASE
- FR-PROJECTIONS-001-INPUTS
- FR-PROJECTIONS-002-CONTEXT
- FR-PROJECTIONS-003-KUBECONFIG
- FR-PROJECTIONS-004-SECRETS
- FR-PROJECTIONS-005-REFRESH
- FR-PROJECTIONS-006-RADIO
- FR-RADIO-001-BINDING
- FR-RADIO-002-SLACK-SOCKET
- FR-RADIO-003-AUTHORITY
- FR-RADIO-004-AGENT-DRIVER
- FR-RADIO-005-ATTACHMENTS
- FR-RADIO-006-DELIVERY
- FR-RADIO-007-LIFECYCLE
- FR-RADIO-008-MISSION-CONTROL
- FR-RADIO-009-CONCURRENT-AGENTS
- FR-RADIO-010-CATALOG-CONTROLS
- FR-RADIO-011-NOTIFICATIONS
- FR-WORKSPACE-001-ACQUIRE
- FR-WORKSPACE-002-REFS
- FR-WORKSPACE-003-DURABILITY
- FR-WORKSPACE-004-BOUNDARY
- HLR-PLATFORM-001
- HLR-PLATFORM-002
- HLR-PLATFORM-003
- HLR-PLATFORM-004
- HLR-PLATFORM-005
- HLR-PLATFORM-006
- HLR-PLATFORM-007
- HLR-PLATFORM-008
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-OPS-002
- NFR-PLATFORM-OPS-003
- NFR-PLATFORM-PERF-001
- NFR-PLATFORM-PERF-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-PRIV-002
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-REL-002
- NFR-PLATFORM-REL-003
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
- NFR-PLATFORM-SEC-003
use_cases_impacted: [UC-AUTHORITY-001, UC-CONCURRENCY-001, UC-HEADLESS-001, UC-INSTALL-001, UC-KUBERNETES-001, UC-MISSION-CONTROL-001, UC-OPEN-001, UC-RADIO-001, UC-RECOVERY-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Release qualification

## Context and problem statement

WP-017 delivers this outcome: Qualify and publish v1 only when every requirement, platform cell, security claim, operation, public statement, and supply-chain artifact has repeatable accepted evidence.

It may start bounded Windows and platform-independent prequalification only
after every hard work-package dependency and entry gate listed below is
complete or accepted. The owner confirmed physical Mac completion on October 30. G9 records
automatic artifact/pipeline verification and requires no separate aggregate
owner verdict. A failed or unavailable
criterion never authorizes reduced scope, silent fallback, or a weaker
realization.

## Goals and non-goals

### Goals

- Qualify and publish v1 only when every requirement, platform cell, security claim, operation, public statement, and supply-chain artifact has repeatable accepted evidence.
- Deliver only through the frozen module specifications and interfaces listed in this package.
- Produce automated, real-platform, secret-free evidence for the exact package cells and gate contributions named below.

### Non-goals

- Adding features during release-candidate freeze.
- Waiving or quarantining a required cell or test, a negative test,
  high/critical security finding, or broken public claim.
- Making an optional backend evaluation a v1 dependency or substitute.

## Stakeholders and actors

- Product owner and gate approver: `@emyhrer`
- Package implementer and reviewers
- Developers using native macOS and Windows hosts
- Official native Codex client and environment app-server/runtime where applicable
- Native Rust app-server client, Slack Socket Mode/Web API, and
  official Slack native clients where Radio evidence applies
- Selected Docker provider and kubeconfig projection where applicable

## User journeys and scenarios (source of truth for E2E behavior)

### Scenario 1: Release qualification succeeds

```gherkin
Given WP-002 through WP-016 are complete and WP-019 is complete and WP-020 is
complete and WP-021 is implementation-complete and G1R G2 through G8 G8R and G10 are accepted
When all required predecessor reports and the full release, security, failure,
performance, documentation, packaging, and supply-chain checks pass
with no claim beyond evidence
Then the package records a successful outcome without broadening any frozen contract
And every declared test and required package cell produces reviewable evidence
```

### Scenario 1a: Windows-first prequalification proceeds without a release claim

```gherkin
Given every WP-017 hard dependency is implementation-complete and G1R G3 G4 G5 G6 G7 and G8 are accepted
And the owner has deferred the remaining G2 and G8R native-macOS cells
When Windows and platform-independent release checks run
Then their exact results are retained as WP-017 prequalification evidence
And the result states its tested artifact scope without a separate aggregate release acceptance
```

### Scenario 2: Required behavior fails or is unverifiable

```gherkin
Given the package is collecting evidence for G9
When any required result is failed, skipped, stale, unverifiable, insecure, incompatible, inaccessible, unlicensed, undocumented, or inconsistent with public claims
Then the package records a failed or blocked contribution without weakening the resolved plan
And no dependent package or contributed gate is unlocked
```

## Requirements (mandatory)

### Functional and quality requirements

- `FR-BACKEND-DOCKER-001-REALIZE`
- `FR-BACKEND-DOCKER-002-ENGINE`
- `FR-BACKEND-DOCKER-004-PLATFORM`
- `FR-KUBERNETES-TARGETS-001-PREFLIGHT`
- `FR-KUBERNETES-TARGETS-002-BOUNDARY`
- `FR-KUBERNETES-TARGETS-003-POLICY`
- `FR-KUBERNETES-TARGETS-004-CLEANUP`
- `FR-CODEX-001-PAIR`
- `FR-CODEX-002-REMOTE`
- `FR-CODEX-003-INTERACTIVE`
- `FR-CODEX-004-HEADLESS`
- `FR-CODEX-005-TRANSPORT`
- `FR-CODEX-006-CONTROL`
- `FR-CONFIGURATION-POLICY-001-CONFIG`
- `FR-CONFIGURATION-POLICY-002-PLAN`
- `FR-CONFIGURATION-POLICY-003-CAPABILITY`
- `FR-CONFIGURATION-POLICY-004-TARGETS`
- `FR-CONFIGURATION-POLICY-005-CHANGE`
- `FR-CONFIGURATION-POLICY-006-AUTHORITY`
- `FR-CONFIGURATION-POLICY-007-RADIO`
- `FR-ENVIRONMENT-001-IMAGES`
- `FR-ENVIRONMENT-002-TOOLS`
- `FR-ENVIRONMENT-003-RUNTIME`
- `FR-ENVIRONMENT-004-BUILD`
- `FR-HOST-CONTROL-001-COMMAND`
- `FR-HOST-CONTROL-002-LIFECYCLE`
- `FR-HOST-CONTROL-003-OWNERSHIP`
- `FR-HOST-CONTROL-004-DURABILITY`
- `FR-HOST-CONTROL-005-CONCURRENCY`
- `FR-HOST-CONTROL-006-OPERATIONS`
- `FR-NETWORK-CONTROL-001-PROGRAM`
- `FR-NETWORK-CONTROL-002-EGRESS`
- `FR-NETWORK-CONTROL-003-INGRESS`
- `FR-NETWORK-CONTROL-004-HEALTH`
- `FR-PLATFORM-001-SCOPE`
- `FR-PLATFORM-002-PLATFORM`
- `FR-PLATFORM-003-RELEASE`
- `FR-RADIO-001-BINDING`
- `FR-RADIO-002-SLACK-SOCKET`
- `FR-RADIO-003-AUTHORITY`
- `FR-RADIO-004-AGENT-DRIVER`
- `FR-RADIO-005-ATTACHMENTS`
- `FR-RADIO-006-DELIVERY`
- `FR-RADIO-007-LIFECYCLE`
- `FR-PROJECTIONS-001-INPUTS`
- `FR-PROJECTIONS-002-CONTEXT`
- `FR-PROJECTIONS-003-KUBECONFIG`
- `FR-PROJECTIONS-004-SECRETS`
- `FR-PROJECTIONS-005-REFRESH`
- `FR-WORKSPACE-001-ACQUIRE`
- `FR-WORKSPACE-002-REFS`
- `FR-WORKSPACE-003-DURABILITY`
- `FR-WORKSPACE-004-BOUNDARY`
- `HLR-PLATFORM-001`
- `HLR-PLATFORM-002`
- `HLR-PLATFORM-003`
- `HLR-PLATFORM-004`
- `HLR-PLATFORM-005`
- `HLR-PLATFORM-006`
- `HLR-PLATFORM-007`
- `NFR-PLATFORM-OPS-001`
- `NFR-PLATFORM-OPS-002`
- `NFR-PLATFORM-OPS-003`
- `NFR-PLATFORM-PERF-001`
- `NFR-PLATFORM-PERF-002`
- `NFR-PLATFORM-PRIV-001`
- `NFR-PLATFORM-PRIV-002`
- `NFR-PLATFORM-REL-001`
- `NFR-PLATFORM-REL-002`
- `NFR-PLATFORM-REL-003`
- `NFR-PLATFORM-SEC-001`
- `NFR-PLATFORM-SEC-002`
- `NFR-PLATFORM-SEC-003`

### Data requirements

- Exclusively owned implementation, documentation, and evidence surfaces:
  release/**, .github/workflows/release-candidate.yml,
  .github/workflows/release.yml, README.md,
  docs/assets/PROVENANCE.md, docs/assets/visual-brief.md,
  docs/concepts/how-it-works.md, docs/project/contributing.md,
  docs/project/release-evidence.md, docs/reference/platform-matrix.md,
  docs/security/limitations.md, docs/security/model.md,
  docs/security/reporting.md, spec/reports/work-packages/WP-017/**, and
  spec/reports/gates/G9/**.
- Checkpoint H may add dependency notices to the existing native package
  assemblers and their packaging-only CI/test steps: `packaging/windows/**`,
  `packaging/macos/**`, `.github/workflows/quick-macos.yml`, and
  `tests/platform/macos/package-smoke.sh`. This consumes the completed
  WP-014/WP-015 distribution paths; it changes no installer ownership,
  runtime behavior, public interface or security policy.
- T009 may wire release signing and final artifact verification into those
  same native assemblers and packaging-only checks. The owner's September 26
  direction selects the separate `spacesuitdev/homebrew-spacesuit` tap, with a
  source-built formula, standard Homebrew bottles, its build/publication
  workflows and installation/maintenance documentation. Update the tap through
  pull requests; retain its independent history and existing visibility.
  Signing-provider selection and credentials remain explicit owner inputs.
- Checkpoint H may also add attribution data to the three existing image
  assemblers and their closed build contexts: `images/base/Dockerfile`,
  `images/radio-hub/Dockerfile`, `images/runtime-controller/Dockerfile`, and
  their adjacent `Dockerfile.dockerignore` files. Build-only license tooling
  and upstream source inputs must not enter the runtime images. This changes
  no runtime code, activation rule, service, privilege or network policy.
- This package may make only the bounded additive Rust integration edits defined in the work-package registry when required by its owned implementation; it cannot refactor or change behavior owned by WP-002 or WP-003.
- State and evidence use versioned typed contracts; secret values and user content never enter test reports.
- Retention follows the applicable durability, log, diagnostic, and release-evidence contracts.
- Canonical requirements, interfaces, specifications, and ADRs are read-only inputs unless a separately reviewed planning change names the exact mutation.

### Error handling requirements

- A missing hard dependency or entry-gate report yields `blocked`; a failed, skipped, or unverifiable criterion blocks this package contribution to G9.
- A quarantine on any required result is a failure. A non-required diagnostic
  quarantine is accepted only with owner, issue, reason, affected trace set,
  creation date, expiry within 30 days, and release disposition.
- Unsupported provider behavior is diagnosed before credential-bearing work and is never approximated.
- Partial mutations are reconciled through exact ownership and journal receipts.

## Dependencies and constraints

### Hard work-package dependencies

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
- `WP-014`
- `WP-015`
- `WP-016`
- `WP-019`
- `WP-020`
- `WP-021`

### Entry gates

- `G3` must be accepted before this package starts.
- `G4` must be accepted before this package starts.
- `G5` must be accepted before this package starts.
- `G6` must be accepted before this package starts.
- `G7` must be accepted before this package starts.
- `G8` must be accepted before this package starts.
- `G1R` must be accepted before this package starts.

### Finalization

Existing implementation gates retain their own evidence and ownership.
The October 30 owner direction removes a separate aggregate release-acceptance
verdict. T009 completes when its signed artifact and publication checks pass;
G9 records those automated outcomes.

### Gate contributions

- `G9` consumes this package evidence; `G9` is not an entry prerequisite for this package.

### Required cells and evidence scope

- Run independently provable Windows and platform-independent cells while the
  artifact-signing configuration is pending; retain exact failures and skips.
- Replay every required matrix cell on real hosts and targets, freeze exact version windows and reference hardware, and bind all evidence to signed immutable release artifacts.
- Replay the required Slack-first Radio corpus on every declared macOS and
  native-Windows cell, including native Rust app-server operations, principal denials,
  token nonprojection, deduplication, recovery, rate limits, attachments,
  notifications, and provider outage.
- Validate `IFC-PLATFORM-PUBLIC-CONTENT-001`, publish the final README without a
  maturity note or legend, execute every runnable example, and reconcile all
  page, claim, and asset records with accepted evidence.
- Run credential-bearing live Codex, Slack, and external-provider checks only
  on protected scheduled or release-candidate infrastructure; retain redacted
  metadata rather than user content.
- A later provider package replays shared suites on its own origins; an earlier package never claims evidence for a provider that does not yet exist.
- One branch, worktree, issue, and pull request are used for this package.

## Independent Windows candidate precheck (2026-09-25)

The owner's Windows-only release work continues checkpoint J using the existing
candidate workflow. Windows package construction and qualification must not
require image publication, registry access or completion of image scans. Add a
manual `windows_only` selection, default false, that skips image builds, image
scans and official Codex image-release lookup. Reject combining it with image
publication. Normal image-including runs retain all existing scan failures and
candidate-only publication rules; a successful Windows artifact does not turn
a failed image qualification into a successful release.

The existing Windows jobs freeze one source revision, run the existing Rust
checks, build and verify the unsigned archive, then exercise its setup and CLI
from the expanded archive in a disposable installation root. Check fresh and
repeated installation, version identity, owned-only uninstall and exact PATH
restoration. This is a hosted Windows precheck, not native Windows 10, signing,
different-version rollback, image qualification or final release acceptance.
Keep the existing local I/J results and fixed artifacts intact.

Scope is the existing candidate workflow, its direct supply-chain test intent,
package planning, release-evidence page and concise WP-017 result. No new
workflow, runtime code, service, signing provider or public release is added.

## Complete manual publication and Homebrew (2026-09-25)

The owner additionally requires a manually started pipeline that can finish
publication, including the Homebrew tap. Preparing this automation belongs to
J/K and does not accept G9 or undo the existing account, registry, security or
physical-test deferrals. The Windows-only precheck above remains independently
usable while those inputs are unavailable.

The publication path must distribute the exact qualified native packages and
image digests, publish their verification material and release notes, promote
final image aliases only after qualification, and complete the tap update
through its required pull request and squash merge. Homebrew must consume the
same Mac DMGs and checksums; it must not rebuild Spacesuit or introduce a
second Mac package format. Verify installed CLI identity and owned removal on
both hosted Mac architectures. Public release requires valid Windows signing
and Mac Developer ID/notarization; choosing and configuring the Windows
signing service remains an owner decision. Missing credentials must fail the
publish preflight, not silently select unsigned output. No account purchase,
external-service provisioning or actual release is authorized by preparation.

The owner's subsequent September 25 direction defers signing until public
release. Continue current internal builds, testing and pipeline preparation
with explicitly unsigned artifacts. Signing-provider selection, account setup
and signing integration are not prerequisites for this work. Revisit them
when preparing public distribution; the public-release signature requirements
above remain unchanged. This deferral does not authorize public publication.

The owner's following instruction to complete and fully test the formula
authorizes an unsigned private Homebrew test delivery. Retain both native
DMGs from passing package checks, publish their exact bytes and checksums in
a private, non-latest prerelease tagged `homebrew-test-<source-prefix>`, and
add `Formula/spacesuit.rb` to the selected tap through its required PR and
squash merge. Keep unsigned filenames and an explicit formula caveat. Give
the formula a prerelease version below the eventual public product version;
its test must still verify the packaged product's exact version and source.
Download and exercise the actual merged tap on both hosted Mac architectures,
without prepopulating the download cache. This is private distribution
evidence, not public release, signing, image qualification or a G9 verdict.

## 2026-09-18 candidate pipeline correction

The owner directed continued release qualification, including the known
pipeline gaps and WP-021/Mission Control acceptance. WP-022 remains outside
the first-release dependency graph. Physical Mac qualification and signing
access remain owner-deferred finalization inputs.

The package is in review for that explicit prequalification scope. This
lifecycle transition does not accept G2, G8R, G10, or G9, establish completed
release evidence, or authorize final publication.

The existing release-candidate workflow must publish only run-specific
candidate tags, including for version-tag triggers. It must never assign
`latest`, major, minor, or final version aliases or imply G9 acceptance.
Resolve the selected official Codex release once before building so both
architectures use the same release. Validate the canonical specification in
the same checkout as the code, following the owner's subsequent restoration
of tracked `spec/`; no separate specification repository or pin is used.

Inspect immutable platform manifests and run vulnerability checks on the base,
Radio Hub, and Runtime Controller for both Linux AMD64 and ARM64. Unknown or
missing platform digests and every unresolved high/critical finding, including
those without a fix, fail. The unsigned Windows package remains explicitly a
precheck. Final signatures, notarization, inventories, native journeys,
rollback/uninstall and applicable implementation evidence must all
precede final publication of the exact qualified artifacts.

This correction changes the existing workflow and its release-evidence guide,
with concise private results. It adds no product code, service, store,
dependency, or custom qualification/evidence framework.

## Open questions

- None. A newly discovered choice that changes scope, security, platform support, interfaces, ownership, or acceptance behavior requires a planning change before implementation continues.

## Acceptance evidence

### Direct TESTCASE automation obligations

- None. This package aggregates already automated evidence without taking over another package test obligation.

### Reused TESTCASE evidence

- WP-021 Mission Control acceptance and security are required: replay
  `TC-ACC-RADIO-003` and `TC-SEC-RADIO-004` through their existing product
  targets, including mobile navigation, approvals, attachments, multiple
  projects, active-work client handoff, and interrupted lifecycle recovery.
  Keep unavailable physical-mobile results visibly pending.

- `TC-ACC-BACKEND-DOCKER-001` is owned by `WP-011`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-ACC-KUBERNETES-TARGETS-001` is owned by `WP-012`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-ACC-CODEX-001` is owned by `WP-001`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-ACC-CODEX-003` is automated by `WP-006`. This package replays its
  project-local shim isolation evidence without modifying the TESTCASE,
  automation source, or predecessor report.
- `TC-ACC-CODEX-002` is owned by `WP-019`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-ACC-CONFIGURATION-POLICY-001` is owned by `WP-002`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-ACC-ENVIRONMENT-001` is owned by `WP-004`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-ACC-HOST-CONTROL-001` is composite. WP-017 reruns the normal product
  targets of every contributing predecessor and composes their accepted
  slices without modifying predecessor artifacts.
- `TC-ACC-NETWORK-CONTROL-001` is owned by `WP-010`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-ACC-PLATFORM-001` is owned by `WP-014`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-ACC-PLATFORM-002` is owned by `WP-014`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-ACC-PROJECTIONS-001` is owned by `WP-008`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-ACC-WORKSPACE-001` is owned by `WP-005`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-CON-BACKEND-DOCKER-001` is owned by `WP-011`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-CON-KUBERNETES-TARGETS-001` is owned by `WP-012`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-CON-CODEX-001` is owned by `WP-001`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-CON-CONFIGURATION-POLICY-001` is owned by `WP-002`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-CON-ENVIRONMENT-001` is owned by `WP-004`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-CON-HOST-CONTROL-001` is composite. WP-017 reruns the normal product
  targets of every contributing predecessor and composes their accepted
  slices without modifying predecessor artifacts.
- `TC-CON-NETWORK-CONTROL-001` is owned by `WP-010`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-CON-PLATFORM-001` is owned by `WP-002`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-ACC-RADIO-001` is owned by `WP-020`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-ACC-RADIO-002` is owned by `WP-020`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-CON-RADIO-001` is owned by `WP-020`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-CON-RADIO-002` is owned by `WP-020`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-INT-RADIO-001` is owned by `WP-020`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-SEC-RADIO-001` is owned by `WP-020`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-SEC-RADIO-002` is owned by `WP-020`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-SEC-RADIO-003` is owned by `WP-020`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-CON-PROJECTIONS-001` is owned by `WP-008`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-CON-WORKSPACE-001` is owned by `WP-005`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-PERF-PLATFORM-001` has an initial G1 feasibility slice from `WP-001`
  and production/platform slices from their declared owning packages. This
  package accumulates the immutable results, proves every unchanged testcase
  step is covered, and finalizes canonical linkage without modifying a
  predecessor report.
- `TC-PERF-PLATFORM-002` is composite and has no WP-003 result. WP-017 reruns
  the normal product targets of its contributing later packages and composes
  their accepted slices without modifying predecessor artifacts.
- `TC-SEC-PLATFORM-001` is owned by `WP-002`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-SEC-PLATFORM-002` has an initial G1 transport non-disclosure slice from
  `WP-001` and credential lifecycle, projection, platform, and release slices
  from their declared owning packages. This package accumulates the immutable
  results and finalizes canonical linkage without modifying predecessor
  reports.
- `TC-SEC-PLATFORM-003` is owned by `WP-010`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-SEC-PLATFORM-004` is owned by `WP-006`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-SEC-PLATFORM-005` is composite. WP-017 reruns the normal product targets
  of every contributing predecessor and composes their accepted slices without
  modifying predecessor artifacts.
- `TC-SEC-PLATFORM-006` is owned by `WP-005`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-SEC-PLATFORM-007` is owned by `WP-007`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-SEC-PLATFORM-008` is owned by `WP-009`. WP-017 reruns its normal product test target for release qualification without modifying predecessor artifacts.
- `TC-SEC-PLATFORM-009` has an initial pinned-Codex feasibility slice from
  `WP-001` and image, distribution, supply-chain, and release slices from their
  declared owning packages. This package accumulates the immutable results and
  finalizes canonical linkage without modifying predecessor reports.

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

- WP-017 owned implementation, fixtures, package-local automation, package report, owned documentation synchronization, and declared gate contributions for the requirement and interface IDs above.
- Release aggregation and validation for `SPEC-PLATFORM-002-DOCUMENTATION` and
  `IFC-PLATFORM-PUBLIC-CONTENT-001`.

## MODIFIED

- `SPEC-PLATFORM-001-RELEASE`: remove sustained-use quotas and the separate
  aggregate owner verdict; specify the signed artifact/publication pipeline.

- `TC-ACC-PLATFORM-001`: add Homebrew installation, identity and owned-removal
  checks for T009, including complete collaboration payload delivery and the
  existing installation-manifest binding after bottle relocation.
- `TC-SEC-PLATFORM-009`: add the direct native/image notice presence,
  attribution, manifest-binding and missing-input checks for checkpoint H.

- WP-017 and its registry now name the already-required WP-021/G10 release
  dependency and current candidate-only pipeline correction. No product
  requirement or interface shape changes.

- WP-017 is the sole canonical TESTCASE-linkage synchronization owner. It verifies frozen package reports, then finalizes each canonical `automated_by` and evidence link without taking over another package's automation source or report.
- WP-017 adds no parallel package-local TESTCASE automation; it consumes the frozen direct and replay results produced by predecessor packages and writes only its release report plus canonical linkage updates.
- The October 30 amendment authorizes the directly named release SPEC and
  testcase changes. No product runtime interface or ADR change is authorized.

## REMOVED

- Sustained-use quotas, the substantive-project corpus quota, and a separate
  aggregate owner release-acceptance requirement, by October 30 owner direction.

## Owner-directed release completion — 2026-10-30

The owner authorizes completing T009 and confirms both recorded runtime
findings and physical Mac coverage are done. No sustained-use quota, project
corpus quota or separate aggregate owner release acceptance is required. G9
records automatic artifact/pipeline checks only. Use the owner's existing
Apple membership and US individual Azure Artifact Signing identity. Account
setup, credentials and visibility changes remain owner actions. The plan and
TC-SEC-PLATFORM-009 define signed publication and failure/retry verification.

## Codex workspace review for Spacesuit 0.1.0

An explicit selection of `tags/rust-v0.179.0` permits the two reviewed HIGH
matches in the official Codex workspace lock to remain visible as upstream
risk during candidate assembly. This applies only to GHSA-3v94-mw7p-v465
for hickory-proto 0.25.2 and GHSA-5j98-2g5x-46v6 for hickory-resolver 0.25.2,
with the exact reviewed upstream commit, lock and both Linux package hashes.
The workspace covers more than the distributed binaries. This decision does
not establish which code they contain or whether either finding is reachable.

All other selections and findings retain the existing blocking policy.
Scanner failures and missing or invalid reports fail. Product, notice-tool,
image and native artifact checks remain mandatory. An unresolved high or
critical finding in any shipped artifact still blocks release.

## Owner-directed T009 release control

A single manual start on main prepares one signed candidate and an attached
GitHub draft. One approval authorizes the version tag, public prerelease,
Homebrew delivery and final promotion of that candidate. The existing unique
candidate image tags can be visible during preparation. No stable or version
alias is advanced during preparation. This changes release operation only.

The release skill and GitHub button share the same preparation. Determine
the version and draft notes from the selected main and the last stable
release. The initial release uses the workspace version. A subsequent
version change goes through a checked, version-only pull request before
freezing source. No prewritten release announcement or manual version,
tag, draft or tap update is a prerequisite. A read-only preview is available
while publication is on hold. The agent never approves its own release.
