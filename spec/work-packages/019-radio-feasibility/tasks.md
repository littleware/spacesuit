---
type: feature-tasks
feature_id: 019
title: Direct Radio app-server control feasibility
status: active
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-08-23'
plan_ref: spec/work-packages/019-radio-feasibility/plan.md
---

# Tasks: Direct Radio app-server control feasibility

## T001 - Trace the exact upstream control surface

- Pin the tested Codex tag, commit, app-server binary, and stable schema.
- Confirm start, resume, turn, steer, interrupt, progress, and final-result
  methods directly from the tagged source.
- Enumerate only the metadata path fields involved in the tested cross-OS flow.

Done when the exact source/schema tuple and bounded field list are recorded.

## T002 - Prove the native Windows path

- Add the narrow content-detected path-metadata normalization to the existing
  tunnel.
- Test bidirectional conversion, unchanged prompts/non-path content, unchanged
  compatible frames, and fail-closed unknown required surfaces.
- Run the official native CLI against the Linux app-server and prove steer and
  active-turn interrupt.

Done when the native client completes both live controls without a fallback.

## T003 - Close the feasibility result

- Reuse the direct Radio and Codex Desktop same-thread results from the ordered
  reference-cell run.
- Verify one app-server/process/thread, in-container tools, stdio-only Radio,
  and no listener.
- Run local Rust checks and Quick macOS ARM64/Intel, retain one concise result,
  and remove every disposable resource.

Done when `TC-ACC-CODEX-002` passes and G1R has a concise evidence-backed
verdict.
