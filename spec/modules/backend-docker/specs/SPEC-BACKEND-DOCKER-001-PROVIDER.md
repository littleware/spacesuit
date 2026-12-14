---
id: SPEC-BACKEND-DOCKER-001-PROVIDER
aliases: []
type: spec
title: Docker provider realization contract
status: draft
module: backend-docker
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-11-19'
implements:
- FR-BACKEND-DOCKER-001-REALIZE
- FR-BACKEND-DOCKER-002-ENGINE
- FR-BACKEND-DOCKER-004-PLATFORM
- NFR-PLATFORM-OPS-001
- NFR-PLATFORM-PERF-002
- NFR-PLATFORM-REL-001
- NFR-PLATFORM-REL-002
- NFR-PLATFORM-SEC-001
interfaces:
  provides: [IFC-BACKEND-DOCKER-PROVIDER-001]
  consumes: [IFC-CONFIGURATION-POLICY-PLAN-001, IFC-HOST-CONTROL-OPERATIONS-001, IFC-WORKSPACE-MANAGED-STATE-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-CODEX-SESSION-001, IFC-ENVIRONMENT-DEFINITION-001, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
related_adrs: [ADR-004, ADR-005, ADR-012, ADR-013, ADR-015, ADR-018]
---

# SPEC-BACKEND-DOCKER-001-PROVIDER: Docker provider realization contract

> **Current v1 delivery bound (2026-08-23):** WP-011/G6 implements host
> `deny`/`raw`, private-engine deny/allow, the explicitly supported runtime-
> security subset, discovery, ordered cleanup, and explicit Windows Docker
> Desktop NVIDIA assignment. Mediated host access remains deferred under
> `SCOPE-037`.

## Overview

The Docker provider discovers and realizes exact plans on required OrbStack and
Docker Desktop cells, including main environments, storage, services, build,
protected transport, host/private/no-engine outcomes, network primitives,
platform paths, inspection, and receipts. Registry lifecycle is not a provider
responsibility.

## Public interfaces

### Ordinary runtime interruption recovery (2026-09-13)

Ordinary default-allow primaries use `unless-stopped`; restricted primaries and
setup helpers retain disabled automatic restart. Exact legacy ordinary `no`
resources remain inspectable and local ensure upgrades their restart policy
in place after current immutable ownership and configuration validation. A
policy change never replaces a container or migrates its contained state.
Reinspect the exact immutable container after update; any mismatch fails.

The enabled Runtime Controller restores missing app-server/SSH services only
inside running imported default-allow resources. Its private pending recovery
mode preserves ordinary retained request/generation fences while prohibiting
compute start/stop on replay. Healthy app-servers are reused, old host keys are
required, and a changed published host port is refreshed from current provider
inspection. Stopped, absent, foreign, or restricted resources remain untouched.

- Provides: `IFC-BACKEND-DOCKER-PROVIDER-001`.
- Consumes: the shared backend request plus every component contract needed to
  realize the selected immutable plan.

## Detailed behavior

The storage amendment in `ADR-024` realizes workspace and Codex home either
inside the primary filesystem (default) or in independently owned volumes.
Provider records use optional volume handles and ownership only when those
resources exist; old volume-backed records remain readable. Current primary
identity and original acquisition labels are sufficient to reuse a surviving
container-local checkout. Missing primary plus container-local selection
requires a fresh source resolution and cannot adopt orphaned volumes.
Storage migration and compute replacement quiesce the exact old primary and
stream complete selected trees through Docker archive copy. Keep the old
immutable container identity recoverable until transfer succeeds; do not
persist a host archive or add a permanent data sidecar. Creation helpers are
bounded setup resources in the same project group and disappear before
readiness. Every namespace replacement retains fresh restricted admission.

1. Identify exact runtime product/version/context/API/endpoint, host OS and
   architecture, rootless/rootful daemon mode, storage driver,
   active-or-null snapshotter, path semantics, sharing, engine, network,
   runtime-security, GPU, pause, and inspection capabilities without mutating
   the runtime. Missing storage/snapshotter facts are unverifiable; they are not
   interpreted as defaults.
2. Reject any request whose exact grant or denial cannot be represented and
   observed. Never infer the current Docker context, socket, host engine, or a
   broader provider fallback; preserve inspected partial outcomes for recovery.
3. Create labeled environment-private networks, volumes, containers, images,
   builds, services, ports, helpers, and transport with stable idempotency keys;
   return provider handles plus immutable ownership receipts. Every intent,
   handle, and fact uses the canonical scope/disposition pair and the provider
   never receives the host-owned controller journal.
4. Evaluate host-engine and private-engine choices independently and realize
   all four deny/raw host-mode/private-mode combinations exactly. Host-engine omission is
   invalid; a denial is accepted only after sockets, pipes, proxies,
   credentials, and endpoints are proven absent or unreachable. `raw` requires,
   and `deny` forbids, a closed endpoint identity containing its kind and exact
   target digest. `raw` forbids a mediation binding. A `mediated` request is
   unsupported in this cut and fails before mutation. Treat the frozen initialization
   template's selected-backend raw grant as explicit authored authority, not
   as authority implied by backend selection. A strict configuration can deny
   the host engine while using the same backend.
5. For explicit raw host-engine access, preserve the exact endpoint identity from
   resolved plan through provider request and every authority observation,
   expose only that endpoint, and report administrative host authority. Never
   describe the environment as isolated while that endpoint is usable. Reject
   a dropped or mismatched identity before accepting provider success.
   Managed SSH sessions select the same default Docker endpoint as the
   primary container. A granted private engine takes precedence, raw-only
   selects the host engine, and denying both supplies no engine endpoint.
   For explicit private-engine allow,
   create environment-scoped engine storage, socket, lifecycle,
   BuildKit/buildx/Compose support, limits, and configured persistence; denial
   proves that engine unreachable. Before creation, publish the proposed
   private engine's rootless/rootful mode, storage driver, snapshotter, and
   exact privilege requirements. Reject it when any requirement exceeds the
   resolved privilege authority or changes between preflight and mutation.
6. Preserve typed macOS and Windows host path intent until provider realization;
   reject unsafe sharing, UNC, symlink, case, or permission behavior.
8. Reserve automatic host ports atomically, reject fixed-port conflicts without
   substitution, and bind every allocation receipt to its owned service.
9. For a verified restricted plan, create exactly one persistent primary
   environment container behind a trusted admission supervisor with automatic
   restart disabled. Start no project code and release no credential until a
   pinned short-lived helper has joined the final network namespace, installed
   the atomic kernel program, exited, been removed, and complete final-state
   inspection/read-back matches the expected program and current boot binding.
   A new boot or namespace, checkpoint restore, or changed governed attachment
   requires fresh admission. A provider observation outage alone preserves only
   the same independently protected admitted boot under ADR-013. There are zero persistent Spacesuit
   firewall, controller, DNS, gateway, or mediation sidecar containers.
   Use the existing direct Docker creation path and exact supervisor identity
   for the restricted primary. Its admitted lifetime does not depend on a
   Controller attachment or heartbeat; explicit stop and observed protection
   drift close it under ADR-013. Compose remains the image
   authority. Existing project/service discovery metadata and environment
   selection make Dev Containers reuse that same running primary.
10. Apply network primitives to every governed origin, inspect effective state,
   cut traffic and halt origins on observed protection drift, and return proof.
   Observation loss uses ADR-013 same-boot continuation; a live-dependent denial
   without independent protection must quiesce its governed origins. Report the
   exact shared-network-namespace setup, namespace inspection, nftables,
   IPv4/IPv6, provider-settings, event-monitoring, supervisor, setup-instance-removal,
   restart, restore, and exec/attach-tunnel capabilities. A missing or false
   required fact is unsupported or unverifiable, never a weaker fallback.
11. Carry the official Remote authenticated host-loopback byte tunnel over a
   provider exec/attach stream. Separately attach the installation Hub and
   environment to their private control network without publishing the
   app-server or restricted environment session to the host/public network.
   Neither path grants a general network route or Codex semantic authority to
   the provider.
12. Remove only exact proven-owned resources in separately authorized provider
    scopes; preserve unselected durable or replaceable scopes and all unrelated
    runtime resources. Docker provider scopes are every canonical scope except
    the host-owned `controller-journal`.
13. Apply the supported resolved runtime-security intent exactly: privileged state,
    no-new-privileges, ordered-set Linux capability add/drop, qualified
    runtime-default or explicitly acknowledged unconfined seccomp, user
    namespace, host namespaces, and the dedicated SYS_PTRACE debugging switch.
    `SYS_PTRACE` and `ALL` are invalid in the generic capability-add list.
    Inspect each realized value; mismatch or unverifiability prevents readiness.
14. Treat omitted runtime privilege settings as the compiled restrictive
    baseline (`privileged=false`, `noNewPrivileges=true`, drop `ALL`, add none,
    qualified runtime-default seccomp, runtime-default user namespace, no host
    namespace, SYS_PTRACE disabled). New development containers use Moby's
    default seccomp policy at `245180c51918481c0525424b3ee025d2b435d46c` plus
    `clone`, `unshare`, `mount`, `umount2`, and `pivot_root`, allowing Codex's
    inner Workspace sandbox while retaining the outer boundaries. Bind and
    inspect this policy through the existing custom-profile digest. Reject
    other custom profiles before mutation. Helpers and private engines retain
    their existing policies. Ordinary reconnect preserves an otherwise
    unchanged retained Docker-default container; a changed creation default
    does not itself authorize replacement or prevent reuse.
15. Omission or explicit denial is no GPU. On Windows Docker Desktop, accept
    only explicit NVIDIA grants after discovery confirms the NVIDIA runtime.
    Render the exact all-or-specific device selection and requested function
    set through Docker's GPU request, then inspect driver, count/device IDs,
    capabilities, options, and absence of extra requests before readiness.
    AMD, Intel, macOS, and unavailable runtime selections fail before project
    mutation or credential release. A host start failure caused by absent
    hardware remains a visible provider failure and is never treated as
    successful realization.

## Data contracts

- Schemas: Docker provider bundle plus consumed shared contracts.
- Events: provider progress and receipts join the host operation journal; human
  CLI output is never parsed as the stable contract when structured output exists.

## Error handling

- Stable `DKR_*` codes classify runtime, capability, engine denial, partial
  realization, path, and ownership failure.
- Provider retries use stable idempotency keys and inspect before repetition.

## Failure modes and recovery

- What can go wrong: runtime restart, partial create, label conflict, port race,
  daemon-mode/storage-driver/snapshotter drift, runtime-security or GPU
  mismatch, private-engine crash, registry failure, or rule loss.
- Detection: structured provider inspection, ownership/nonce comparison,
  process/endpoint probes, storage and network facts, and resource inventories.
- Recovery/fallback: reconcile exact owned resources or block. Do not switch
  runtime, engine choice, network mechanism, or path mapping silently.
- Idempotency/consistency: stable names are display only; IDs, nonces, labels,
  receipts, and inspection make create/reconcile/remove convergent.

## Security considerations

- Threats: host socket smuggling, fake mediation, pre-admission execution,
  helper persistence, automatic restart, namespace replacement, checkpoint
  restore, late attachment, protocol-tunnel widening, ambient
  privileged/capability/namespace broadening, disguised SYS_PTRACE, seccomp disablement, GPU widening, writable
  mount, ungoverned descendant network, forged label, secret layer, and cleanup
  overreach.
- Mitigations: explicit hierarchy, preflight, negative probes, typed paths,
  outside enforcement, opaque secrets, exact ownership, and authority reporting.
  Strict host-engine denial covers every governed origin and every equivalent
  socket, named-pipe, TCP endpoint, vsock path, runtime API, proxy, endpoint
  credential, environment indirection, and alternate control path.
- The owner-approved development profile exposes five additional kernel calls
  for inner namespaces and mounts. It grants no host capability, host namespace,
  socket or mount; retain dropped capabilities and no-new-privileges for the
  baseline. Verify workspace writes and outside-write denial using actual Codex,
  and replay default-deny networking with this exact profile.

## Observability

- Logs: runtime facts, provider request IDs, owned resource IDs, phase timings,
  engine choice, daemon/storage/snapshotter identity, safe runtime-security and
  GPU verdicts, policy verdict, and errors without secrets, custom seccomp
  content, raw device identities, or file contents.
- Metrics: create/attach/status/reconnect, CPU/memory/storage, port allocation,
  engine health, and cleanup residue.
- Traces: provider request links plan, component inputs, runtime facts, receipts,
  inspection, probes, and outcome.

## Test hooks

- Deterministic clock/time: injected provider timeout and health clocks.
- Seeded randomness/stable IDs: collision-controlled IDs, ports, names, and subnets.
- Fakes/stubs for external dependencies: structured CLI/API fixtures for unit
  tests; acceptance uses each real required runtime cell and failure injection.
