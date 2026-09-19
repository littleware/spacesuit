---
id: TC-ACC-CODEX-002
aliases: []
type: testcase
title: Prove bounded Radio Hub app-server control
status: active
module: codex
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-08-31'
level: acceptance
verifies: [FR-CODEX-006-CONTROL, FR-RADIO-004-AGENT-DRIVER, IFC-RADIO-AGENT-DRIVER-001, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003]
spec_refs: [SPEC-CODEX-002-CONTROL]
use_case_refs: [UC-RADIO-001]
automated_by: [crates/spacesuit-radio/src/driver.rs::tests::starts_turn_and_normalizes_progress_and_terminal]
---

# TC-ACC-CODEX-002: Prove bounded Radio Hub app-server control

## Preconditions

- The exact official Codex tag, source commit, app-server binary, and matching
  stable schema are pinned.
- One primary Linux environment is running on the native Windows x64 Docker
  Desktop reference cell (Windows 10 Pro 22H2 build `19045.6456`).
- The accepted WP-001 CLI, Radio, Desktop, and Remote same-thread result
  is available.

## Steps

1. Trace start, resume, turn, steer, interrupt, progress, and final-result
   operations in the exact tagged source and stable schema.
2. From the installation-scoped Hub, authenticate the bounded native Rust
   client to the selected environment session, start/resume one thread through
   that session, and correlate its progress and final result.
3. Through the official native CLI, steer an active turn to a unique final
   marker, then interrupt a second active turn and observe the interrupted
   terminal state against the same tagged app-server.
4. With one client still connected, attach the native CLI, Radio Hub path,
   Codex Desktop, and Codex Remote in turn to the exact same thread on the
   exact same already-running app-server process without a prior disconnect,
   handoff ceremony, or other Spacesuit coordination. Verify that Spacesuit
   does not inspect client presence or block the new client. Accept either
   upstream coexistence or clean upstream displacement; reconnect any displaced
   client and verify the exact authoritative thread remains visible and
   controllable. Exercise current and stale controls so documented app-server
   turn/request state, rather than client presence, decides each result.
5. Exercise the enumerated cross-OS path metadata fields in both directions.
   Verify prompts and non-path content are unchanged, compatible messages are
   opaque, and an unknown required path surface fails closed.
6. Inspect the environment through the container engine for process/tool
   placement, listeners, ports, and duplicate app-servers, then remove all
   disposable resources.

## Expected results

- Every tested operation completes through the official stable app-server
  surface; no PTY/TUI driving, private protocol, SDK, host-side Codex, second
  server, or transcript replay substitutes for the Hub/session path.
- Radio-only control creates no public or unauthenticated app-server endpoint.
  The one app-server and all model-generated tools stay in the primary environment.
- All four control surfaces can attach while another client is connected
  without a Spacesuit presence gate or disconnect ceremony. Upstream may keep
  both clients or cleanly displace one; a displaced client reconnects to the
  same persisted thread and process, and app-server state arbitrates controls.
- Path normalization is bounded, content-detected, reversible for the mapped
  workspace, and invisible to prompts and non-path content.

## Evidence

- Exact source/schema tuple, unique completion/interrupt markers, thread and
  process identifiers, client attachment/coexistence-or-displacement and
  exact-thread reconnect results, container-engine listener/process inspection, focused
  Rust test results, and cleanup confirmation. Evidence is concise, redacted,
  and contains no raw conversation transcript.
