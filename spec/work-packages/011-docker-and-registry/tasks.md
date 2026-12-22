---
type: feature-tasks
feature_id: '011'
title: Docker authority private engine and cleanup
status: active
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-14'
plan_ref: spec/work-packages/011-docker-and-registry/plan.md
---

# Tasks: Docker authority private engine and cleanup

### T001 - Exact runtime and engine authority

- Depends on: []
- Impacts:
  - Requirements: ["FR-BACKEND-DOCKER-001-REALIZE", "FR-BACKEND-DOCKER-002-ENGINE", "FR-BACKEND-DOCKER-004-PLATFORM"]
  - Specs: ["SPEC-BACKEND-DOCKER-001-PROVIDER"]
  - Interfaces: ["IFC-BACKEND-DOCKER-PROVIDER-001"]
  - Tests: ["TC-ACC-BACKEND-DOCKER-001", "TC-CON-BACKEND-DOCKER-001"]
- Steps:
  1. Bind one selected Docker target and discovered daemon/storage facts.
  2. Realize host deny/raw and private deny/allow as independent decisions.
  3. Prove raw is reported as expanded authority and deny exposes no host endpoint.
- Definition of done:
  - Runtime identity and host/private authority are realized and reported exactly.

### T002 - Runtime security and private engine

- Depends on: ["T001"]
- Impacts:
  - Requirements: ["FR-BACKEND-DOCKER-001-REALIZE", "FR-BACKEND-DOCKER-002-ENGINE", "FR-BACKEND-DOCKER-004-PLATFORM"]
  - Specs: ["SPEC-BACKEND-DOCKER-001-PROVIDER"]
  - Interfaces: ["IFC-BACKEND-DOCKER-PROVIDER-001"]
  - Tests: ["TC-ACC-BACKEND-DOCKER-001", "TC-CON-BACKEND-DOCKER-001"]
- Steps:
  1. Realize and inspect the supported closed runtime-security values exactly.
  2. Run the environment-private rootless engine with owned state/socket volumes.
  3. Under a restricted host-deny plan, start that engine only after network
     enforcement and stop it with the primary on admission-health loss.
  4. Realize and inspect exact Windows Docker Desktop NVIDIA GPU grants.
  5. Reject mediated host access, unsupported GPU vendors/runtimes/platforms, and
     unsupported runtime widening before project mutation.
- Definition of done:
  - Supported runtime security, private-engine lifecycle and GPU decisions pass their direct checks.

### T003 - Ordered ownership cleanup

- Depends on: ["T002"]
- Impacts:
  - Requirements: ["FR-BACKEND-DOCKER-001-REALIZE", "FR-BACKEND-DOCKER-002-ENGINE", "FR-BACKEND-DOCKER-004-PLATFORM"]
  - Specs: ["SPEC-BACKEND-DOCKER-001-PROVIDER"]
  - Interfaces: ["IFC-BACKEND-DOCKER-PROVIDER-001"]
  - Tests: ["TC-ACC-BACKEND-DOCKER-001", "TC-CON-BACKEND-DOCKER-001"]
- Steps:
  1. Add the destructive authorization and closed cleanup scopes.
  2. Preflight the full recorded resource set and stopped lifecycle.
  3. Re-prove ownership and remove at most six resources in fixed dependency
     order without force; stop on uncertainty and return an exact receipt.
  4. Test scope widening, ownership mismatch, command order, and receipt order.
- Definition of done:
  - Cleanup rejects crossed ownership and removes only the authorized exact resources.

### T004 - Validate and close

- Depends on: ["T003"]
- Impacts:
  - Requirements: ["FR-BACKEND-DOCKER-001-REALIZE", "FR-BACKEND-DOCKER-002-ENGINE", "FR-BACKEND-DOCKER-004-PLATFORM"]
  - Specs: ["SPEC-BACKEND-DOCKER-001-PROVIDER"]
  - Interfaces: ["IFC-BACKEND-DOCKER-PROVIDER-001"]
  - Tests: ["TC-ACC-BACKEND-DOCKER-001", "TC-CON-BACKEND-DOCKER-001"]
- Steps:
  1. Run the focused live Windows Docker Desktop lifecycle/cleanup check and
     verify zero owned containers, volumes, and networks remain.
  2. Run a hardware-positive NVIDIA GPU check when the reference host has an
     adapter; otherwise record the visible Docker start failure and verify exact
     zero-residue cleanup without claiming hardware execution.
  3. Replay applicable G5 denials from a privileged host-network child of the
     private engine and verify joint health-loss shutdown.
  4. Run formatting, full workspace Clippy, and full workspace tests.
  5. Synchronize the Docker guide and record one concise secret-free WP-011/G6
     result for owner review.
- Definition of done:
  - The accepted G6 result records the bounded checks and remaining hardware limitations.

### T005 - Enable the qualified Codex Workspace sandbox

- Depends on: ["T004"]
- Impacts:
  - Requirements: ["FR-BACKEND-DOCKER-001-REALIZE", "NFR-PLATFORM-SEC-001", "NFR-PLATFORM-SEC-002"]
  - Specs: ["SPEC-BACKEND-DOCKER-001-PROVIDER", "SPEC-CONFIGURATION-POLICY-001-PLAN"]
  - Interfaces: ["IFC-BACKEND-DOCKER-PROVIDER-001"]
  - Tests: ["TC-ACC-BACKEND-DOCKER-001", "TC-CON-BACKEND-DOCKER-001"]
- Steps:
  1. Validate the bounded owner-approved five-call policy amendment against accepted dependencies and G5 before implementation.
  2. Embed the attributed profile, use the existing profile-digest field, and wire temporary-file creation, Docker/Compose arguments and exact observation into the existing provider.
  3. Select the qualified default for new/rebuilt development containers while preserving unchanged retained Docker-default containers and existing helper/engine policies.
  4. Prove real Workspace write/deny behavior, exact policy rejection, retained reuse and default-deny networking using owned disposable resources.
  5. Run formatting, strict Clippy, the workspace suite and trusted validation; record concise results, merge the focused PR and consolidate the native Windows build. Physical Mac replay remains separate.
- Definition of done:
  - Codex Workspace mode works with the approved bounded policy, preserves outer security controls, and does not break ordinary retained-container reconnects.

### T006 - Preserve the selected Docker engine over SSH

- Depends on: ["T001"]
- Impacts:
  - Requirements: ["FR-BACKEND-DOCKER-002-ENGINE"]
  - Specs: ["SPEC-BACKEND-DOCKER-001-PROVIDER"]
  - Interfaces: ["IFC-BACKEND-DOCKER-PROVIDER-001"]
  - Tests: ["TC-ACC-BACKEND-DOCKER-001"]
- Steps:
  1. Validate the bounded amendment and apply the existing engine selection to SSH.
  2. Cover the four host/private combinations and verify plain Docker commands
     through authenticated SSH on a retained host-raw environment.
  3. Run formatting, strict Clippy, workspace tests and trusted validation.
- Definition of done:
  - The selected Docker daemon answers plain CLI commands through SSH.
