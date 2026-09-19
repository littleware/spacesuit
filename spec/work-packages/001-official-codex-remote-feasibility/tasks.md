---
type: feature-tasks
feature_id: '001'
title: Staged containerized Codex remote-control feasibility
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-21'
plan_ref: spec/work-packages/001-official-codex-remote-feasibility/plan.md
---

# Tasks: Staged containerized Codex remote-control feasibility

## T001 — Freeze candidate and fixture

- Depends on: none
- Record exact identities; create the disposable container, nonce, host canary,
  loopback endpoints, container auth, and temporary SSH key.
- Done when every later observation binds to one candidate and fixture.

## T002 — Run F-1 CLI Remote

- Depends on: T001
- Trace the exact source/generated schema for only the structured path
  locations exercised by WP-001 and configure explicit Windows/container root
  mappings.
- In the bounded Rust crate, forward initialization unchanged, combine local
  Windows identity with the server platform handshake, and translate only a
  recognized path value whose syntax proves translation is needed. Record
  versions diagnostically; do not gate on a version allowlist.
- Prove mapped translation, compatible pass-through, path-looking prompt/tool
  content preservation, unmapped fail-closed behavior, and no frame retention.
- Complete a new thread and reconnect/resume follow-up, independently verify
  the real container operations, then verify path loss fails visibly without
  host fallback.
- Done on a concise pass or exact incompatibility.

## T003 — Run F-2 ordinary Desktop SSH

- Depends on: T001
- Prepare the SSH alias, ask the owner to connect through Desktop, verify two
  operations separated by reconnect, and inspect process placement. Try the
  ordinary upstream path first; use the same bounded socket shim only when the
  handshake/content rule selects it, never through SSH command interception.
- Done on a concise pass or exact incompatibility.

## T004 — Run F-3 minimal Radio

- Depends on: T001
- Use upstream Rust components where possible; otherwise write only the bounded
  disposable Rust probe. Prove direct start/resume/progress/final control and
  use the official Remote CLI to prove native steer and turn interrupt against
  the same tagged app-server. Slack is deferred to WP-020/G8R.
- Done on a concise pass or exact incompatibility.

## T005 — Run F-4 CLI/Radio reuse

- Depends on: T002, T004
- Start one socket app-server, create one thread through CLI Remote, then resume
  it through the Rust probe. Use the same conditional CLI shim and verify exact
  PID and thread continuity.
- Done on a concise pass or exact incompatibility.

## T006 — Run F-5 Desktop reuse

- Depends on: T003, T005
- Keep the F-4 server running, enable the source-backed bootstrap-suppression
  environment, and ask the owner to resume the exact thread in Desktop.
- Verify a dependent operation, reconnect, unchanged PID/thread, no second
  server, and no sshd interception. If the shim participates, verify the same
  structural activation and content-preservation rules.
- Done on a concise pass or exact incompatibility.

## T007 — Report and remove

- Depends on: T002, T003, T004, T005, T006
- Write one secret-free report and remove every temporary resource, probe,
  build cache, copied credential, key, endpoint, process, and container.
- Done when cleanup is independently checked and the owner records G1.
