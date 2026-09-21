---
type: feature-tasks
feature_id: '006'
title: Interactive Codex foundation
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-21'
plan_ref: spec/work-packages/006-interactive-codex/plan.md
---

# Tasks: Interactive Codex foundation

## T006 - Restore retained-container runtime inspection

- Depends on: [T005]
- Remove both whole-container file-change scans from runtime inspection.
- Cover image and newer managed packages plus inconsistent version metadata
  in the existing provider tests under `TC-CON-CODEX-001`.
- Run package validation, rebuild Windows, and prove reconnect to the same
  retained container with its developed workspace intact.
- Record exact outcomes in the existing WP-006 result; no temporary project,
  replacement container or bulk filesystem evidence is needed.

## T001 - Freeze the production boundary

- Depends on: []
- Confirm WP-001, WP-002, WP-003, WP-005, and G1.
- Freeze the exact upstream app-server source/tag, schema fingerprint,
  supported host cells, required compatibility operations, requirement/test
  slices, protected arguments,
  owned paths, and stable errors.
- Confirm from pinned source that Remote `-C` is server-side and compatible
  traffic is pass-through; keep translation conditional and schema-qualified.
- Freeze the generated Dev Containers adapter contract and the identity fields
  by which VS Code and native `launch` find the exact same primary container.
- Done when no implementation step depends on projections, network policy,
  Desktop production support, Radio, or release qualification.

## T002 - Implement runtime, client, and session contracts

- Depends on: [T001]
- Bind and validate the frozen Codex interface fingerprint.
- Implement strict Rust image-metadata, observed-client, compatibility,
  process, transport, session, argument, and error values for the WP-006
  subset.
- Implement image-owned Linux verification plus local installed-client
  discovery and behavior-based compatibility. Do not add release lookup or a
  native-client download/cache path.
- Done when the focused `TC-CON-CODEX-001` and artifact-integrity slices pass.

## T003 - Implement one interactive runtime path

- Depends on: [T002]
- Extend the Docker provider with only verified image inspection, owned
  app-server start/inspect/stop, and interactive stdio attachment.
- Run one official app-server on a controller-owned Unix socket.
- Bridge an authenticated ephemeral host-loopback WebSocket to the official
  in-container socket connector, then launch the official native Remote TUI
  with protected fields and literal argument passthrough.
- Add the conditional path-metadata hook only if the real Windows/Linux check
  proves it necessary; otherwise retain pass-through behavior.
- Make the generated Dev Containers descriptor call `spacesuit launch` and
  verify the real Dev Containers entry/reopen path attaches to that exact
  primary container rather than creating another environment.
- Done when one server is inspectable and an authenticated client can
  initialize, disconnect, and reconnect without a host fallback.

## T004 - Verify, merge, and report

- Depends on: [T003]
- Run format, Clippy, all Rust tests, focused specification validation, and
  repository/secret/content checks.
- Run one disposable native Windows Docker Desktop smoke with the frozen image
  runtime, installed native client, and VS Code Dev Containers workflow; reopen twice, prove exact
  environment identity/state reuse, record bounded phase timings, and verify
  exact owned cleanup.
- Squash-merge one WP-006 PR, run one post-merge quick Mac Cargo workflow on
  Apple Silicon and Intel under the aggregate cap, and write one concise
  package result.
- Done when every bounded check passes and all deferred capability remains
  explicitly unclaimed.

## T005 - Correct native discovery and interactive startup

- Depends on: [T004]
- Reproduce the owner's installed-client lookup and native Remote startup
  failures against the current image-owned app-server.
- Correct proven defects within the native-client discovery and existing
  Remote transport; preserve installed-client selection and required behavior.
- Use the installed CLI to inspect enabled host MCP names and omit their
  startup expectations only in the Remote invocation. Prove the override does
  not reach the environment configuration and its MCP tools remain connected.
- Verify absent, unusable, timed-out, and valid version observations, then
  exercise the actual native TUI through startup and reconnect. A version or
  initialization-only result does not pass the interactive slice.
- Run package acceptance commands and trusted validation; remove temporary
  instrumentation and task-owned probes; record any unresolved upstream failure
  or unreproduced original symptom explicitly in the existing package result.
- Done when every claimed behavior has direct evidence, the one additional
  bounded CLI inspection is reaped, and no fallback, disabled environment MCP
  capability, new dependency, service, store, or raw-frame log is introduced.
- Completed 2026-09-09 through PR 83. Native startup, one diagnostic model
  exchange, packaged same-thread resume, connected MCP tools, strict Cargo
  checks, committed-source trusted validation, and native installation passed.
  The initial one-time lookup failure remains unreproduced. See the existing
  WP-006 result for exact evidence and cleanup boundaries.
