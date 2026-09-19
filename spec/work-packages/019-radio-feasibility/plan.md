---
type: feature-plan
feature_id: 019
title: Direct Radio app-server control feasibility
status: active
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-08-23'
spec_ref: spec/work-packages/019-radio-feasibility/spec.md
requirements_impacted: [FR-CODEX-006-CONTROL, FR-RADIO-004-AGENT-DRIVER, HLR-PLATFORM-007, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003]
interfaces_touched: [IFC-CODEX-SESSION-001, IFC-RADIO-AGENT-DRIVER-001]
risk_level: medium
rollout_strategy: bounded-spike
---

# Implementation plan: Direct Radio app-server control feasibility

## Approach

Use the existing Spacesuit runtime, the official native clients, and the
official app-server. Inspect the exact tagged source and stable schema, add only
the narrow metadata-path normalization needed by a Windows client talking to a
Linux server, and execute the real control operations. Do not build a separate
harness.

## Architecture delta

- No process, service, store, listener, protocol, dependency, or persistent
  component is added.
- The existing authenticated host-loopback byte tunnel gains a bounded JSON
  metadata transformation selected by observed platform/path content.
- Only enumerated path fields on source-qualified app-server methods may
  change. Compatible frames and all non-path content remain opaque.
- The app-server and every model-generated tool remain inside the primary
  environment. Radio-only direct control remains backend exec/attach stdio.

## Execution

1. Pin the tested upstream tag, commit, binary, and stable schema; enumerate
   the path-bearing and control methods from source.
2. Add focused Rust tests and the smallest tunnel change needed for the native
   Windows client.
3. Run direct start/resume/progress/final, native steer, native interrupt,
   same-thread handoff, process-location, and no-listener checks.
4. Run local Rust quality checks and Quick macOS on ARM64 and Intel.
5. Record one concise result and remove all disposable resources.

## Failure rule

Any missing direct operation, prompt/content mutation, unrecognized required
path surface, listener, second server, host-side execution, or fallback rejects
the feasibility claim. It does not authorize a broader shim or new subsystem.

## Completion checklist

- [x] Exact upstream source/schema tuple recorded.
- [x] Focused path-normalization tests pass.
- [x] Real start/resume/progress/final, steer, and interrupt checks pass.
- [x] Same-process/same-thread and no-listener checks pass.
- [x] Workspace and Quick macOS checks pass.
- [x] Concise result retained and disposable state removed.
