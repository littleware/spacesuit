---
type: feature-plan
feature_id: '007'
title: Headless and machine-output foundation
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-22'
spec_ref: spec/work-packages/007-headless-and-machine-output/spec.md
requirements_impacted:
- FR-CODEX-004-HEADLESS
- FR-HOST-CONTROL-001-COMMAND
- HLR-PLATFORM-002
- HLR-PLATFORM-005
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-PERF-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-SEC-001
interfaces_touched: [IFC-CODEX-SESSION-001, IFC-HOST-CONTROL-OPERATIONS-001]
risk_level: high
rollout_strategy: staged
---

# Implementation plan: Headless and machine-output foundation

## Smallest coherent vertical slice

1. Implement the frozen headless values and machine envelopes directly in
   Rust, with serialization tests against canonical examples.
2. Add one reusable shell-free supervisor around `std::process::Child` with
   explicit stdin, two concurrently drained streams, fixed limits, timeout,
   cancellation, and exact observed termination.
3. Add a Docker method that ownership-checks the recorded primary container
   and spawns `docker container exec -i` with literal argv and no TTY.
4. Build the official headless argv from the WP-006 Linux binary. Preserve
   caller arguments, force the pinned upstream `exec --json` data path, and map
   every prompt source to the upstream `-` stdin sentinel so caller content is
   not repeated in the downstream process arguments.
5. Add the `codex` and `exec` CLI request shapes and one renderer shared by
   JSON and JSONL. The production environment orchestration calls this typed
   boundary; tests do not create an alternative runtime.
6. Verify focused negative cases and one disposable local Docker smoke, then
   record only concise outcomes and exact cleanup.

## Verification

- Unit tests cover conflicting prompt sources, zero limits, literal hostile
  arguments, malformed upstream JSONL, event order, natural/nonzero exit,
  timeout, cancellation, bounded retention, and safe diagnostics.
- Contract tests validate every emitted value against the existing schema
  shape and prove JSON/JSONL stdout contains no ANSI or prose.
- The Windows smoke proves no TTY, the exact primary container, literal argv,
  bounded high output, termination, and no owned remainder. It does not use
  credentials or make an online model-turn claim.
- Ordinary Cargo checks run locally. One post-merge quick two-cell Mac Cargo
  workflow is the only hosted Mac work for WP-007.

## Completion boundary

WP-007 completes when the bounded noninteractive process and rendering
boundary passes. Online authenticated Codex, broad platform matrices, durable
async control, logs, and release evidence remain with later packages; worker
pools remain deferred beyond the current product cut.
