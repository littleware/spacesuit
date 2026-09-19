---
type: feature-spec
feature_id: '013'
title: Independent environment isolation
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-23'
modules_touched: [backend-docker, host-control, workspace]
interfaces_touched: [IFC-BACKEND-DOCKER-PROVIDER-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-WORKSPACE-MANAGED-STATE-001]
requirements_impacted:
- FR-HOST-CONTROL-005-CONCURRENCY
- HLR-PLATFORM-004
- HLR-PLATFORM-005
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-PERF-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
use_cases_impacted: [UC-CONCURRENCY-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Independent environment isolation

## Context and problem statement

WP-013 is a bounded product-feasibility check for normal multi-environment use.
It proves that more than one Spacesuit environment can run on the same selected
local backend without resource, state, control, or cleanup operations crossing
between them. The existing provider and lifecycle design should already supply
this property; the package adds product code only if the focused test exposes a
specific defect.

## Goals and non-goals

### Goals

- Run at least two independently identified Spacesuit environments at the same
  time on one selected Docker backend.
- Prove their containers, workspace volumes, Codex-session volumes, ownership
  records, and control operations remain distinct.
- Prove stopping or ownership-authorized cleanup of either environment leaves
  the other environment running and unchanged.
- Keep the implementation and evidence to one focused Rust integration test
  plus the smallest defect fix, if any.

### Non-goals

- Worker pools, worker reuse, pool capacity, leases, heartbeats, quarantine,
  reset-before-reuse, schedulers, queues, or a workflow language. These are
  deferred beyond the current product cut.
- Stress testing, recursive Spacesuit-managed environments, or proving
  isolation against authority deliberately expanded through raw host-engine
  access.
- Adding a concurrency subsystem, command family, evidence runner, generated
  corpus, or persistent test infrastructure.

## User journey and acceptance behavior

```gherkin
Given two Spacesuit environments with distinct immutable identities use the same selected local Docker backend
When both are running and each writes a unique workspace sentinel
Then each environment observes only its own workspace sentinel
And their provider-owned containers workspace volumes Codex-session volumes and ownership records are distinct
When either environment is stopped and removed through its exact ownership authorization
Then the other environment remains running its sentinel is unchanged and none of its resources are removed
And removing the second environment leaves no resources owned by either test identity
```

Any name, identity, workspace, owned state, operation, or cleanup
crossing fails WP-013 and blocks G8. The test does not weaken the meaning of a
raw host-engine grant: raw remains host-administrative expanded authority.

## Requirements

- `FR-HOST-CONTROL-005-CONCURRENCY`
- `HLR-PLATFORM-004`
- `HLR-PLATFORM-005`
- `NFR-PLATFORM-OPS-001`
- `NFR-PLATFORM-PERF-002`
- `NFR-PLATFORM-PRIV-001`
- `NFR-PLATFORM-REL-001`
- `NFR-PLATFORM-SEC-001`
- `NFR-PLATFORM-SEC-002`

`FR-HOST-CONTROL-007-POOLS` is not implemented or accepted by this package.
Its reusable-worker-pool behavior is deferred under `SCOPE-036`.

## Dependencies and gates

- Hard dependencies: `WP-005` and `WP-011`.
- Entry gate: `G6` accepted.
- Gate contribution: the independent-environment criterion of `G8`.
- Required first-cut cell: native Windows 10 x64 with Docker Desktop.
- Cloud macOS may supply a bounded smoke check but does not replace any
  required WP-014 conformance cell it cannot faithfully represent.

## Owned surfaces

- The focused test in the existing
  `crates/spacesuit-provider-docker/tests/docker_foundation_smoke.rs` suite.
- A smallest-possible Rust defect fix in an already owning crate, only if the
  test demonstrates one.
- One concise package result under `spec/reports/work-packages/WP-013/` and the
  corresponding concise G8 contribution.

No new test hierarchy, command extension, pool module, fixture framework, or
documentation family is authorized.

## Acceptance evidence

- The focused live two-environment test passes and checks both positive
  operation and negative cross-environment behavior.
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`
- `cargo test --workspace --all-features`

Record only a concise, secret-free Markdown result. Raw Docker output and a
generated evidence corpus are unnecessary.

## Spec delta

## ADDED

- One bounded independent-environment integration check and concise result.

## MODIFIED

- WP-013 is narrowed from reusable worker-pool implementation to verification
  that ordinary independent Spacesuit environments coexist without crossing.
- G8 and the work-package registry use the same narrowed criterion.

## REMOVED

- Worker pools, leases, heartbeats, reuse, quarantine, capacity management,
  reset-before-reuse, and their proposed implementation surfaces are deferred
  from the current execution graph; they are not silently approximated.
