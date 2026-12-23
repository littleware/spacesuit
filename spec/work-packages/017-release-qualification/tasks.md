---
type: feature-tasks
feature_id: '017'
title: Release qualification
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-23'
plan_ref: spec/work-packages/017-release-qualification/plan.md
---

# Tasks: Release qualification

## Task list

### T001 - Confirm entry gate and package contracts
- Depends on: []
- Impacts:
  - Requirements: ["FR-BACKEND-DOCKER-001-REALIZE", "FR-BACKEND-DOCKER-002-ENGINE", "FR-BACKEND-DOCKER-004-PLATFORM", "FR-KUBERNETES-TARGETS-001-PREFLIGHT", "FR-KUBERNETES-TARGETS-002-BOUNDARY", "FR-KUBERNETES-TARGETS-003-POLICY", "FR-KUBERNETES-TARGETS-004-CLEANUP", "FR-CODEX-001-PAIR", "FR-CODEX-002-REMOTE", "FR-CODEX-003-INTERACTIVE", "FR-CODEX-004-HEADLESS", "FR-CODEX-005-TRANSPORT", "FR-CONFIGURATION-POLICY-001-CONFIG", "FR-CONFIGURATION-POLICY-002-PLAN", "FR-CONFIGURATION-POLICY-003-CAPABILITY", "FR-CONFIGURATION-POLICY-004-TARGETS", "FR-CONFIGURATION-POLICY-005-CHANGE", "FR-CONFIGURATION-POLICY-006-AUTHORITY", "FR-ENVIRONMENT-001-IMAGES", "FR-ENVIRONMENT-002-TOOLS", "FR-ENVIRONMENT-003-RUNTIME", "FR-ENVIRONMENT-004-BUILD", "FR-HOST-CONTROL-001-COMMAND", "FR-HOST-CONTROL-002-LIFECYCLE", "FR-HOST-CONTROL-003-OWNERSHIP", "FR-HOST-CONTROL-004-DURABILITY", "FR-HOST-CONTROL-005-CONCURRENCY", "FR-HOST-CONTROL-006-OPERATIONS", "FR-NETWORK-CONTROL-001-PROGRAM", "FR-NETWORK-CONTROL-002-EGRESS", "FR-NETWORK-CONTROL-003-INGRESS", "FR-NETWORK-CONTROL-004-HEALTH", "FR-PLATFORM-001-SCOPE", "FR-PLATFORM-002-PLATFORM", "FR-PLATFORM-003-RELEASE", "FR-PROJECTIONS-001-INPUTS", "FR-PROJECTIONS-002-CONTEXT", "FR-PROJECTIONS-003-KUBECONFIG", "FR-PROJECTIONS-004-SECRETS", "FR-PROJECTIONS-005-REFRESH", "FR-WORKSPACE-001-ACQUIRE", "FR-WORKSPACE-002-REFS", "FR-WORKSPACE-003-DURABILITY", "FR-WORKSPACE-004-BOUNDARY", "HLR-PLATFORM-001", "HLR-PLATFORM-002", "HLR-PLATFORM-003", "HLR-PLATFORM-004", "HLR-PLATFORM-005", "HLR-PLATFORM-006", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-BACKEND-DOCKER-001-PROVIDER", "SPEC-KUBERNETES-TARGETS-001-ACCESS", "SPEC-CODEX-001-SESSION", "SPEC-CONFIGURATION-POLICY-001-PLAN", "SPEC-ENVIRONMENT-001-DEFINITION", "SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-NETWORK-CONTROL-001-ENFORCEMENT", "SPEC-PLATFORM-001-RELEASE", "SPEC-PLATFORM-002-DOCUMENTATION", "SPEC-PROJECTIONS-001-MATERIALIZATION", "SPEC-WORKSPACE-001-MANAGED"]
  - Interfaces: ["IFC-BACKEND-DOCKER-PROVIDER-001", "IFC-KUBERNETES-TARGETS-ACCESS-001", "IFC-CODEX-SESSION-001", "IFC-CONFIGURATION-POLICY-PLAN-001", "IFC-ENVIRONMENT-DEFINITION-001", "IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001", "IFC-PLATFORM-PUBLIC-CONTENT-001", "IFC-PROJECTIONS-MATERIALIZATION-001", "IFC-WORKSPACE-MANAGED-STATE-001"]
  - Tests: ["TC-ACC-BACKEND-DOCKER-001", "TC-ACC-KUBERNETES-TARGETS-001", "TC-ACC-CODEX-001", "TC-ACC-CONFIGURATION-POLICY-001", "TC-ACC-ENVIRONMENT-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-NETWORK-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PLATFORM-002", "TC-ACC-PROJECTIONS-001", "TC-ACC-WORKSPACE-001", "TC-CON-BACKEND-DOCKER-001", "TC-CON-KUBERNETES-TARGETS-001", "TC-CON-CODEX-001", "TC-CON-CONFIGURATION-POLICY-001", "TC-CON-ENVIRONMENT-001", "TC-CON-HOST-CONTROL-001", "TC-CON-NETWORK-CONTROL-001", "TC-CON-PLATFORM-001", "TC-CON-PROJECTIONS-001", "TC-CON-WORKSPACE-001", "TC-PERF-PLATFORM-001", "TC-PERF-PLATFORM-002", "TC-SEC-PLATFORM-001", "TC-SEC-PLATFORM-002", "TC-SEC-PLATFORM-003", "TC-SEC-PLATFORM-004", "TC-SEC-PLATFORM-005", "TC-SEC-PLATFORM-006", "TC-SEC-PLATFORM-007", "TC-SEC-PLATFORM-008", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Verify every hard work-package dependency is implementation-complete and
     G1R/G3/G4/G5/G6/G7/G8 are accepted, including WP-021 implementation.
     Record remaining G2/G8R/G10 cells as pending finalization inputs; the
     owner-selected physical Apple Silicon/OrbStack replay is complete, while
     other Mac cells and signing access remain separate inputs.
     Use the [September 24 checkpoint](../../reports/work-packages/WP-017/status-checkpoint-2026-09-24.md)
     to reconcile historical status before addressing residual items Aâ€“R in
     order. Preserve existing deferrals and exact evidence scopes.
  2. Freeze interface fingerprints, requirement/test IDs, package cells, fixtures, and owned paths.
  3. Record any discovered planning conflict before code changes.
- Definition of done:
  - The package front door, contracts, matrix, and evidence destinations are exact and unblocked.

### T002 - Implement the typed vertical behavior
- Depends on: ["T001"]
- Impacts:
  - Requirements: ["FR-BACKEND-DOCKER-001-REALIZE", "FR-BACKEND-DOCKER-002-ENGINE", "FR-BACKEND-DOCKER-004-PLATFORM", "FR-KUBERNETES-TARGETS-001-PREFLIGHT", "FR-KUBERNETES-TARGETS-002-BOUNDARY", "FR-KUBERNETES-TARGETS-003-POLICY", "FR-KUBERNETES-TARGETS-004-CLEANUP", "FR-CODEX-001-PAIR", "FR-CODEX-002-REMOTE", "FR-CODEX-003-INTERACTIVE", "FR-CODEX-004-HEADLESS", "FR-CODEX-005-TRANSPORT", "FR-CONFIGURATION-POLICY-001-CONFIG", "FR-CONFIGURATION-POLICY-002-PLAN", "FR-CONFIGURATION-POLICY-003-CAPABILITY", "FR-CONFIGURATION-POLICY-004-TARGETS", "FR-CONFIGURATION-POLICY-005-CHANGE", "FR-CONFIGURATION-POLICY-006-AUTHORITY", "FR-ENVIRONMENT-001-IMAGES", "FR-ENVIRONMENT-002-TOOLS", "FR-ENVIRONMENT-003-RUNTIME", "FR-ENVIRONMENT-004-BUILD", "FR-HOST-CONTROL-001-COMMAND", "FR-HOST-CONTROL-002-LIFECYCLE", "FR-HOST-CONTROL-003-OWNERSHIP", "FR-HOST-CONTROL-004-DURABILITY", "FR-HOST-CONTROL-005-CONCURRENCY", "FR-HOST-CONTROL-006-OPERATIONS", "FR-NETWORK-CONTROL-001-PROGRAM", "FR-NETWORK-CONTROL-002-EGRESS", "FR-NETWORK-CONTROL-003-INGRESS", "FR-NETWORK-CONTROL-004-HEALTH", "FR-PLATFORM-001-SCOPE", "FR-PLATFORM-002-PLATFORM", "FR-PLATFORM-003-RELEASE", "FR-PROJECTIONS-001-INPUTS", "FR-PROJECTIONS-002-CONTEXT", "FR-PROJECTIONS-003-KUBECONFIG", "FR-PROJECTIONS-004-SECRETS", "FR-PROJECTIONS-005-REFRESH", "FR-WORKSPACE-001-ACQUIRE", "FR-WORKSPACE-002-REFS", "FR-WORKSPACE-003-DURABILITY", "FR-WORKSPACE-004-BOUNDARY", "HLR-PLATFORM-001", "HLR-PLATFORM-002", "HLR-PLATFORM-003", "HLR-PLATFORM-004", "HLR-PLATFORM-005", "HLR-PLATFORM-006", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-BACKEND-DOCKER-001-PROVIDER", "SPEC-KUBERNETES-TARGETS-001-ACCESS", "SPEC-CODEX-001-SESSION", "SPEC-CONFIGURATION-POLICY-001-PLAN", "SPEC-ENVIRONMENT-001-DEFINITION", "SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-NETWORK-CONTROL-001-ENFORCEMENT", "SPEC-PLATFORM-001-RELEASE", "SPEC-PLATFORM-002-DOCUMENTATION", "SPEC-PROJECTIONS-001-MATERIALIZATION", "SPEC-WORKSPACE-001-MANAGED"]
  - Interfaces: ["IFC-BACKEND-DOCKER-PROVIDER-001", "IFC-KUBERNETES-TARGETS-ACCESS-001", "IFC-CODEX-SESSION-001", "IFC-CONFIGURATION-POLICY-PLAN-001", "IFC-ENVIRONMENT-DEFINITION-001", "IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001", "IFC-PLATFORM-PUBLIC-CONTENT-001", "IFC-PROJECTIONS-MATERIALIZATION-001", "IFC-WORKSPACE-MANAGED-STATE-001"]
  - Tests: ["TC-ACC-BACKEND-DOCKER-001", "TC-ACC-KUBERNETES-TARGETS-001", "TC-ACC-CODEX-001", "TC-ACC-CONFIGURATION-POLICY-001", "TC-ACC-ENVIRONMENT-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-NETWORK-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PLATFORM-002", "TC-ACC-PROJECTIONS-001", "TC-ACC-WORKSPACE-001", "TC-CON-BACKEND-DOCKER-001", "TC-CON-KUBERNETES-TARGETS-001", "TC-CON-CODEX-001", "TC-CON-CONFIGURATION-POLICY-001", "TC-CON-ENVIRONMENT-001", "TC-CON-HOST-CONTROL-001", "TC-CON-NETWORK-CONTROL-001", "TC-CON-PLATFORM-001", "TC-CON-PROJECTIONS-001", "TC-CON-WORKSPACE-001", "TC-PERF-PLATFORM-001", "TC-PERF-PLATFORM-002", "TC-SEC-PLATFORM-001", "TC-SEC-PLATFORM-002", "TC-SEC-PLATFORM-003", "TC-SEC-PLATFORM-004", "TC-SEC-PLATFORM-005", "TC-SEC-PLATFORM-006", "TC-SEC-PLATFORM-007", "TC-SEC-PLATFORM-008", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Create or update only the owned implementation surfaces.
  2. Use the resolved plan and typed interfaces for every module/provider interaction.
  3. Add structured errors, journal/ownership integration, redaction, and bounded observability.
- Definition of done:
  - The package outcome works through typed fakes and local integration fixtures with no silent fallback.

### T003 - Automate contracts negative behavior and failure recovery
- Depends on: ["T002"]
- Impacts:
  - Requirements: ["FR-BACKEND-DOCKER-001-REALIZE", "FR-BACKEND-DOCKER-002-ENGINE", "FR-BACKEND-DOCKER-004-PLATFORM", "FR-KUBERNETES-TARGETS-001-PREFLIGHT", "FR-KUBERNETES-TARGETS-002-BOUNDARY", "FR-KUBERNETES-TARGETS-003-POLICY", "FR-KUBERNETES-TARGETS-004-CLEANUP", "FR-CODEX-001-PAIR", "FR-CODEX-002-REMOTE", "FR-CODEX-003-INTERACTIVE", "FR-CODEX-004-HEADLESS", "FR-CODEX-005-TRANSPORT", "FR-CONFIGURATION-POLICY-001-CONFIG", "FR-CONFIGURATION-POLICY-002-PLAN", "FR-CONFIGURATION-POLICY-003-CAPABILITY", "FR-CONFIGURATION-POLICY-004-TARGETS", "FR-CONFIGURATION-POLICY-005-CHANGE", "FR-CONFIGURATION-POLICY-006-AUTHORITY", "FR-ENVIRONMENT-001-IMAGES", "FR-ENVIRONMENT-002-TOOLS", "FR-ENVIRONMENT-003-RUNTIME", "FR-ENVIRONMENT-004-BUILD", "FR-HOST-CONTROL-001-COMMAND", "FR-HOST-CONTROL-002-LIFECYCLE", "FR-HOST-CONTROL-003-OWNERSHIP", "FR-HOST-CONTROL-004-DURABILITY", "FR-HOST-CONTROL-005-CONCURRENCY", "FR-HOST-CONTROL-006-OPERATIONS", "FR-NETWORK-CONTROL-001-PROGRAM", "FR-NETWORK-CONTROL-002-EGRESS", "FR-NETWORK-CONTROL-003-INGRESS", "FR-NETWORK-CONTROL-004-HEALTH", "FR-PLATFORM-001-SCOPE", "FR-PLATFORM-002-PLATFORM", "FR-PLATFORM-003-RELEASE", "FR-PROJECTIONS-001-INPUTS", "FR-PROJECTIONS-002-CONTEXT", "FR-PROJECTIONS-003-KUBECONFIG", "FR-PROJECTIONS-004-SECRETS", "FR-PROJECTIONS-005-REFRESH", "FR-WORKSPACE-001-ACQUIRE", "FR-WORKSPACE-002-REFS", "FR-WORKSPACE-003-DURABILITY", "FR-WORKSPACE-004-BOUNDARY", "HLR-PLATFORM-001", "HLR-PLATFORM-002", "HLR-PLATFORM-003", "HLR-PLATFORM-004", "HLR-PLATFORM-005", "HLR-PLATFORM-006", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-BACKEND-DOCKER-001-PROVIDER", "SPEC-KUBERNETES-TARGETS-001-ACCESS", "SPEC-CODEX-001-SESSION", "SPEC-CONFIGURATION-POLICY-001-PLAN", "SPEC-ENVIRONMENT-001-DEFINITION", "SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-NETWORK-CONTROL-001-ENFORCEMENT", "SPEC-PLATFORM-001-RELEASE", "SPEC-PLATFORM-002-DOCUMENTATION", "SPEC-PROJECTIONS-001-MATERIALIZATION", "SPEC-WORKSPACE-001-MANAGED"]
  - Interfaces: ["IFC-BACKEND-DOCKER-PROVIDER-001", "IFC-KUBERNETES-TARGETS-ACCESS-001", "IFC-CODEX-SESSION-001", "IFC-CONFIGURATION-POLICY-PLAN-001", "IFC-ENVIRONMENT-DEFINITION-001", "IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001", "IFC-PLATFORM-PUBLIC-CONTENT-001", "IFC-PROJECTIONS-MATERIALIZATION-001", "IFC-WORKSPACE-MANAGED-STATE-001"]
  - Tests: ["TC-ACC-BACKEND-DOCKER-001", "TC-ACC-KUBERNETES-TARGETS-001", "TC-ACC-CODEX-001", "TC-ACC-CONFIGURATION-POLICY-001", "TC-ACC-ENVIRONMENT-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-NETWORK-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PLATFORM-002", "TC-ACC-PROJECTIONS-001", "TC-ACC-WORKSPACE-001", "TC-CON-BACKEND-DOCKER-001", "TC-CON-KUBERNETES-TARGETS-001", "TC-CON-CODEX-001", "TC-CON-CONFIGURATION-POLICY-001", "TC-CON-ENVIRONMENT-001", "TC-CON-HOST-CONTROL-001", "TC-CON-NETWORK-CONTROL-001", "TC-CON-PLATFORM-001", "TC-CON-PROJECTIONS-001", "TC-CON-WORKSPACE-001", "TC-PERF-PLATFORM-001", "TC-PERF-PLATFORM-002", "TC-SEC-PLATFORM-001", "TC-SEC-PLATFORM-002", "TC-SEC-PLATFORM-003", "TC-SEC-PLATFORM-004", "TC-SEC-PLATFORM-005", "TC-SEC-PLATFORM-006", "TC-SEC-PLATFORM-007", "TC-SEC-PLATFORM-008", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Implement only the direct package-local TESTCASE automation obligations and their contract fixtures; leave canonical linkage to WP-017.
  2. Inject failures at mutating boundaries and prove recovery/durability.
  3. Use predecessor package reports only to confirm completed dependencies; do not replay unrelated predecessor test suites.
- Definition of done:
  - All direct package-local automation and eligible read-only replay evidence pass deterministically without parallel TESTCASE ownership.

### T004 - Run package checks and record concise outcomes
- Depends on: ["T003"]
- Impacts:
  - Requirements: ["FR-BACKEND-DOCKER-001-REALIZE", "FR-BACKEND-DOCKER-002-ENGINE", "FR-BACKEND-DOCKER-004-PLATFORM", "FR-KUBERNETES-TARGETS-001-PREFLIGHT", "FR-KUBERNETES-TARGETS-002-BOUNDARY", "FR-KUBERNETES-TARGETS-003-POLICY", "FR-KUBERNETES-TARGETS-004-CLEANUP", "FR-CODEX-001-PAIR", "FR-CODEX-002-REMOTE", "FR-CODEX-003-INTERACTIVE", "FR-CODEX-004-HEADLESS", "FR-CODEX-005-TRANSPORT", "FR-CONFIGURATION-POLICY-001-CONFIG", "FR-CONFIGURATION-POLICY-002-PLAN", "FR-CONFIGURATION-POLICY-003-CAPABILITY", "FR-CONFIGURATION-POLICY-004-TARGETS", "FR-CONFIGURATION-POLICY-005-CHANGE", "FR-CONFIGURATION-POLICY-006-AUTHORITY", "FR-ENVIRONMENT-001-IMAGES", "FR-ENVIRONMENT-002-TOOLS", "FR-ENVIRONMENT-003-RUNTIME", "FR-ENVIRONMENT-004-BUILD", "FR-HOST-CONTROL-001-COMMAND", "FR-HOST-CONTROL-002-LIFECYCLE", "FR-HOST-CONTROL-003-OWNERSHIP", "FR-HOST-CONTROL-004-DURABILITY", "FR-HOST-CONTROL-005-CONCURRENCY", "FR-HOST-CONTROL-006-OPERATIONS", "FR-NETWORK-CONTROL-001-PROGRAM", "FR-NETWORK-CONTROL-002-EGRESS", "FR-NETWORK-CONTROL-003-INGRESS", "FR-NETWORK-CONTROL-004-HEALTH", "FR-PLATFORM-001-SCOPE", "FR-PLATFORM-002-PLATFORM", "FR-PLATFORM-003-RELEASE", "FR-PROJECTIONS-001-INPUTS", "FR-PROJECTIONS-002-CONTEXT", "FR-PROJECTIONS-003-KUBECONFIG", "FR-PROJECTIONS-004-SECRETS", "FR-PROJECTIONS-005-REFRESH", "FR-WORKSPACE-001-ACQUIRE", "FR-WORKSPACE-002-REFS", "FR-WORKSPACE-003-DURABILITY", "FR-WORKSPACE-004-BOUNDARY", "HLR-PLATFORM-001", "HLR-PLATFORM-002", "HLR-PLATFORM-003", "HLR-PLATFORM-004", "HLR-PLATFORM-005", "HLR-PLATFORM-006", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-BACKEND-DOCKER-001-PROVIDER", "SPEC-KUBERNETES-TARGETS-001-ACCESS", "SPEC-CODEX-001-SESSION", "SPEC-CONFIGURATION-POLICY-001-PLAN", "SPEC-ENVIRONMENT-001-DEFINITION", "SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-NETWORK-CONTROL-001-ENFORCEMENT", "SPEC-PLATFORM-001-RELEASE", "SPEC-PLATFORM-002-DOCUMENTATION", "SPEC-PROJECTIONS-001-MATERIALIZATION", "SPEC-WORKSPACE-001-MANAGED"]
  - Interfaces: ["IFC-BACKEND-DOCKER-PROVIDER-001", "IFC-KUBERNETES-TARGETS-ACCESS-001", "IFC-CODEX-SESSION-001", "IFC-CONFIGURATION-POLICY-PLAN-001", "IFC-ENVIRONMENT-DEFINITION-001", "IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001", "IFC-PLATFORM-PUBLIC-CONTENT-001", "IFC-PROJECTIONS-MATERIALIZATION-001", "IFC-WORKSPACE-MANAGED-STATE-001"]
  - Tests: ["TC-ACC-BACKEND-DOCKER-001", "TC-ACC-KUBERNETES-TARGETS-001", "TC-ACC-CODEX-001", "TC-ACC-CONFIGURATION-POLICY-001", "TC-ACC-ENVIRONMENT-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-NETWORK-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PLATFORM-002", "TC-ACC-PROJECTIONS-001", "TC-ACC-WORKSPACE-001", "TC-CON-BACKEND-DOCKER-001", "TC-CON-KUBERNETES-TARGETS-001", "TC-CON-CODEX-001", "TC-CON-CONFIGURATION-POLICY-001", "TC-CON-ENVIRONMENT-001", "TC-CON-HOST-CONTROL-001", "TC-CON-NETWORK-CONTROL-001", "TC-CON-PLATFORM-001", "TC-CON-PROJECTIONS-001", "TC-CON-WORKSPACE-001", "TC-PERF-PLATFORM-001", "TC-PERF-PLATFORM-002", "TC-SEC-PLATFORM-001", "TC-SEC-PLATFORM-002", "TC-SEC-PLATFORM-003", "TC-SEC-PLATFORM-004", "TC-SEC-PLATFORM-005", "TC-SEC-PLATFORM-006", "TC-SEC-PLATFORM-007", "TC-SEC-PLATFORM-008", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Run the independently provable native-Windows and platform-independent
     checks first, then the deferred macOS cells when suitable hosts are
     available; record partial scope without an aggregate release verdict.
  2. Record concise secret-free commands, versions, outcomes, required skips, and failures in the package report.
     The [local Chainguard prequalification report](../../reports/work-packages/WP-017/local-chainguard-2026-09-18.md)
     records the additional Windows runtime checks and owner-deferred registry
     qualification; it is partial evidence, with no G9 verdict.
     Its [merged-main package result](../../reports/work-packages/WP-017/local-chainguard-2026-09-18.md#subsequent-merged-main-windows-package)
     records the installed CLI identity and fresh/repeated installation,
     rollback, upgrade and uninstall checks after PRs #103 through #105.
     Signing and the remaining release cells are still outstanding.
     The [September 25 fixed-artifact result](../../reports/work-packages/WP-017/fixed-artifacts-2026-09-25.md)
     records the updated normal Windows installation, retained active-work
     reconnect, exact-package lifecycle checks, both hosted Mac unsigned
     prechecks and smoke checks against the three audited local image IDs.
     These complete checkpoint I and the available local portion of J;
     final signed cross-platform artifacts and distribution remain open.
  3. Update owned public-content records and shared claim aggregation, then
     validate the final README, page map, examples, assets, and evidence
     bindings without adding a maturity note or legend.
     The [September 25 documentation review](../../reports/work-packages/WP-017/documentation-review-2026-09-25.md)
     records checkpoint K's evidence-page refresh, public-content
     fingerprint and static documentation checks. Final acceptance and
     publication remain open under the ordered ledger's recorded boundaries.
  4. Validate that required results have no skips or quarantines and every
     diagnostic quarantine has a bounded owner, issue, reason, trace set, and
     expiry.
  5. Verify the exact signed artifacts and publication pipeline; no elapsed-use
     quota, project corpus quota or separate aggregate acceptance is required.
  6. Run credential-bearing provider checks only on protected infrastructure
     and prove reports contain metadata rather than prompts, answers,
     attachments, messages, or credentials.
- Definition of done:
  - Every required package cell has reviewable evidence and every public claim
    matches the ratified contract and accepted release evidence.

### T005 - Replay Radio and Mission Control and validate G1R G8R and G10 evidence
- Depends on: ["T004"]
- Impacts:
  - Requirements: ["HLR-PLATFORM-007", "FR-CONFIGURATION-POLICY-007-RADIO", "FR-CODEX-006-CONTROL", "FR-HOST-CONTROL-008-RADIO", "FR-PROJECTIONS-006-RADIO", "FR-RADIO-001-BINDING", "FR-RADIO-002-SLACK-SOCKET", "FR-RADIO-003-AUTHORITY", "FR-RADIO-004-AGENT-DRIVER", "FR-RADIO-005-ATTACHMENTS", "FR-RADIO-006-DELIVERY", "FR-RADIO-007-LIFECYCLE", "FR-RADIO-008-MISSION-CONTROL", "FR-RADIO-009-CONCURRENT-AGENTS", "FR-RADIO-010-CATALOG-CONTROLS", "FR-RADIO-011-NOTIFICATIONS", "NFR-PLATFORM-SEC-003", "NFR-PLATFORM-REL-003", "NFR-PLATFORM-PRIV-002"]
  - Specs: ["SPEC-CODEX-002-CONTROL", "SPEC-RADIO-001-CORE", "SPEC-RADIO-002-SLACK", "SPEC-RADIO-003-MISSION-CONTROL"]
  - Interfaces: ["IFC-RADIO-PROVIDER-001", "IFC-RADIO-AGENT-DRIVER-001"]
  - Tests: ["TC-ACC-CODEX-002", "TC-ACC-RADIO-001", "TC-ACC-RADIO-002", "TC-CON-RADIO-001", "TC-CON-RADIO-002", "TC-INT-RADIO-001", "TC-SEC-RADIO-001", "TC-SEC-RADIO-002", "TC-SEC-RADIO-003", "TC-ACC-RADIO-003", "TC-SEC-RADIO-004"]
- Steps:
  1. Verify immutable WP-019/G1R, WP-020/G8R, and WP-021/G10 reports and the exact accepted official app-server schema/runtime tuple.
  2. Replay the required live Slack, Mission Control/mobile navigation, approvals, attachments, multiple projects, active-work client handoff, native host, interrupted lifecycle recovery, privacy, security, notification, and offline corpus without taking over predecessor automation. Include TC-ACC-RADIO-003 and TC-SEC-RADIO-004; record unrun physical-mobile checks.
  3. Verify setup/privacy/availability claims, no Spacesuit cloud/client, no public maturity note, and zero credential or user-content evidence leaks.
- Definition of done:
  - Every required Radio claim and cell maps to accepted current evidence and the full release replay passes.

### T006 - Validate package and publish gate contribution
- Depends on: ["T005"]
- Impacts:
  - Requirements: ["FR-BACKEND-DOCKER-001-REALIZE", "FR-BACKEND-DOCKER-002-ENGINE", "FR-BACKEND-DOCKER-004-PLATFORM", "FR-KUBERNETES-TARGETS-001-PREFLIGHT", "FR-KUBERNETES-TARGETS-002-BOUNDARY", "FR-KUBERNETES-TARGETS-003-POLICY", "FR-KUBERNETES-TARGETS-004-CLEANUP", "FR-CODEX-001-PAIR", "FR-CODEX-002-REMOTE", "FR-CODEX-003-INTERACTIVE", "FR-CODEX-004-HEADLESS", "FR-CODEX-005-TRANSPORT", "FR-CONFIGURATION-POLICY-001-CONFIG", "FR-CONFIGURATION-POLICY-002-PLAN", "FR-CONFIGURATION-POLICY-003-CAPABILITY", "FR-CONFIGURATION-POLICY-004-TARGETS", "FR-CONFIGURATION-POLICY-005-CHANGE", "FR-CONFIGURATION-POLICY-006-AUTHORITY", "FR-ENVIRONMENT-001-IMAGES", "FR-ENVIRONMENT-002-TOOLS", "FR-ENVIRONMENT-003-RUNTIME", "FR-ENVIRONMENT-004-BUILD", "FR-HOST-CONTROL-001-COMMAND", "FR-HOST-CONTROL-002-LIFECYCLE", "FR-HOST-CONTROL-003-OWNERSHIP", "FR-HOST-CONTROL-004-DURABILITY", "FR-HOST-CONTROL-005-CONCURRENCY", "FR-HOST-CONTROL-006-OPERATIONS", "FR-NETWORK-CONTROL-001-PROGRAM", "FR-NETWORK-CONTROL-002-EGRESS", "FR-NETWORK-CONTROL-003-INGRESS", "FR-NETWORK-CONTROL-004-HEALTH", "FR-PLATFORM-001-SCOPE", "FR-PLATFORM-002-PLATFORM", "FR-PLATFORM-003-RELEASE", "FR-PROJECTIONS-001-INPUTS", "FR-PROJECTIONS-002-CONTEXT", "FR-PROJECTIONS-003-KUBECONFIG", "FR-PROJECTIONS-004-SECRETS", "FR-PROJECTIONS-005-REFRESH", "FR-WORKSPACE-001-ACQUIRE", "FR-WORKSPACE-002-REFS", "FR-WORKSPACE-003-DURABILITY", "FR-WORKSPACE-004-BOUNDARY", "HLR-PLATFORM-001", "HLR-PLATFORM-002", "HLR-PLATFORM-003", "HLR-PLATFORM-004", "HLR-PLATFORM-005", "HLR-PLATFORM-006", "NFR-PLATFORM-OPS-001", "NFR-PLATFORM-OPS-002", "NFR-PLATFORM-OPS-003", "NFR-PLATFORM-PERF-001", "NFR-PLATFORM-PERF-002", "NFR-PLATFORM-PRIV-001", "NFR-PLATFORM-REL-001", "NFR-PLATFORM-REL-002", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-BACKEND-DOCKER-001-PROVIDER", "SPEC-KUBERNETES-TARGETS-001-ACCESS", "SPEC-CODEX-001-SESSION", "SPEC-CONFIGURATION-POLICY-001-PLAN", "SPEC-ENVIRONMENT-001-DEFINITION", "SPEC-HOST-CONTROL-001-OPERATIONS", "SPEC-NETWORK-CONTROL-001-ENFORCEMENT", "SPEC-PLATFORM-001-RELEASE", "SPEC-PLATFORM-002-DOCUMENTATION", "SPEC-PROJECTIONS-001-MATERIALIZATION", "SPEC-WORKSPACE-001-MANAGED"]
  - Interfaces: ["IFC-BACKEND-DOCKER-PROVIDER-001", "IFC-KUBERNETES-TARGETS-ACCESS-001", "IFC-CODEX-SESSION-001", "IFC-CONFIGURATION-POLICY-PLAN-001", "IFC-ENVIRONMENT-DEFINITION-001", "IFC-HOST-CONTROL-OPERATIONS-001", "IFC-NETWORK-CONTROL-ENFORCEMENT-001", "IFC-PLATFORM-PUBLIC-CONTENT-001", "IFC-PROJECTIONS-MATERIALIZATION-001", "IFC-WORKSPACE-MANAGED-STATE-001"]
  - Tests: ["TC-ACC-BACKEND-DOCKER-001", "TC-ACC-KUBERNETES-TARGETS-001", "TC-ACC-CODEX-001", "TC-ACC-CONFIGURATION-POLICY-001", "TC-ACC-ENVIRONMENT-001", "TC-ACC-HOST-CONTROL-001", "TC-ACC-NETWORK-CONTROL-001", "TC-ACC-PLATFORM-001", "TC-ACC-PLATFORM-002", "TC-ACC-PROJECTIONS-001", "TC-ACC-WORKSPACE-001", "TC-CON-BACKEND-DOCKER-001", "TC-CON-KUBERNETES-TARGETS-001", "TC-CON-CODEX-001", "TC-CON-CONFIGURATION-POLICY-001", "TC-CON-ENVIRONMENT-001", "TC-CON-HOST-CONTROL-001", "TC-CON-NETWORK-CONTROL-001", "TC-CON-PLATFORM-001", "TC-CON-PROJECTIONS-001", "TC-CON-WORKSPACE-001", "TC-PERF-PLATFORM-001", "TC-PERF-PLATFORM-002", "TC-SEC-PLATFORM-001", "TC-SEC-PLATFORM-002", "TC-SEC-PLATFORM-003", "TC-SEC-PLATFORM-004", "TC-SEC-PLATFORM-005", "TC-SEC-PLATFORM-006", "TC-SEC-PLATFORM-007", "TC-SEC-PLATFORM-008", "TC-SEC-PLATFORM-009"]
- Steps:
  1. Run all acceptance commands from spec.md.
  2. Generate trace, coverage, interface, risk, quarantine, security,
     performance, public-content, link, license, secret, and repository reports.
  3. Replay `TC-ACC-CODEX-003` from WP-006 and prove the optional `codex` shim
     remains project-local in the release candidate without global PATH or
     upstream-installation mutation.
  4. Freeze the immutable package report and submit only the declared contribution to each gate owner.
- Definition of done:
  - All applicable checks pass and the package report records their outcome. No separate aggregate owner G9 verdict is required.


### T007 - Qualify candidate images and independent Windows packages
- Depends on: ["T001"]
- Impacts:
  - Requirements: ["FR-PLATFORM-003-RELEASE", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-PLATFORM-001-RELEASE"]
  - Interfaces: []
  - Tests: ["TC-SEC-PLATFORM-009"]
- Steps:
  1. Use run-specific candidate tags for every trigger, resolve one Codex release, and select the repository Rust toolchain.
  2. Resolve exact AMD64 and ARM64 manifests for all three images; reject missing, duplicate, or malformed platform identities.
  3. Scan every image/platform pair, including unfixed high/critical findings; preserve visible failures and explicit unsigned-precheck naming.
  4. Validate workflow syntax and boundary behavior, run a real candidate build and scans, and record concise results and remaining release blockers.
  5. Add a Windows-only precheck selection that rejects simultaneous image publication and skips image work and image-release lookup. Make Windows archive creation independent of the image jobs and publication toggle. Verify the actual expanded package through fresh/repeated installation, source identity, uninstall and PATH restoration on the hosted Windows runner; preserve earlier native Windows and rollback evidence without broadening that hosted result.
- Definition of done:
  - Candidate runs cannot publish final release aliases, all six image/platform scans execute on image-including runs with valid inputs, and Windows-only runs produce a verified explicitly unsigned package without registry or image work. Failed image scans remain failed in mixed runs, and no partial result implies release qualification.
- Windows-only execution records for source `cd5b394027017150c1d2d2fb493e62104bbd8c2f`:
  [Windows checks, packaging and installation]([historical workflow run])
  and [conflicting-selection rejection before checkout/build]([historical workflow run]).
  The first run passed Rust checks and archive verification but failed exact
  PATH restoration. WP-015 repaired that installer defect in
  [PR 154](https://github.com/littleware/spacesuit/pull/154). The conflicting
  selection was rejected before checkout, with all build jobs skipped.
  [Repaired run 36211199404]([historical workflow run])
  passed on `95188c9ce30256db451846941431350c96766f27`: 1,029 Rust tests,
  archive verification, fresh/repeated install, CLI identity, uninstall and
  exact PATH restoration. It uploaded the explicitly unsigned ZIP.
  [PR 155](https://github.com/littleware/spacesuit/pull/155) records its digests and
  committed-source validation receipt; these checks do not qualify a release.

### T008 - Complete release dependency inventories and notices
- Depends on: ["T001"]
- Impacts:
  - Requirements: ["FR-PLATFORM-003-RELEASE", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-PLATFORM-001-RELEASE"]
  - Interfaces: []
  - Tests: ["TC-SEC-PLATFORM-009"]
- Steps:
  1. Inventory the locked Rust dependencies and the exact image OS/upstream components; distinguish runtime artifacts from unbundled prerequisites.
  2. Review native dependency licenses and actual notices, including source availability for the unchanged MPL-covered crate; reject attribution placeholders.
  3. Generate native notices with the standard pinned packaging tool, include Rust library attributions, and bind both files into each existing native release manifest.
  4. Verify Windows and both hosted Mac package contents and existing installation/uninstall behavior, missing-notice rejection, package acceptance and trusted specification validation.
  5. Record native evidence and any remaining image notice/source obligations separately; complete those against the final selected image inputs before accepting H.
  6. Reuse the native Rust notice assembly for Spacesuit's own code in the three existing image build stages. Ship each bundled upstream binary with the license and notice files its vendor publishes for that exact release, as the vendor distributes it, and let each image's package database record its OS packages' names, versions, licenses and sources. Images always take the latest official Codex release and current OS packages and are never pinned to reviewed notice inputs. Inspect the actual local image payloads and keep build tools/source caches out of runtime images.
- Definition of done:
  - Each claimed artifact has its dependency inventory and applicable license/notices/source disposition; incomplete image or distribution evidence remains visible and does not accept G9.
- Evidence: [Native package notices and Windows/both hosted Mac checks](../../reports/work-packages/WP-017/result.md#native-dependency-notices--2026-09-24) and [local image notices, original-source byte checks and image smoke](../../reports/work-packages/WP-017/image-notices-2026-09-25.md) pass for their recorded inputs. T008/H is complete for those inputs. Final-cohort verification remains J and public source/attestation delivery remains M; neither is claimed complete by local notice checks.

### T009 - Complete manual release publication and the Homebrew tap
- Depends on: ["T007", "T008"]
- Impacts:
  - Requirements: ["FR-PLATFORM-003-RELEASE", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-PLATFORM-001-RELEASE"]
  - Interfaces: []
  - Tests: ["TC-SEC-PLATFORM-009", "TC-ACC-PLATFORM-001"]
- Steps:
  0. Complete the September 26 owner-authorized private publisher/rehearsal
     defined in the plan: frozen native/image bytes, an already verified tap
     or its existing publisher, private-only destinations, nonpublishing
     preflight, exact retries and an actual non-latest unsigned prerelease.
     Keep public publication and deferred signing separate.
  1. Prepare the manual publication workflow and its preflight against one frozen version/source. The owner deferred signing on September 25 until public release: continue internal unsigned checks and provider-independent preparation without a provider decision or account setup. Before public distribution, record the owner's signing-provider choice and complete that integration and credential setup.
  2. Reuse and verify native signing/notarization, image checks, dependency inventories and provenance for the exact staged artifacts. Keep unsigned qualification available independently.
  3. Publish qualified packages, verification material, release notes and exact image digests; move final aliases only after all required qualification succeeds.
  4. Populate the owner-selected `littleware/homebrew-spacesuit` tap through pull requests and squash merges with a source-built formula and standard Homebrew bottle workflows. Verify fresh/repeated installation, CLI identity, actual configuration validation, notices, completions and removal on Apple Silicon and Intel hosted runners. Manually publish the successful reviewed PR's bottles and verify their actual downloads and installation. Preserve source-build support and independent repository history; keep existing repository visibility unchanged.
     The September 26 direction supersedes the DMG formula delivery below;
     that earlier implementation and its results remain historical evidence.
     Prepare the formula and metadata checks in `release/homebrew/`; use the
     optional Quick macOS Homebrew precheck for the existing native unsigned
     DMGs. Keep this nonpublishing result separate from final signed downloads
     and the actual merged tap update.
     The owner subsequently requested completion of the actual formula:
     retain the passing unsigned packages, publish a private non-latest test
     prerelease, merge the formula through the tap's PR, and verify actual
     downloads and owned installation/removal on both hosted architectures.
     Record that bounded private-delivery result separately from public
     release qualification. Never replace an existing test tag's bytes.
  5. Exercise nonpublishing runs and failure/retry boundaries. Verify that an existing version cannot acquire different artifact bytes and that missing credentials, failed qualification or an unmerged tap PR cannot produce a successful complete-publication result.
- Definition of done:
  - A deliberate manual run can complete and verify release publication and the tap update; dry runs and failed prerequisites leave final release aliases untouched. Account-dependent execution and owner-deferred qualification stay visibly pending until actually completed.
- Current preparation evidence: the unsigned Windows candidate and actual
  install/reinstall/uninstall checks pass in [run 36211199404]([historical workflow run])
  ([PR 155](https://github.com/littleware/spacesuit/pull/155)). Both hosted Mac
  architectures pass native DMG and Homebrew install/reinstall/test/uninstall
  checks in [run 36212537892]([historical workflow run])
  ([PR 156](https://github.com/littleware/spacesuit/pull/156)). These are unsigned,
  nonpublishing results. The final publisher remains open; the signing deferral
  does not mark T009 complete.
- Private delivery evidence: [run 36215957394]([historical workflow run])
  passed on both hosted Mac architectures for source
  `5341907bde774c7f5f91b0763d4e916653b531e3`: each passed 1,131 Rust tests
  (19 existing ignored), native package checks and temporary Homebrew
  install/reinstall/identity/uninstall checks. The exact DMGs, checksums and
  manifests are published in the private, non-latest
  [test prerelease](https://github.com/littleware/spacesuit/releases/tag/homebrew-test-5341907bde77).
  Both downloaded release DMGs match their recorded SHA-256 values.
  [Tap PR 5](https://github.com/littleware/homebrew-spacesuit/pull/5) merged the actual
  formula at `afd04f37f05f43b85291365f07f65a974f22fb4b`; its bytes match the
  reviewed formula. Empty-cache installation through that actual private tap
  remains unproven on both hosted architectures until the runner has the
  separate tap's read-only Contents credential (`HOMEBREW_TAP_TOKEN`).
  This does not claim signing/notarization or public-release qualification.
- Asset-transfer preparation: `python -B release/test_stage.py` passes nine
  focused checks, including interrupted draft upload followed by an identical
  retry, source/content conflicts and read-only behavior. `release/stage.py`
  verified all six assets of `homebrew-test-5341907bde77` against the original
  CI files using the frozen source above: exact tag target, names, sizes,
  SHA-256 metadata and downloaded bytes match; zero assets were uploaded.
  A disposable private draft exercised `--upload-missing` on source
  `3369caac0a3f0789a19a82144f5113d8e466e984`: the incomplete read-only check
  rejected without writes; staging uploaded only the missing fixture and
  preserved the existing asset ID; an identical retry made zero writes;
  changed local bytes were rejected and remote asset IDs/digests remained
  unchanged. The draft stayed unpublished. Its two fixture assets, draft and
  local/remote test tag were removed and absence verified. Deterministic
  tests additionally cover interrupted upload and failed reads.
  This completes the bounded transfer helper only; workflow
  orchestration, trust qualification and final publication remain open.
- The [hosted unsigned native package cohort](../../reports/work-packages/WP-017/fixed-artifacts-2026-09-25.md#hosted-unsigned-native-packages-from-one-source)
  now includes a passing Windows package from the same source as both retained
  Mac DMGs. Windows run `36219412704` passes 1,029 tests plus actual ZIP
  install/reinstall/uninstall and PATH checks. Independent archive/hash and
  extracted CLI identity checks pass; all three package hashes are recorded.
  This does not complete final publication or the private-tap download test.
- The September 26 [dedicated Homebrew delivery](../../reports/work-packages/WP-017/homebrew-bottles-2026-09-26.md)
  completes native source builds and published-bottle download, installation,
  functional tests, reinstall and removal on both Mac architectures. The formula
  and bottle metadata are merged in the independent tap. Windows checks,
  packaging and installation verification also passed locally from the same
  frozen source; equivalent hosted workflows remain available. This supersedes
  the earlier private-tap credential blocker for the selected new tap. Anonymous
  public access and owner-deferred signing remain separate.
- The September 26 [private publication rehearsal](../../reports/work-packages/WP-017/private-publication-2026-09-26.md)
  completes the private orchestration path: frozen native packages, source,
  notes and image archive; private image publication and pull verification;
  successful merged Homebrew evidence; and recovery of a partially uploaded
  draft. Its identical retry preserves the published assets and image digests.
  This supersedes the historical private-publisher blockers above. Public
  publication, signing and remaining owner-deferred acceptance are still open.

## Owner-directed release completion — 2026-10-30

T009 is authorized under the October 30 plan amendment. Record the runtime
findings and physical Mac coverage as owner-completed. Remove sustained-use
quotas and separate aggregate acceptance. Implement signed candidate builds,
public publication and focused failure/retry checks; record live signing and
anonymous-download outcomes only after execution.

The [October 30 pipeline preparation](../../reports/work-packages/WP-017/public-pipeline-2026-10-30.md)
records implementation, local validation and the remaining account-dependent
runs. Homebrew includes the same collaboration payload and verifies the existing
installation binding after bottle relocation. T009 remains open until the
signed candidate, both actual published bottles and final public delivery pass.

### T009 Windows signing preparation - 2026-11-01

The native Windows preflight found that passing `$true` after the pinned
ArtifactSigning module's `FilesFolderRecurse` switch bound an unintended
positional `Files` input. The packager now uses the bare switch. The focused
`tests/platform/windows/signing-command-test.ps1` regression binds the actual
packaging arguments against ArtifactSigning 0.1.20's parameter metadata without
signing; it fails for the former call and passes for the corrected call. The
signed Windows candidate runs this check before packaging. This provides
TC-SEC-PLATFORM-009 preparation evidence; actual signing and installation of
the complete package remain unverified.

### T009 physical Mac release preparation - 2026-11-01

The [physical Mac precheck](../../reports/work-packages/WP-017/mac-precheck-2026-11-01.md)
records Issue #224's two-architecture collaboration payload, source-export
review and native Mac packaging checks. Tap repairs stay in the separate
Homebrew repository. The later owner-authorized private GitHub Release bottle
also passed actual empty-cache installation, tests, reinstall and removal on
the physical ARM64 Mac, without a compiler installed. No GHCR publication or
visibility change was used. Signing credentials, final source destination, the signed
candidate and authorized public delivery remain separate outstanding steps;
this evidence does not close T009 or reopen the accepted WP-026 client checks.

### T009 Intel execution through Rosetta - 2026-11-01

The [Intel Rosetta verification](../../reports/work-packages/WP-017/intel-rosetta-2026-11-01.md)
records the corrected x86_64 Rust suite, native ARM core cross-check, repeated
parallel lock tests, Intel DMG lifecycle and actual private GitHub Release
bottle download/install/test/reinstall/removal at a different prefix without
Rust on PATH. Product lock ownership and tap formula relocation repairs remain
separate PRs. Main's ARM64 bottle is preserved; the Intel recipe stays a draft
validation branch. These are translated execution results, not native Intel
hardware or signed/public release qualification. Existing WP-026 Desktop and
phone evidence remains accepted; T009 remains open.

### T009 single-start release

Exercise the skill preview and workflow together. Cover the initial version,
later bumps, version-only PR validation, generated and agent-edited first
release guides and update summaries, changes during preparation and
recovery of an interrupted run.
Exercise draft uploads, denial without approval, exact dispatch selection,
both native Homebrew checks, interruption and retry. Keep live signed builds,
anonymous downloads and actual promotion distinct from offline workflow tests.
