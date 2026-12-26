---
type: feature-tasks
feature_id: '006'
title: Interactive Codex foundation
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-24'
plan_ref: spec/work-packages/006-interactive-codex/plan.md
---

# Tasks: Interactive Codex foundation

### T001 - Freeze the production boundary

- Depends on: []
- Impacts:
  - Requirements: [FR-CODEX-001-PAIR]
  - Tests: [TC-CON-CODEX-001]
- Steps:
  1. Confirm WP-001, WP-002, WP-003, WP-005, and G1.
  2. Freeze the exact upstream app-server source/tag, schema fingerprint,
     supported host cells, required compatibility operations, requirement/test
     slices, protected arguments,
     owned paths, and stable errors.
  3. Confirm from pinned source that Remote `-C` is server-side and compatible
     traffic is pass-through; keep translation conditional and schema-qualified.
  4. Freeze the generated Dev Containers adapter contract and the identity fields
     by which VS Code and native `launch` find the exact same primary container.
- Definition of done:
  - no implementation step depends on projections, network policy,
    Desktop production support, Radio, or release qualification.

### T002 - Implement runtime, client, and session contracts

- Depends on: [T001]
- Impacts:
  - Requirements: [FR-CODEX-001-PAIR]
  - Tests: [TC-CON-CODEX-001]
- Steps:
  1. Bind and validate the frozen Codex interface fingerprint.
  2. Implement strict Rust image-metadata, observed-client, compatibility,
     process, transport, session, argument, and error values for the WP-006
     subset.
  3. Implement image-owned Linux verification plus local installed-client
     discovery and behavior-based compatibility. Do not add release lookup or a
     native-client download/cache path.
- Definition of done:
  - the focused `TC-CON-CODEX-001` and artifact-integrity slices pass.

### T003 - Implement one interactive runtime path

- Depends on: [T002]
- Impacts:
  - Requirements: [FR-CODEX-001-PAIR]
  - Tests: [TC-CON-CODEX-001]
- Steps:
  1. Extend the Docker provider with only verified image inspection, owned
     app-server start/inspect/stop, and interactive stdio attachment.
  2. Run one official app-server on a controller-owned Unix socket.
  3. Bridge an authenticated ephemeral host-loopback WebSocket to the official
     in-container socket connector, then launch the official native Remote TUI
     with protected fields and literal argument passthrough.
  4. Add the conditional path-metadata hook only if the real Windows/Linux check
     proves it necessary; otherwise retain pass-through behavior.
  5. Make the generated Dev Containers descriptor call `spacesuit launch` and
     verify the real Dev Containers entry/reopen path attaches to that exact
     primary container rather than creating another environment.
- Definition of done:
  - one server is inspectable and an authenticated client can
    initialize, disconnect, and reconnect without a host fallback.

### T004 - Verify, merge, and report

- Depends on: [T003]
- Impacts:
  - Requirements: [FR-CODEX-001-PAIR]
  - Tests: [TC-CON-CODEX-001]
- Steps:
  1. Run format, Clippy, all Rust tests, focused specification validation, and
     repository/secret/content checks.
  2. Run one disposable native Windows Docker Desktop smoke with the frozen image
     runtime, installed native client, and VS Code Dev Containers workflow; reopen twice, prove exact
     environment identity/state reuse, record bounded phase timings, and verify
     exact owned cleanup.
  3. Squash-merge one WP-006 PR, run one post-merge quick Mac Cargo workflow on
     Apple Silicon and Intel under the aggregate cap, and write one concise
     package result.
- Definition of done:
  - every bounded check passes and all deferred capability remains
    explicitly unclaimed.

### T005 - Correct native discovery and interactive startup

- Depends on: [T004]
- Impacts:
  - Requirements: [FR-CODEX-001-PAIR]
  - Tests: [TC-CON-CODEX-001]
