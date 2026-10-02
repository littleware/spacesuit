---
type: feature-tasks
feature_id: '025'
title: Controller-owned periodic Codex updates
status: draft
owners: ['@emyhrer']
created: '2026-10-01'
updated: '2026-10-02'
plan_ref: spec/work-packages/025-periodic-codex-updates/plan.md
---

# Dependency-ordered tasks

### T001 - Resolve the boundary and reconcile the contract

- Depends on: []
- Impacts:
  - Requirements: [FR-CODEX-001-PAIR, FR-ENVIRONMENT-001-IMAGES, FR-CONFIGURATION-POLICY-001-CONFIG]
  - Specs: [SPEC-CODEX-001-SESSION, SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH]
  - Interfaces: [IFC-CODEX-SESSION-001, IFC-BACKEND-DOCKER-PROVIDER-001]
  - Tests: [TC-CON-CODEX-001]
- Steps:
  1. Record the selected configurable live policy and reconcile fixed-image and
     managed-package identities in the directly affected canonical artifacts.
  2. Record the tested direct-command race and the owner's 2026-10-02 approval
     of best-effort idle updates; retain live recovery as T003 acceptance.
  3. Record the owner's approved existing-engine builder authority, then author
     its closed contract and direct architecture, security and test amendments.
  4. Run full trusted `./bin/spec-tools validate` in this checkout before Rust edits.
- Definition of done:
  - The contract is coherent, independent preparation/builder entry is explicit,
    and full validation passes without accepting WP-024 or other gates.
- Status: complete. Canonical amendments at
  5e90d06019a530c198f03b95ab44d7512b88903b passed all full-suite gates and 336
  tooling tests before preparation and builder implementation. Preparation,
  configuration and optional builder implementation are eligible. The new
  idle/recovery amendment was validated at f4238ba with local canonical amendments
  on 2026-10-02: all 336 tooling tests and all directly affected gates pass after
  the front-door delta correction. Full validation retains the same inherited
  WP-024 plan placeholders at lines 123–124; it is not reported as passing. The
  owner-approved bounded idle amendment is eligible for implementation without
  accepting or modifying those unrelated gates. Final trusted validation at
  1b0aa44660d5d061106e2c019c2fb229dee8e9c4 against the merged-main base passes
  all 336 tooling tests and all 17 gates; the exact command is in plan.md.

### T002 - Implement background preparation and image reuse

- Depends on: [T001]
- Impacts:
  - Requirements: [FR-CODEX-001-PAIR, FR-ENVIRONMENT-001-IMAGES, FR-CONFIGURATION-POLICY-001-CONFIG]
  - Specs: [SPEC-CODEX-001-SESSION, SPEC-CONFIGURATION-POLICY-001-PLAN]
  - Tests: [TC-CON-CODEX-001]
- Steps:
  1. Extend the Controller/shared updater and existing storage for runtime updates.
  2. Implement the optional one-shot builder through its closed input/result
     contract. Test it without a Controller, Hub, project runtime or account.
  3. Preserve explicit false, remove connection-time discovery, implement bounded
     cadence, verification, shared cache and immutable image variants.
  4. Test that a missing, disabled or failed builder cannot block ordinary launch
     or conversations and does not alter independent runtime-update policy.
- Definition of done:
  - Running work remains usable and fresh environments reuse the verified image
    without reinstalling the same Codex package; pins and dependencies survive.

- Status: complete for the qualified Docker Desktop path. Adjacent tests,
  standalone builder and actual Controller-driven multi-environment image reuse
  pass. Ordinary launches succeed both without the builder and while it works;
  the next environment reuses the completed image without reinstalling Codex.
  Exact qualification and platform limits are recorded in plan.md.

### T003 - Integrate serialized activation and recovery

- Depends on: [T002]
- Impacts:
  - Requirements: [FR-CODEX-001-PAIR, FR-HOST-CONTROL-010-RUNTIME-LAUNCH]
  - Specs: [SPEC-CODEX-001-SESSION, SPEC-HOST-CONTROL-010-RUNTIME-LAUNCH]
  - Tests: [TC-CON-CODEX-001, TC-ACC-HOST-CONTROL-002]
- Steps:
  1. Reuse lifecycle admission, durable intent and exact provider checks. Require
     the configured observed-idle interval and a fresh check; use a non-escalating
     shutdown and test the accepted independent-client interruption race.
  2. Implement configurable activation, manual preparation/status, service/route
     recovery, retained packages, bounded cleanup and actionable failures.
  3. Test new-work races, pending interactions and interrupted activation.
- Definition of done:
  - Asynchronous transfer/extraction leaves only prepared-package publication and
    service recovery in the swap. Races preserve owned state without forced swaps,
    uncertain effect replay, unrelated cleanup or unbounded retries. The owner
    receives the completed-update notice without a model turn.

- Status: implemented. Tests cover the idle interval and its resets, final
  activity recheck, policy changes, interrupted drain/publication/readiness and
  one process-generation transition. The real staged-swap probe prepares during
  active work, resumes the same durable thread on the new version, continues its
  file-producing task and confirms the visible notice in events/history without
  inference. Subsequent real model/approval and actual Hub SSH continuation
  pass. A visibly interrupted independent command was recovered by a real model
  after a prompt to inspect partial state, without replaying completed work.
  Phone/GUI and unattended automatic recovery remain unclaimed; see plan.md.

### T004 - Validate and open the implementation draft

- Depends on: [T003]
- Impacts:
  - Requirements: [FR-CODEX-001-PAIR, FR-ENVIRONMENT-001-IMAGES]
  - Specs: [SPEC-CODEX-001-SESSION]
  - Tests: [TC-CON-CODEX-001, TC-ACC-HOST-CONTROL-002]
- Steps:
  1. Run the plan's targeted/workspace tests and all five issue journeys, including
     builder independence, image policies, live races and actual continuation.
  2. Record exact commands, concise results, cleanup and every unverified claim;
     an idle sample or process restart is not task-continuation evidence.
  3. Review the complete delta and update draft #168 against main after #166
     merged, preserving its final evidence without importing unrelated work.
- Definition of done:
  - The draft distinguishes implementation, passing evidence, failed checks and
    remaining manual qualification without claiming an unfinished journey passed.

- Status: draft implementation and evidence are ready for review. All 1,055
  workspace tests pass (21 existing ignored), as do formatting, strict Clippy,
  the Linux build, all 336 tooling tests and all 17 specification gates. The real
  standalone builder canary and staged same-thread swap/notice probe pass.
  Subsequent real account/approval, Hub continuation, interrupted-command
  recovery and Controller-driven image-reuse checks pass as recorded in plan.md.
  Phone/GUI and physical Mac checks remain unperformed. Final checks for the
  native-admission status correction are recorded below when complete.
  Review and merge remain outstanding; the issue is not closed.
