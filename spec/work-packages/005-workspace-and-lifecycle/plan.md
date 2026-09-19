---
type: feature-plan
feature_id: '005'
title: Workspace and foundational Docker lifecycle
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-24'
spec_ref: spec/work-packages/005-workspace-and-lifecycle/spec.md
requirements_impacted:
- FR-HOST-CONTROL-002-LIFECYCLE
- FR-HOST-CONTROL-003-OWNERSHIP
- FR-HOST-CONTROL-004-DURABILITY
- FR-WORKSPACE-001-ACQUIRE
- FR-WORKSPACE-002-REFS
- FR-WORKSPACE-003-DURABILITY
- FR-WORKSPACE-004-BOUNDARY
- HLR-PLATFORM-001
- HLR-PLATFORM-005
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-OPS-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-REL-002
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
interfaces_touched: [IFC-HOST-CONTROL-OPERATIONS-001, IFC-WORKSPACE-MANAGED-STATE-001]
risk_level: high
rollout_strategy: staged
---

# Implementation plan: Workspace and foundational Docker lifecycle

## Smallest coherent vertical slice

1. Embed the frozen workspace schema and implement only its typed Rust values,
   deterministic compiler, semantic validation, and stable errors.
2. Add one small Rust Docker adapter that invokes the native Docker CLI without
   a shell, always names the configured context, emits exact labels, and parses
   structured inspection output.
3. Create the owned workspace volume and single primary container through the
   WP-003 journal/provider seam. Reconcile by inspection after uncertain
   outcomes; never infer ownership from a name or provider handle.
4. Materialize either local-only Git state or a real independent,
   credential-free public HTTPS clone and exact ref in an owned staging volume,
   then publish that exact volume as ready. SSH and authenticated HTTPS fail
   before Docker mutation until WP-008 supplies selected key, known-host, and
   credential projections. Reuse never resets an existing ready workspace.
5. Expose only the narrow lifecycle and captured exec operation that WP-006
   extends for supervised stdio. Advanced Docker requests fail closed as
   unsupported until WP-011.

## Verification

- Unit/contract tests live beside the Rust implementation; no parallel test
  framework or evidence application is added.
- Negative tests prove filesystem-shaped remotes, repository-changing refs,
  host-checkout propagation, undeclared remote I/O, ambient Docker networking,
  unowned targets, mismatched labels, duplicate
  idempotency, and uncertain provider results fail before unsafe mutation.
- A bounded native Windows Docker Desktop smoke uses a disposable, explicitly
  named test project and removes only resources carrying its exact test owner.
- The ordinary Cargo gate runs locally, followed by one post-merge quick Mac
  Cargo workflow under the aggregate budget. Broad provider/platform matrices
  remain in their assigned packages.

## Completion boundary

WP-005 completes when local-only plus credential-free public HTTPS acquisition
and the bounded provider/workspace contracts pass. WP-008 completes secure SSH,
authenticated HTTPS, and configured submodule/LFS acquisition. WP-005 does not
claim Codex, network enforcement, advanced Docker, destructive operations,
concurrency, or full platform conformance.
