---
type: feature-spec
feature_id: '011'
title: Docker authority private engine and cleanup
status: active
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-12-14'
modules_touched: [backend-docker, environment, workspace, network-control, configuration-policy, host-control]
interfaces_touched: [IFC-BACKEND-DOCKER-PROVIDER-001, IFC-ENVIRONMENT-DEFINITION-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001, IFC-WORKSPACE-MANAGED-STATE-001]
requirements_impacted:
- FR-BACKEND-DOCKER-001-REALIZE
- FR-BACKEND-DOCKER-002-ENGINE
- FR-BACKEND-DOCKER-004-PLATFORM
- HLR-PLATFORM-003
- HLR-PLATFORM-004
- HLR-PLATFORM-005
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-PERF-002
- NFR-PLATFORM-PRIV-001
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-002
use_cases_impacted: [UC-OPEN-001, UC-RECOVERY-001]
requires_arb_review: true
security_sensitive: true
---

# Feature specification: Docker authority, private engine, and cleanup

## Outcome

WP-011 extends the existing Docker foundation with the smallest coherent first
production cut: explicit host-engine `deny` or `raw`, independently optional
environment-private rootless engine access, exact supported runtime-security
realization, explicit Windows Docker Desktop NVIDIA assignment, truthful runtime
discovery, and ownership-proven ordered cleanup.

## Included behavior

### T006 managed SSH engine selection

The December integration carries forward the verified November fix. Keep the
existing grants and endpoints. Check both fresh and retained SSH sessions
against the selected engine without changing the accepted G6 scope.

### Owner-approved issue 113 Workspace sandbox correction

The owner approved the bounded container policy change on 2026-09-21. Docker's
default seccomp profile blocks the namespace/mount calls used by the qualified
Codex Workspace sandbox. T005 reopens only this correction; existing accepted
G5, G6 and dependency evidence remains the entry basis. Full trusted validation
is required before implementation and at the final source revision.

New development containers use the reviewed Moby default seccomp profile at
`245180c51918481c0525424b3ee025d2b435d46c`, with exactly `clone`, `unshare`,
`mount`, `umount2`, and `pivot_root` additionally allowed. This is the qualified
Docker development baseline. Bind it with the existing custom-profile digest
field, without adding a configuration mode or public wire field. Explicit
unconfined policy still requires its existing acknowledgement; arbitrary custom
profiles remain unsupported. Keep all other configured security controls exact.
Ordinary baseline creation retains drop-ALL, no-new-privileges, no host
namespaces, and the existing mount and network boundaries. Setup helpers and
the private engine retain their existing policies.

Ordinary reconnect to an otherwise unchanged retained container preserves its
recorded Docker-default policy and immutable identity. An upgrade alone must
not replace it or fail because a new creation default exists. The new policy
applies to new/rebuilt development containers. Older retained containers may
still require deliberate recreation to use Workspace mode.

Expected footprint: one approximately 14-KB attributed policy, a small private
file-lifetime helper, existing provider argument/Compose/inspection wiring,
native default selection, adjacent tests and concise documentation/evidence.
Docker clients consume a temporary host policy file only during creation; it
is removed afterwards and is never mounted into the environment. No new
process, service, store, dependency or retained evidence corpus is authorized.

The isolated Codex 0.153.2 prototype passes on the current local base image:
`codex sandbox -C /workspace -P :workspace -- /bin/sh -c <write probes>` allows
workspace writes and denies a write to another developer-owned directory.
All five added calls were individually necessary in the bounded probe.
Production acceptance must prove that behavior through normal provider
creation, exact policy inspection and changed-profile rejection, retained
Docker-default reuse, and the existing default-deny network smoke. Run the
workspace formatting/lint/test suite and remove all owned test resources.
Reuse accepted unrelated G6 evidence; physical Mac replay remains separate.

### Existing accepted production behavior

- Discover and bind one exact Docker Desktop target, daemon mode, storage
  driver, and active snapshotter or explicit null.
- Realize all four host/private authority combinations:
  - host deny, private deny;
  - host deny, private allow;
  - host raw, private deny;
  - host raw, private allow.
- Preserve raw selected-backend access as explicit host-administrative expanded
  authority. Host deny exposes no host-engine endpoint.
- Managed SSH sessions use the same default Docker engine as direct container
  commands. Plain `docker` works for interactive shells and remote commands
  with the project's existing grant.
- Realize the supported closed runtime-security fields exactly: privileged,
  no-new-privileges, capability add/drop, qualified runtime-default or acknowledged
  unconfined seccomp, runtime-default or host user namespace, selected host
  namespaces, and the dedicated `SYS_PTRACE` switch.
- Run one exact environment-private rootless Docker engine with separate
  state/socket volumes and no published listener.
- Apply the private engine's declared CPU, memory, process, and container-
  storage limits to that engine and verify their exact structured Docker
  inspection values. The storage limit governs the container writable layer;
  it is not represented as a named-volume quota.
- Under restricted networking with host-engine denial, install and inspect the
  outer namespace policy before starting the private engine. Replay the
  applicable G5 denials from a privileged host-network private-engine
  workload, and stop both persistent containers when the admission health
  lease closes.