- Steps:
  1. Reproduce the owner's installed-client lookup and native Remote startup
     failures against the current image-owned app-server.
  2. Correct proven defects within the native-client discovery and existing
     Remote transport; preserve installed-client selection and required behavior.
  3. Use the installed CLI to inspect enabled host MCP names and omit their
     startup expectations only in the Remote invocation. Prove the override does
     not reach the environment configuration and its MCP tools remain connected.
  4. Verify absent, unusable, timed-out, and valid version observations, then
     exercise the actual native TUI through startup and reconnect. A version or
     initialization-only result does not pass the interactive slice.
  5. Run package acceptance commands and trusted validation; remove temporary
     instrumentation and task-owned probes; record any unresolved upstream failure
     or unreproduced original symptom explicitly in the existing package result.
- Definition of done:
  - every claimed behavior has direct evidence, the one additional
    bounded CLI inspection is reaped, and no fallback, disabled environment MCP
    capability, new dependency, service, store, or raw-frame log is introduced.

Completed 2026-09-09 through PR 83. Native startup, one diagnostic model
  exchange, packaged same-thread resume, connected MCP tools, strict Cargo
  checks, committed-source trusted validation, and native installation passed.
  The initial one-time lookup failure remains unreproduced. See the existing
  WP-006 result for exact evidence and cleanup boundaries.

### T006 - Restore retained-container runtime inspection

- Depends on: [T005]
- Impacts:
  - Requirements: [FR-CODEX-001-PAIR]
  - Tests: [TC-CON-CODEX-001]
- Steps:
  1. Remove both whole-container file-change scans from runtime inspection.
  2. Cover image and newer managed packages plus inconsistent version metadata
     in the existing provider tests under `TC-CON-CODEX-001`.
  3. Run package validation, rebuild Windows, and prove reconnect to the same
     retained container with its developed workspace intact.
  4. Record exact outcomes in the existing WP-006 result; no temporary project,
     replacement container or bulk filesystem evidence is needed.
- Definition of done:
  - retained-container reconnect and the direct runtime tests pass without replacing the workspace.

### T007 - Restore managed Remote resume

- Depends on: [T006]
- Impacts:
  - Requirements: [FR-CODEX-003-INTERACTIVE]
  - Tests: [TC-CON-CODEX-001]
- Steps:
  1. Remove the injected native permission override for all managed Remote entry paths.
  2. Exercise official new, explicit resume, interactive `/resume`, and fork;
     retain saved permissions and observe active work finish once and a follow-up result.
  3. Run package acceptance and trusted specification validation, record concise
     exact-version evidence, and remove only the task's disposable resources.
- Definition of done:
  - the managed native path preserves official task behavior without an injected
    permission policy, replacement compute, or app-server restart; physical Mac
    replay remains explicitly unclaimed until performed there.

### T008 - Restore current official updates and failed-update recovery

- Depends on: [T007]
- Impacts:
  - Requirements: [FR-CODEX-001-PAIR]
  - Tests: [TC-CON-CODEX-001]
- Steps:
  1. Accept the same complete verified package layouts and executable modes as the maintained image.
  2. Classify proven pre-publication rejection without leaving an uncertain active-runtime mutation.
  3. Discover the exact owned app-server before configuration stop and reconcile only an interrupted update whose full intent and unchanged active runtime are proven.
  4. Run focused negative tests, the current official-package update and retained-runtime retry/cleanup, package Cargo checks and trusted specification validation.
  5. Correct the checkpoint-G false-quiescence reproduction under dropped
     capabilities. Prove live and late-starting Codex processes defer before
     publication, zombies do not block, failed observations are not absence,
     and the ordinary update succeeds once Codex stops.
- Definition of done:
  - the verified current package updates without rebuilding compute; rejection retains the valid package and ordinary lifecycle operations remain usable.
  - exact ownership checks remain enforced and unrelated uncertain operations remain unresolved.

The dropped-capability process guard and ordinary busy-result handling are
verified in [PR 143](https://github.com/spacesuitdev/spacesuit/pull/143). The
[live-process updater result](../../reports/work-packages/WP-006/result.md#live-process-updater-protection-2026-09-24)
records initial/late deferral, stopped retry, retained-container update to
0.157.0, a successful shell-tool result and exact cleanup. Final review
validation is recorded with the PR.
