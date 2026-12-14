---
type: feature-spec
feature_id: '007'
title: Headless and machine-output foundation
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-14'
modules_touched: [codex, host-control, backend-docker]
interfaces_touched: [IFC-CODEX-SESSION-001, IFC-HOST-CONTROL-OPERATIONS-001]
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
use_cases_impacted: [UC-HEADLESS-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Headless and machine-output foundation

## Purpose

WP-007 adds the smallest production noninteractive boundary on top of the
WP-005 environment and WP-006 official Codex pair. It runs one shell-free argv
inside the proven primary container, supervises the official `codex exec`
process without a TTY, and renders the existing versioned JSON/JSONL contracts
without mixing diagnostics into stdout.

Pinned upstream source for `rust-v0.149.0` is authoritative for the Codex
invocation. It confirms that `codex exec --json` emits JSONL on stdout,
diagnostics on stderr, accepts a positional prompt or the `-` stdin sentinel,
and has no prompt-file option. After recording how the caller supplied the
prompt, Spacesuit sends every source through the official stdin path so user
content is not repeated in the downstream Docker/Codex argv. It does not
invent another Codex protocol or runtime.

## In scope

- Implement strict Rust values for the existing headless run, output-limit,
  event-envelope, termination, process-disposition, host operation, and
  machine-envelope subsets of the two frozen interfaces.
- Add `spacesuit codex` and `spacesuit exec` argument normalization. Values
  after `--` remain literal argv entries; no shell parses them.
- Require exactly one headless prompt source: positional argument, an explicit
  prompt file, or stdin. Reject conflicts and invalid/non-positive supervision
  limits before process launch.
- Invoke the verified Linux Codex binary in the proven primary container as
  `codex exec --json`; preserve unrelated official arguments and opaque JSONL
  event payloads in order, while sending prompt content through the official
  `-` stdin sentinel.
- Supervise one ephemeral TTY-free child with bounded buffering and retention,
  explicit cancellation, timeout, output/backpressure classification, and the
  observed exit or signal when the host exposes it.
- Render JSON as one terminal versioned value and JSONL as contiguous
  versioned records. Machine stdout contains only payload; bounded safe
  controller diagnostics use stderr.
- Revalidate ownership and running state before starting literal argv in the
  primary container. Supervise the Docker client as a transport. On loss of
  that transport, preserve unknown command completion unless a numeric result
  was already observed. Never replay the command.
- Add focused unit/contract tests and one bounded native-Windows local smoke.

## Explicitly deferred

- Authentication projection and network admission are WP-008 through WP-010.
  Until those packages land, WP-007 verifies the official binary and its
  noninteractive process boundary but does not claim a successful online model
  turn.
- Native macOS and Windows product qualification, signal variants, sustained
  throughput distributions, live pipe consumer-stall/broken-pipe behavior,
  retention-window aging, CLI signal wiring, packaging, and recovery matrices
  are WP-014, WP-015, and WP-017. WP-007 freezes their typed values and proves
  byte-capacity enforcement only. This package uses one quick post-merge Mac
  Cargo check under the owner's aggregate USD 20 cap; broad Mac testing stays
  on the owner's physical Mac.
- V1 has no durable asynchronous run registry or separate `follow`, `wait`, and
  cross-process `cancel` command family. Foreground cancellation applies only
  to the process currently owned by the invoking controller. Radio owns its
  separate queued-job lifecycle. Worker-pool scheduling is deferred under
  `SCOPE-036`.
- Logs, diagnostic bundles, retention services, migrations, fault-injection
  frameworks, evidence runners, package verifiers, and generated result
  corpora are not part of this package.
- Kubernetes, Radio, Slack, concurrent workers, and release qualification stay
  with their named packages.

No deferred behavior is represented as implemented, supported, or verified by
this package.

## Invariants

1. Every environment command is an executable plus literal arguments. WP-007
   never invokes a shell implicitly and never runs model-generated work on the
   host.
2. The official Linux Codex binary executes only in the proven primary
   container and remains the exact WP-006 pair. There is no replacement CLI,
   SDK, second app-server, host fallback, or protocol implementation.
3. Limits are fixed and positive before launch. Output cannot grow controller
   memory without bound; exceeding a declared limit terminates the owned child
   with a typed reason and bounded accounting.
4. Upstream JSON values are validated only as JSON and otherwise remain
   opaque. They are not decoded into a Spacesuit model, rewritten, logged, or
   copied into package evidence.
5. JSON/JSONL stdout is schema data only. Errors, warnings, and progress never
   corrupt it and never contain prompt, output, argv, credential, or private
   path values.
6. Natural exit, upstream signal, cancellation, timeout, backpressure, and
   launch failure remain distinguishable. A controller-caused termination is
   never reported as a natural upstream success.

## Dependencies and ownership

- Hard dependencies: `WP-003`, `WP-005`, and `WP-006`.
- Entry gate: accepted `G1`.
- Contributions: this implementation contributes only its bounded slices to
  `G2`, `G3`, and `G8`; platform and aggregate gate owners complete the cells.
- Owned runtime surfaces:
  - bounded headless/process additions under `crates/spacesuit-core/src/**`
  - bounded Docker exec additions under `crates/spacesuit-provider-docker/**`
  - `crates/spacesuit-cli/src/commands/headless.rs`
- Owned documentation/report surfaces:
  - `docs/reference/machine-output.md`
  - `spec/reports/work-packages/WP-007/**`

There is no `tests/evidence/**` ownership and no new daemon, sidecar, database,
listener, durable store, runtime dependency, or test product.

## Acceptance

Direct package slices:

- `TC-CON-CODEX-001`: strict limits, inputs, ordered opaque events,
  termination variants, and bounded accounting.
- `TC-CON-HOST-CONTROL-001`: literal `codex`/`exec` operations and exact
  `spacesuit.machine/v1` rendering.
- `TC-ACC-HOST-CONTROL-001`: WP-007 TTY-free argv, JSON/JSONL stdout/stderr,
  cancellation, timeout, and child-result slice only.
- `TC-PERF-PLATFORM-002`: deterministic configured-limit checks only; hosted
  sustained distributions remain later qualification work.
- `TC-SEC-PLATFORM-007`: prompt/output/argv exclusion from diagnostics and
  package report only; logging and bundle scenarios remain WP-016/WP-017.
- `TC-ACC-CODEX-001` is unrelated accepted feasibility input and is not rerun
  or claimed by WP-007.

Commands:

```text
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

Run one disposable native-Windows Docker smoke for literal argv placement,
TTY-free execution, bounded output, timeout/cancellation, and exact cleanup.
After merge, run the existing quick Cargo workflow once on Apple Silicon and
Intel under the shared Mac budget. Retain one concise secret-free Markdown
result, never raw child or model output.

## Architecture delta

- Added persistent components, processes, stores, listeners, and services:
  none.
- Added ephemeral process: one official `codex exec` or explicit command via
  the existing container runtime for the lifetime of the caller.
- Added public data: only Rust representations/renderers of the already-frozen
  headless and machine schemas.
- Added runtime dependencies: none; every first-party runtime change is Rust.

## ADDED

No new API, cancellation service or persistent run state.

## MODIFIED

- FR-CODEX-004-HEADLESS, SPEC-CODEX-001-SESSION and TC-CON-CODEX-001
  distinguish a Docker transport outcome from the observed command result.
  T003 covers foreground interruption, deadlines and output limits.

## REMOVED

No command or machine-output variant is removed.
