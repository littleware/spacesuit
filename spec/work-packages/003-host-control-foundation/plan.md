---
type: feature-plan
feature_id: '003'
title: Host-control foundation
status: review
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-24'
spec_ref: spec/work-packages/003-host-control-foundation/spec.md
requirements_impacted:
- FR-HOST-CONTROL-001-COMMAND
- FR-HOST-CONTROL-002-LIFECYCLE
- FR-HOST-CONTROL-003-OWNERSHIP
- HLR-PLATFORM-001
- HLR-PLATFORM-005
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-OPS-002
- NFR-PLATFORM-OPS-003
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-REL-002
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
interfaces_touched: [IFC-HOST-CONTROL-OPERATIONS-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
risk_level: high
rollout_strategy: big-bang
---

# Implementation plan: Host-control foundation

## Summary of approach

Deliver a compact internal foundation with ordinary Rust tests. Implement the
frozen six-file project initializer, the real `launch` command and its typed
request/results, plus the existing subprocess, identity, ownership, journal,
provider-neutral, and admission primitives. Non-attaching `launch`, optional
`launch --connect`, and VS Code Dev Containers must converge on one
later-realized environment path.

## Architecture and design

### System-level impacts

- Hard work-package dependencies: WP-002.
- Entry gates: G1.
- Gate contributions: G2, G3.
- WP-003 consumes the WP-002 Cargo workspace, resolved-plan contract, and CLI
  extension seam. It owns backend provider/facade and host-control behavior.
- WP-003 uses only the bounded additive Rust integration exception defined in
  the work-package registry to register its owned modules and commands.
- Contribution gates are outputs and never package start conditions.
- No module may create a grant, redefine another module data owner, or bypass a frozen interface.
- Failure handling preserves durable state and refuses ambiguous or unsupported mutation.

### Module-level impacts

- `host-control`: implement only the behavior and owned data assigned by its module README and detailed SPEC.
- `platform`: implement only the behavior and owned data assigned by its module README and detailed SPEC.

### Owned code and evidence surfaces

- `crates/spacesuit-cli/src/commands/foundation/**`
- `crates/spacesuit-core/src/backend/mod.rs`
- `crates/spacesuit-core/src/backend/facade.rs`
- `crates/spacesuit-core/src/backend/provider.rs`
- `crates/spacesuit-core/src/host_control/**`
- `crates/spacesuit-core/src/process/**`
- `docs/guides/host-integration.md`
- `spec/reports/work-packages/WP-003/**`

The `host_control` implementation includes the trusted admission supervisor. It keeps every workload and credential gate closed while consuming the exact namespace binding and decision from the network-control interface; it does not install or own the kernel policy itself.

## Interface and contract changes

- `IFC-HOST-CONTROL-OPERATIONS-001`: implement only the common and WP-003-owned
  request/result, initialization, lifecycle/journal, ownership, error, and
  admission records without a breaking change.
- `IFC-NETWORK-CONTROL-ENFORCEMENT-001`: consume the namespace-bound admission records and invalidate them on every namespace or provider-lifecycle transition.
- Docker and Kubernetes provider contracts are read-only future adapter
  inputs. WP-003 defines only a provider-neutral internal seam and typed fake.
- Implement `InitOperation`, `InitializationFileManifest`,
  `InitializationManifest`, and `InitializationOperationResult` at contract
  version `8.0.0`; load only the frozen `init-template.yaml` semantics and
  atomically create the four ordered `.devcontainer` manifest entries. Init
  returns no environment identity.
- Implement `LaunchOperation` as the realization entrypoint with an explicit
  closed `connect` boolean. It starts the image-owned app-server and attaches a
  native client only when requested. The Dev Containers descriptor invokes the non-attaching public path and
  attaches only to its exact managed primary environment.
- Keep the CLI handler dependent on a typed installed-image record. WP-003
  tests success by injecting a verified record, while its ordinary development
  binary fails with `OPS_INIT_IMAGE_UNVERIFIED`; WP-004 supplies the signed
  installed record and activates the unchanged path.

## Data model and migrations

- New state is versioned, atomic, redacted, ownership-bound, and covered by old/new reader fixtures where applicable.
- A migration is explicit and previewable; it cannot silently enable authority, change repository identity, delete durable state, or expose a secret.
- Recovery artifacts remain available until post-state verification and acknowledgement.

## Testing strategy (mandatory)

### End-to-end and integration

- `UC-OPEN-001`: test bare/explicit-launch normalization, optional connection,
  named-session selection, and init.
- `UC-RECOVERY-001`: test journal recovery through typed fake observations.
- `TC-ACC-HOST-CONTROL-001`: test only the WP-003 clauses enumerated in
  `spec.md`; do not require a real provider.
- `TC-CON-HOST-CONTROL-001`: test only the WP-003 contract subset enumerated
  in `spec.md`; leave later operation families to their owning packages.
- `TC-SEC-PLATFORM-005`: test only fail-closed immutable ownership comparison
  with typed fake observations; do not implement cleanup here.
- `TC-PERF-PLATFORM-002`: no WP-003 obligation; its `verifies` set contains no
  WP-003 functional requirement.
- `TC-ACC-CODEX-001`: rely on the accepted `WP-001` package result as a dependency; do not rerun or copy its test corpus.
- `TC-SEC-PLATFORM-009`: rely on the accepted `WP-001` package result as a dependency; do not rerun or copy its test corpus.

### Unit and contract

- Rust tests cover the WP-003 subset of IFC-HOST-CONTROL-OPERATIONS-001 and
  the consumed admission records from IFC-NETWORK-CONTROL-ENFORCEMENT-001.
- Fault injection covers only WP-003-owned journal and atomic-init boundaries.

### Non-functional verification

- Run the full package tests on native Windows. After merge, run one short
  manual macOS arm64/amd64 smoke workflow under the cumulative USD 20 cap;
  reserve full macOS conformance for WP-014 on the owner's physical Mac.
- Compare bare and explicit-launch request normalization; leave native-client
  outcome to WP-006. Exercise atomic,
  non-overwriting, project-scoped six-file `init` against byte-exact remote branch,
  explicit-ref, detached-commit, and local-only fixtures. Cover image-manifest
  verification, project-ID hashing, YAML escaping, LF/no-BOM/final-LF output,
  content and manifest digests, missing/invalid origins, unresolved tokens,
  empty, existing, conflicting, symlink, reparse-point, and interrupted-write
  cases with network, backend, environment, credential, and Codex-session I/O
  spies.
- Race every workload and credential gate against admission. Inject helper failure or survival, namespace replacement, restart, restore, late attachment, stale nonce, and stale receipt; only the current exact open decision may release the supervisor.
- Security claims require denied behavior to fail from every origin that this package actually realizes; later provider packages replay the same suite on their own origins.
- Exercise only the privacy, durability, compatibility, documentation, and
  fail-closed properties reachable through this package's code. Numeric
  lifecycle/resource/log budgets remain with the packages that implement
  those behaviors.

## Observability and operations

- Errors are stable, typed, and contain no secret or user-content bytes.
- No logging, diagnostic-bundle, metrics, or evidence subsystem is introduced
  by this foundation package.

## Phasing and rollout

1. Reconfirm hard dependencies, entry gates, requirement ownership, and unchanged interface fingerprints.
2. Land the exact six-file init renderer, `launch` request/dispatch, dedicated
   result fixtures, negative tests, and fault-injection seams.
3. Implement the smallest vertical behavior behind no public support claim.
4. Pass shared unit/integration suites and every package-owned real cell.
5. Update only owned documentation and evidence paths, freeze the package report, and submit its declared gate contributions.

## Risks and mitigations

- Risk: provider limitations tempt a silent approximation. Mitigation: typed preflight and strict unsupported errors before mutation or credentials.
- Risk: failure corrupts or crosses durable state. Mitigation: immutable identity, ownership receipts, journal replay, and fault injection.
- Risk: evidence or docs overstate maturity. Mitigation: claim-to-test mapping and gate-controlled status labels.

## Checklist

- [ ] Hard dependencies and entry gates are accepted.
- [ ] Interfaces and schemas are versioned with passing contract fixtures.
- [ ] Every impacted requirement has canonical TESTCASE coverage; package automation and eligible predecessor evidence match the ownership graph.
- [ ] Security review and negative tests pass for every package-owned origin.
- [ ] Owned docs, status labels, and package reports are synchronized.
- [ ] Full validation and repository policy scans pass.
