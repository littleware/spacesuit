---
type: feature-spec
feature_id: '005'
title: Workspace and foundational Docker lifecycle
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-24'
modules_touched: [workspace, host-control, backend-docker]
interfaces_touched: [IFC-HOST-CONTROL-OPERATIONS-001, IFC-WORKSPACE-MANAGED-STATE-001]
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
use_cases_impacted: [UC-OPEN-001, UC-RECOVERY-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Workspace and foundational Docker lifecycle

## Purpose

This package is reopened by the 2026-08-24 usable-project amendment. The
earlier local-only lifecycle deliberately rejected the remote workspace that
the package's own requirement made central to normal project use.

WP-005 supplies the smallest real local-provider path required by WP-006 and
the G2/G3 daily-driver core: one explicitly selected Docker target, one owned
primary container, one owned durable workspace volume, and an independent Git
workspace. It also freezes the Rust workspace contracts and integrates those
mutations with the WP-003 journal and ownership seams.

The earlier package text was not executable: it required real lifecycle and
platform evidence while the first Docker implementation was assigned to
WP-011, after G2, G3, G4, and G5. This amendment puts only the foundational
Docker lifecycle here. WP-011 owns the supported Docker provider contract,
host/private engine modes, networks, runtime-security, services, builds,
enforcement replay, GPU assignment, explicit rejection of deferred mediated-host
requests, and G6. Managed registries are outside the base product.

## In scope

- Embed the frozen `IFC-WORKSPACE-MANAGED-STATE-001` schema and implement strict
  Rust values for workspace plan, resolved creation, state, receipt, export,
  and recovery metadata.
- Compile one deterministic workspace plan from the exact validated
  configuration and matching resolved plan.
- Reject filesystem-shaped, `file://`, ambiguous, contradictory, or
  repository-changing Git inputs before credential, network, storage, or
  provider mutation.
- Implement a shell-free foundational Docker adapter for the explicitly
  configured Docker Desktop or OrbStack target. It may discover, create,
  inspect, start, stop, and exec only the primary container and its durable
  workspace volume.
- Apply the compiled primary-runtime CPU, memory, process, and container
  storage limits to that container before start, bind them to recorded state,
  and reject a created or reused container whose inspected limits differ.
- Label every created object with immutable Spacesuit ownership and bind every
  provider mutation to the WP-003 operation journal and idempotency key.
- Materialize either an empty local-only Git repository on `main` or an
  independent clone of a credential-free public HTTPS remote and exact ref in
  owned staging before publishing `/workspace` ready. SSH and authenticated
  HTTPS remain valid typed configuration, but fail before Docker mutation until
  WP-008 supplies their selected key, known-host, and credential projections.
  The host checkout is never a Docker mount or Git source.
- Preserve a proven-owned ready workspace across ordinary stop/start and
  controller restart. Unknown or mismatched state remains partial and is not
  recreated, removed, or declared ready.
- Provide the narrow captured container-exec channel that WP-006 will extend
  with its supervised app-server stdio attachment. This is an internal foundation, not a
  claim that the complete v2 Docker provider interface is implemented.

## Explicitly deferred

- Codex installation, app-server launch, Remote transport, Desktop SSH, and
  interactive behavior are WP-006.
- Provider-wide network enforcement remains WP-010. Workspace acquisition is
  nevertheless real here: it uses only the configured Git endpoint, closes
  the bounded acquisition path before the primary environment is admitted,
  and accepts only a credential-free public HTTPS source. WP-008 completes
  authenticated HTTPS, SSH with required host-key verification, and configured
  submodule/LFS acquisition through opaque projections; those final-product
  capabilities are not weakened or deferred beyond WP-008.
- Export, destructive reset/remove, cross-compute recovery, and
  operational repair commands are completed by WP-016.
- Network enforcement and admission-helper realization are WP-009/WP-010.
- The complete supported `IFC-BACKEND-DOCKER-PROVIDER-001` contract and all
  advanced engine, build, service, runtime-security, provider-matrix, and
  deferred-input rejection behavior are WP-011.
- Independent-environment concurrency verification is WP-013. Reusable pools
  and leases are deferred under `SCOPE-036`.
- Full macOS and Windows path/restart/packaging matrices are WP-014/WP-015.

No deferred behavior is represented as implemented, supported, or verified by
this package.

## Invariants

1. The configured Docker product and context are explicit inputs; ambient
   context, environment variables, socket paths, and fallback providers do not
   select a target.
2. The host checkout is opaque provenance only. Its path or bytes never enter
   a Docker mount, build context, workspace command, log, or dry run.
3. A remote is a closed typed HTTPS or SSH value; ref selection cannot change
   repository identity. Local-only creates no remote and keeps push disabled.
4. `/workspace` maps only to the proven-owned durable workspace volume.
5. Intent is journaled before mutation. Success requires structured inspection
   that matches the plan, ownership, operation, and idempotency identities.
6. An existing ready workspace is reused without resetting dirty, untracked,
   ignored, committed, or Git metadata state.
7. Unknown, unowned, ambiguous, or partially acknowledged resources are
   preserved for reconciliation and never cleaned automatically.
8. No credential bytes, Git URL credentials, workspace content, or host-private
   path is emitted in public values, logs, errors, or the package report.
9. The foundation creates the primary container with `network=none`; it never
   accepts Docker's ambient default bridge. Later network realization is not a
   WP-005 claim.

## Dependencies and ownership

- Hard dependencies: `WP-002`, `WP-003`, and `WP-004`.
- Entry gate: accepted `G1`.
- Contributions: only this package's bounded clauses for `G2`, `G3`, and `G4`.
- Owned surfaces: `crates/spacesuit-core/src/workspace/**`,
  `crates/spacesuit-core/src/lifecycle/**`,
  `crates/spacesuit-provider-docker/**`,
  `schemas/workspace-managed-state.schema.json`,
  `crates/spacesuit-cli/src/commands/runtime.rs`,
  `crates/spacesuit-cli/src/commands/extensions/workspace/**`,
  `Cargo.toml`, `docs/concepts/environments-and-state.md`,
  `docs/guides/workspaces.md`, and `spec/reports/work-packages/WP-005/**`.

WP-011 may extend the provider crate after WP-005, but it may not silently
reinterpret this package's ownership, idempotency, workspace, or lifecycle
contracts.

## Acceptance

Direct package slices:

- `TC-CON-WORKSPACE-001`: schema compilation, strict round trips, stable
  errors, typed remotes/refs, and pre-I/O rejection.
- `TC-ACC-WORKSPACE-001`: independent local-only and real credential-free
  public HTTPS acquisition, exact ref/default resolution, owned staging/publish,
  reuse, stop/start persistence, failure preservation, and zero host-checkout
  input on the bounded provider cell. WP-008 completes the same testcase's
  authenticated HTTPS, SSH, submodule, and LFS slices. Later export, recovery,
  concurrency, and full provider inventories remain with their owning packages.
- `TC-ACC-HOST-CONTROL-001` and `TC-SEC-PLATFORM-005`: journaled foundational
  provider mutations, exact inspection, uncertain-result retention, and
  ownership mismatch refusal.
- `TC-SEC-PLATFORM-006`: host-checkout path/byte exclusion at every WP-005
  boundary.
- `TC-PERF-PLATFORM-002`: the foundational lifecycle slice realizes and
  externally inspects the exact primary-runtime CPU, memory, process, and
  container-storage limits. Build, cache, service, and private-engine limits
  remain with their respective owning provider slices.

Commands:

```text
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

Run one bounded native Windows Docker Desktop smoke for public remote clone,
explicit ref, local-only Git materialization, stop/start reuse, inspection,
failed-fetch preservation, exact primary-runtime limits, and owned cleanup.
After merge,
run the existing quick Cargo smoke once on Apple Silicon and Intel under the
aggregate USD 20 cap. Full platform qualification remains WP-014/WP-015.

Retain one concise secret-free Markdown result. Do not create an evidence
runner, package verifier, generated corpus, persistent test service, or raw-log
hierarchy.

## Architecture delta

- Added runtime process: none persistent beyond the already required primary
  environment container.
- Added persistent state: one provider-owned workspace volume plus existing
  host-owned journal records.
- Added runtime crate: one Rust Docker adapter; no interpreted runtime.
- Added public interface: the frozen workspace contract only. The Docker v2
  public provider contract remains WP-011.
- Added dependency: none unless ordinary implementation proves one essential;
  any such addition must be justified in the package report.

## Spec delta

## ADDED

- Real credential-free public HTTPS acquisition, exact authored/default ref
  resolution, staged integrity verification, durable reuse, and failed-fetch
  preservation.

## MODIFIED

- The normal runtime accepts a configured remote workspace intent, and the
  provider records the exact selected ref and commit on owned resources.
- SSH, authenticated HTTPS, submodule, and LFS acquisition are explicitly
  assigned to WP-008 because they require its governed projections.

## REMOVED

- The unconditional normal-runtime rejection of remote workspace intent and
  the prior local-only WP-005 completion claim.