- Realize an explicit NVIDIA GPU grant on Windows Docker Desktop when discovery
  reports the NVIDIA runtime. Preserve all-or-specific device selection and the
  exact requested functions through Docker argument rendering and structured
  device-request inspection. Omission or `deny` assigns no GPU.
- Remove a stopped environment through one bounded provider batch authorized
  for `compute`, optional `workspace`, and required `engine` when a private
  engine exists.

## Explicit deferrals

- Mediated host-engine access (`SCOPE-037`).

Those selections are not approximated. Mediated access, non-NVIDIA vendors,
unavailable GPU runtimes, and unsupported GPU platforms return
`DKR_CAPABILITY_UNSUPPORTED` before project mutation or credential release.
Spacesuit-managed registries are outside the base product rather than a
deferred provider capability. External registry access remains ordinary
image/network behavior, and a project may define its own registry service.

## Ordered cleanup contract

Cleanup is terminal for the selected compute environment and is bounded to the
recorded resource set—at most six exact resources. It:

1. requires a destructive authorization ID and a closed scope set;
2. re-observes the entire recorded set and rejects any ownership or contract
   mismatch before mutation;
3. requires the primary and private-engine containers to be stopped;
4. re-proves immutable ownership immediately before each removal;
5. removes private-engine container, primary container, network,
   private-engine socket/state volumes, then the optional workspace volume;
6. uses no forced container removal and confirms every selected resource is
   absent; and
7. returns a deterministic receipt listing the exact removed ownership proofs.

It never enumerates by familiar name, removes images, touches unselected or
unowned resources, or continues after an uncertain partial mutation.

## Dependencies and gate

- Hard dependencies: `WP-004`, `WP-005`, `WP-009`, and `WP-010`.
- Entry gate: `G5` accepted.
- Gate contribution: `G6` for this bounded first-cut behavior.
- Required reference cell: native Windows 10 x64 with Docker Desktop.
- Small cloud-mac smoke checks are optional within the owner-approved budget;
  complete macOS conformance remains owned by `WP-014`/G2 and G9.

## Owned surfaces

- `crates/spacesuit-provider-docker/**`
- The existing native runtime-security selection in
  `crates/spacesuit-cli/src/commands/runtime.rs` for T005.
- `docs/guides/docker-and-registry.md`
- One concise `spec/reports/work-packages/WP-011/` result and G6 contribution.

The package adds no standalone Docker command, protocol proxy, SDK, evidence
runner, generated corpus, persistent sidecar, managed registry, or GPU service.

## Acceptance

- Unit tests prove unsupported mediated/runtime widening and unsupported GPU
  cells fail before mutation, exact NVIDIA arguments and inspection agree,
  raw/deny remain distinct, private engine commands are exact, and cleanup is
  scope-bounded, ordered, and ownership-verified.
- A hardware-positive Windows Docker Desktop NVIDIA cell executes through the
  requested GPU before the GPU claim is release-qualified. A reference host
  without a usable adapter instead proves visible startup failure and exact
  zero-residue cleanup.
- Unit and live tests prove the private-engine resource declaration reaches
  the exact Docker create arguments and structured host configuration.
- A live native-Windows Docker Desktop test performs create, start, exec,
  persistence, restart, stop, provider cleanup, and zero-residue inspection.
- The retained private-engine live test covers engine startup, host denial,
  stop, ordered engine cleanup, and zero residue when its exact image is
  available.
- The retained network-control live test, when supplied the immutable private
  engine and workload images, covers private-engine startup after enforcement,
  hostile child-workload denials, restart/re-admission, joint health-loss
  shutdown, and zero residue.
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`
- `cargo test --workspace --all-features`

Record only concise secret-free outcomes; raw Docker output and a generated
evidence hierarchy are unnecessary.

## Spec delta

## ADDED

- Exact deny/raw/private-engine/runtime-security realization, bounded Windows
  Docker Desktop NVIDIA assignment, restricted private-engine network
  enforcement, and bounded ordered cleanup.

## MODIFIED

- `FR-BACKEND-DOCKER-002-ENGINE`, `SPEC-BACKEND-DOCKER-001-PROVIDER` and
  `TC-ACC-BACKEND-DOCKER-001` cover the selected engine in managed SSH sessions.
- WP-011 and G6 are narrowed to the accepted first production cut.
- `SPEC-BACKEND-DOCKER-001-PROVIDER`: qualified development seccomp baseline
  and retained-container reuse under the approved T005 amendment.
- `SPEC-CONFIGURATION-POLICY-001-PLAN`: clarify the Docker baseline's existing
  internal profile-digest binding.
- `TC-ACC-BACKEND-DOCKER-001`: actual Workspace write/deny and network replay.
- `TC-CON-BACKEND-DOCKER-001`: exact profile inspection and retained reuse.

## REMOVED

- Spacesuit-managed private registries are removed from the base-product
  contract. Mediated host-engine implementation remains deferred and cannot be
  claimed by this package.
