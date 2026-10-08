---
type: feature-tasks
feature_id: '026'
title: Kubernetes hosting implementation and verification tasks
status: draft
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-08'
plan_ref: spec/work-packages/026-kubernetes-hosting/plan.md
---

# Ordered tasks

Specification work starts no production task. Each implementation stage includes its focused tests and has a separate reviewable result. Material authority, interface, architecture or resource expansion requires owner direction.

### T001 - Deliver and ratify the complete contract
- Depends on: []
- Impacts:
  - Requirements: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002]
- Steps:
  1. Finish the direct contracts, schemas/examples, threat model, diagrams and all executable cases. Complete bounded non-root/default-engine/storage feasibility or report the exact blocker; do not remove required init behavior. Resolve canonical conflicts and the separately reviewed CODEOWNERS integrity refresh, run trusted full validation, and obtain the owner decision on ADR-027/capabilities/G12 entry.
- Definition of done:
  - The current contract is coherent, validated and owner-ratified; required feasibility is proven. A draft report alone does not open production entry.

### T002 - Extract the shared runtime and prove Docker behavior
- Depends on: [T001]
- Impacts:
  - Requirements: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002]
- Steps:
  1. Move the Controller service/executable, admin/preparation types, registration, launch/Fresh, setup/recreation and update orchestration to the shared boundary. Preserve core RuntimeBackend. Switch common CLI calls to the neutral admin API. Establish the common conformance harness with Docker and run its required installed regression journeys. Add no Kubernetes effect implementation in this stage.
- Definition of done:
  - Docker regression and the shared ownership/contract tests pass; this extraction is independently reviewable and mergeable.

### T003 - Install components and the namespace engine
- Depends on: [T002]
- Impacts:
  - Requirements: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002]
- Steps:
  1. Pin/review the Kubernetes client/runtime dependency graph. Implement explicit runtime/namespace identity, typed effects/transports, one deployment renderer, three-namespace RBAC, independent state and static mutual TLS. Install the non-root namespace engine with the exact authority floor; prove namespace binding, fixed exec protocol, current read-back and persistent kernel rules with CNI policy enforcement disabled. Keep new primary boots closed.
- Definition of done:
  - K01-K03 and installation/transport/authority portions of K14-K17/K22 pass; no product Docker backend or privilege fallback is used.

### T004 - Deliver the full default environment and inputs
- Depends on: [T003]
- Impacts:
  - Requirements: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002]
- Steps:
  1. Implement non-root supervised startup and verified read-only runtime/tooling, two independently retained claims, default user namespaces and the qualified private rootless engine. Prove an unedited init project with a real task, sudo package install, Docker build/run/Compose, localhost publication and protected-target denial. Integrate image verification, shared projection/authentication, registered no-checkout access, explicit cluster bindings/manual refresh and retained replacement.
- Definition of done:
  - Default init and K04-K07/K11-K13/K16-K17/K23/K28 provider cases pass with independently verified file/task identity and functional Docker access.

### T005 - Connect the real clients to the same work
- Depends on: [T004]
- Impacts:
  - Requirements: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002]
- Steps:
  1. Add per-command owner selectors and cancellable API/SSH transport. Qualify binary I/O, EOF/status, TTY resize, idle sessions, projected credential rotation and stream cleanup. Use existing Hub routes and session wire v3. Automate real CLI, Desktop, Slack, phone and VS Code actions with client A offline; missing automation is BLOCKED.
- Definition of done:
  - K08-K10/K28-K29 pass through real clients, including useful task continuation; handshakes alone do not count.

### T006 - Complete strong network mode
- Depends on: [T005]
- Impacts:
  - Requirements: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002]
- Steps:
  1. Use the same planner/compiler/inspector and namespace engine for restricted policy. Realize one non-root policy Pod with explicit listener binding. Prove zero-capability/non-root primary admission, end-to-end TLS, declared names/IPs/ports and the full negative origin/bypass corpus with CNI enforcement disabled. Confirm baseline observations cannot authorize a strong claim.
- Definition of done:
  - K33-K34 and strong portions of K15/K17/K31 pass with actual program read-back, positive controls and real useful work.

### T007 - Qualify faults security and operations
- Depends on: [T006]
- Impacts:
  - Requirements: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002]
- Steps:
  1. Inject drift, control/policy/engine/API loss, primary/package restart, lost replies, partitions, quota/storage/image failures and namespace/address races. Prove drop-all, degraded persistence, exact recovery, positive fencing/reattachment, visible interrupted turns without replay, upgrades/rollback, quiesced backup/restore and exact cleanup beside foreign canaries. Exercise the entire same-backend conformance set after recovery.
- Definition of done:
  - K18-K27/K30-K31/K35 and all remaining security/failure assertions pass; no unknown behavior is recorded as success.

### T008 - Run complete acceptance and record G12
- Depends on: [T007]
- Impacts:
  - Requirements: [HLR-PLATFORM-011, FR-BACKEND-KUBERNETES-001-INSTALL, FR-BACKEND-KUBERNETES-002-LIFECYCLE, FR-BACKEND-KUBERNETES-003-INPUTS, FR-BACKEND-KUBERNETES-004-REMOTE, FR-BACKEND-KUBERNETES-005-ISOLATION, FR-BACKEND-KUBERNETES-006-OPERATIONS]
  - Interfaces: [IFC-BACKEND-KUBERNETES-PROVIDER-001]
  - Tests: [TC-CON-BACKEND-KUBERNETES-001, TC-SEC-BACKEND-KUBERNETES-001, TC-INT-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-001, TC-ACC-BACKEND-KUBERNETES-002]
- Steps:
  1. Freeze the candidate revision and first-cell versions. Run all K01-K35 automatically on local k3d, plus required specification and Docker regression checks. Record concise sanitized evidence and remove only task-owned fixture resources. Publish a verdict listing any unproven claim; do not claim additional cells or prior gates.
- Definition of done:
  - Every required case in the frozen cell passes, cleanup is verified, and the owner can assess the complete G12 report; otherwise G12 remains blocked/failed.
