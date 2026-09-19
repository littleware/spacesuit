---
type: feature-spec
feature_id: 019
title: Direct Radio app-server control feasibility
status: active
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-08-23'
modules_touched: [radio, codex, host-control]
interfaces_touched: [IFC-CODEX-SESSION-001, IFC-RADIO-AGENT-DRIVER-001]
requirements_impacted:
- FR-CODEX-006-CONTROL
- FR-RADIO-004-AGENT-DRIVER
- HLR-PLATFORM-007
- NFR-PLATFORM-REL-003
- NFR-PLATFORM-SEC-003
use_cases_impacted: [UC-RADIO-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Direct Radio app-server control feasibility

## Decision to prove

Determine, with the smallest real test, whether a native Rust Radio controller
can control the same official Codex app-server and persisted thread used by the
official native CLI and Codex Desktop. This package extends the accepted
WP-001 feasibility result only far enough to prove the remaining direct-control
operations and the bounded Windows-client/Linux-server path compatibility rule.

## Goals

- Pin and inspect the exact official Codex source, app-server binary, and stable
  schema used by the test.
- Prove direct start, resume, correlated progress, and final-result handling
  over backend exec/attach stdio with no app-server listener.
- Prove native steer and active-turn interrupt against that same tagged
  app-server; prove the direct Rust client can use those exact stable-schema
  methods without driving a TUI or PTY.
- Prove the native CLI, the direct Radio path, and Codex Desktop sequentially
  resume one exact thread on one already-running app-server process.
- Normalize only source-qualified path metadata when the observed client/server
  platforms and path syntax require it. Preserve prompts and all non-path
  content byte-for-byte, and fail closed on an unknown required path surface.
- Retain only a concise, secret-free result and remove all disposable test
  resources.

## Non-goals

- Slack connectivity, provider retries, attachments, notification behavior,
  approvals, `requestUserInput`, or a provider failure corpus. Those belong to
  later Radio implementation and qualification.
- A production Radio service, reusable evidence runner, compatibility
  framework, protocol proxy, alternate Codex client, or second app-server.
- A full platform or runtime matrix. Later conformance packages qualify the
  production implementation on their declared cells.

## Tested reference cell

- Native Windows x64 official Codex CLI and Codex Desktop on Windows 10 Pro
  22H2 build `19045.6456`.
- Docker Desktop Linux-engine primary environment.
- Official Codex `rust-v0.149.0`, source commit
  `758ef40f50c1a458425c7cfbf1eb12cbc07af0b0`, with the matching app-server and
  stable generated schema.

## Requirements

- `HLR-PLATFORM-007`
- `FR-CODEX-006-CONTROL`
- `FR-RADIO-004-AGENT-DRIVER`
- `NFR-PLATFORM-SEC-003`
- `NFR-PLATFORM-REL-003`

## Dependencies and gates

- Hard dependency: `WP-001`.
- Entry gate: accepted `G1`.
- Gate contribution and report ownership: `G1R`.

## Owned implementation surface

- `crates/spacesuit-cli/src/commands/foundation/open.rs`
- `crates/spacesuit-core/src/codex/arguments.rs`
- `crates/spacesuit-provider-docker/src/tunnel.rs`
- `crates/spacesuit-provider-docker/tests/docker_foundation_smoke.rs`
- One concise ignored package/gate result under `spec/reports/`.

No standalone probe tree, provider fake, generated corpus, or reusable evidence
system is authorized.

## Acceptance

- `TC-ACC-CODEX-002` passes in the reference cell.
- Focused Rust tests prove path-field selection, bidirectional normalization,
  byte opacity for compatible/non-path messages, and fail-closed handling.
- The actual native CLI proves a completed steered turn and an interrupted
  active turn against the in-container app-server.
- Independent container-engine inspection proves the same process/thread and
  no listener, host-side tool execution, or second app-server.
- The ordinary workspace tests and the bounded ARM64/Intel Quick macOS jobs
  pass before merge.
- Every temporary process, endpoint, configuration file, container resource,
  and schema export created for the spike is removed.

## Spec delta

### ADDED

- The bounded, content-detected path-metadata normalization rule required for
  a native Windows official client to control the Linux app-server.

### MODIFIED

- G1R and `TC-ACC-CODEX-002` are limited to direct app-server control
  feasibility. Slack/provider feasibility is deferred.

### REMOVED

- The withdrawn provider matrix, fake-provider corpus, fault-injection harness,
  multi-host live matrix, and Python evidence runner.
