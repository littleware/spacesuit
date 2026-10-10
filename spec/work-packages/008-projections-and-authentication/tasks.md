---
type: feature-tasks
feature_id: 008
title: Projection and authentication materialization
status: approved
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-09'
plan_ref: spec/work-packages/008-projections-and-authentication/plan.md
---

# Tasks: Projection and authentication materialization

### T001 - Freeze the project projection boundary

- Depends on: []
- Impacts:
  - Requirements: [FR-PROJECTIONS-001-INPUTS, FR-PROJECTIONS-002-CONTEXT, FR-PROJECTIONS-004-SECRETS]
  - Tests: [TC-CON-PROJECTIONS-001, TC-ACC-PROJECTIONS-001]
- Steps:
  1. Confirm WP-002, WP-005, WP-006, WP-007, and G1.
  2. Freeze every v1 project source/target pairing, target claim, mount access,
     Codex/Git/SSH/GitHub auth and identity source, configuration default,
     instruction/skill composition rule, size bound, and owned file.
- Definition of done:
  - no step requires network admission, Kubernetes, Radio, lifecycle
    scheduling, a credential-provider adapter, or an evidence framework.

### T002 - Implement source and contract values

- Depends on: [T001]
- Impacts:
  - Requirements: [FR-PROJECTIONS-001-INPUTS, FR-PROJECTIONS-002-CONTEXT, FR-PROJECTIONS-004-SECRETS]
  - Tests: [TC-CON-PROJECTIONS-001, TC-ACC-PROJECTIONS-001]
- Steps:
  1. Implement strict IDs, kinds, handles, decisions, receipts, accepted-plan
     binding, stable explicit-source reads, and zeroizing secret buffers.
  2. Add focused unit/contract tests beside the Rust implementation.
- Definition of done:
  - disabled or invalid intent causes zero source/provider access and
    errors contain no source path, argv, content, or secret-derived value.

### T003 - Publish through the existing Docker boundary

- Depends on: [T002]
- Impacts:
  - Requirements: [FR-PROJECTIONS-001-INPUTS, FR-PROJECTIONS-002-CONTEXT, FR-PROJECTIONS-004-SECRETS]
  - Tests: [TC-CON-PROJECTIONS-001, TC-ACC-PROJECTIONS-001]
- Steps:
  1. Add one exact-ownership Docker publication primitive with piped stdin,
     restrictive mode, transient integrity comparison, atomic rename, and
     staging-only cleanup.
  2. Use it for copied/generated/environment inputs, exact RO/RW mounts,
     Codex/Git/SSH/GitHub auth and identity, Codex configuration, project
     instructions, and skills; add no shell, daemon, sidecar, or store.
  3. Complete real authenticated HTTPS/SSH workspace acquisition using only the
     selected host-scoped credentials, key/agent, and required known-host state;
     prove configured submodule/LFS behavior and fail closed without those inputs.
  4. Materialize the ordered `spacesuit_context.injection.files` list. Give each
     source an independently random suffixed name, verify the candidate against
     the complete workspace namespace and Git index, and reserve it atomically.
     Compose one exact `@generated-name` line per source in configured order at
     the beginning of the effective root `AGENTS.md`, preserving authored content.
     Keep generated files and the effective `AGENTS.md` invisible to normal Git
     operations, make reconnect/reset repair idempotent, and remove only
     ownership-proven material while restoring prior Git-index treatment.
  5. Render optional `codex.commitAttribution` separately from user Codex TOML,
     then reconcile the fixed managed requirements path as root before Codex
     starts. Use the image-owned fixed helper, preserve unrelated hooks, reject
     unowned or drifted targets, and clean only unchanged owned state when the
     setting is removed.
- Definition of done:
  - failure preserves the prior target and success returns only an
    opaque handle/source version/receipt.

### T004 - Verify, merge, and report

- Depends on: [T003]
- Impacts:
  - Requirements: [FR-PROJECTIONS-001-INPUTS, FR-PROJECTIONS-002-CONTEXT, FR-PROJECTIONS-004-SECRETS]
  - Tests: [TC-CON-PROJECTIONS-001, TC-ACC-PROJECTIONS-001]
- Steps:
  1. Run format, Clippy, all Rust tests, focused specification tooling validation, and bounded
     repository/secret/content checks.
  2. Run one disposable native-Windows Docker smoke that observes every declared
     projection effect, both mount access modes, atomic refresh, and exact cleanup.
  3. Squash-merge one WP-008 PR, run one quick two-cell Mac Cargo workflow within
     the shared budget, and write one concise package result.
- Definition of done:
  - every required v1 project projection works and only the explicit
    Kubernetes/Radio variants remain unclaimed.

### T005 - Propagate personal Codex instructions (issue 185)

- Depends on: [T004]
- Impacts:
  - Requirements: [FR-PROJECTIONS-002-CONTEXT]
  - Tests: [TC-ACC-PROJECTIONS-003]
- Steps:
  1. Reconcile FR-PROJECTIONS-002-CONTEXT, SPEC-PROJECTIONS-001-MATERIALIZATION,
     IFC-CONFIGURATION-POLICY-PLAN-001, and TC-ACC-PROJECTIONS-003; run full
     specification validation before implementation.
  2. Add the default-enabled boolean, exact copy claims, native source capture,
     and owned-target reconciliation through the existing projection pipeline.
  3. Verify default, opt-out, source/target boundaries, private transport,
     refresh/removal, and real upstream instruction discovery/precedence using
     TC-ACC-PROJECTIONS-003. Run format, Clippy, all Rust tests, and full specification tooling
     validation; update the guide and configuration reference.
- Definition of done:
  - the focused acceptance passes and one reviewable PR links issue
    185 with a concise result and any remaining limitations. Merge is not part
    of this request.
