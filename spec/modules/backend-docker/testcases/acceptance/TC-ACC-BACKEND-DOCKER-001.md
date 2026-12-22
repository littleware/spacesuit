---
id: TC-ACC-BACKEND-DOCKER-001
aliases: []
type: testcase
title: Realize the bounded local Docker provider cut
status: draft
module: backend-docker
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-11-19'
level: acceptance
verifies: [FR-BACKEND-DOCKER-001-REALIZE, FR-BACKEND-DOCKER-002-ENGINE, FR-BACKEND-DOCKER-004-PLATFORM, NFR-PLATFORM-REL-002]
spec_refs: [SPEC-BACKEND-DOCKER-001-PROVIDER]
use_case_refs: [UC-CONCURRENCY-001, UC-KUBERNETES-001, UC-OPEN-001, UC-RECOVERY-001]
automated_by: []
---

# TC-ACC-BACKEND-DOCKER-001: Realize the bounded local Docker provider cut

Current G6 execution covers deny/raw crossed with private deny/allow, supported
runtime security, discovery, ordered cleanup, and the bounded Windows Docker
Desktop NVIDIA GPU path. Mediated host access remains deferred.

## Preconditions

- The native-Windows Docker Desktop reference cell is available with exact
  context, API, architecture, daemon mode, storage driver, snapshotter,
  path-sharing, networking, runtime-security, and storage facts.
- Plans cover the exact initialization-template selected-backend raw host
  grant, strict explicit host deny, private-engine allow and deny, and
  persistence choices.
  Internal-cluster fields are negative fixtures only.

## Steps

1. Discover exact runtime facts and reject stale, ambiguous, missing, or unsupported contexts before mutation.
2. Realize the immutable plan transactionally and compare structured receipts and inspection with requested authority.
3. Exercise all four host deny/raw by private deny/allow combinations.
   In raw mode prove only the exact selected endpoint works and the verdict is
   expanded authority. In deny mode prove all host engine paths unreachable.
   Compare engine selection in a fresh managed SSH session with direct
   execution for each combination. With raw host access only, run plain
   `docker info` over authenticated SSH and compare its daemon ID with the
   selected backend. Repeat after upgrading a retained environment. Use a
   client and project image with no Docker endpoint override.
   Compare the exact
   typed host endpoint identity in resolved plan, request, and every authority
   observation, and inject drop plus kind/digest mismatch failures.
   Repeat host deny probes from every governed origin against Unix sockets,
   Windows named pipes, TCP endpoints, vsock paths, runtime APIs, managed
   proxies, endpoint credentials, environment indirection, and alternate
   control paths.
4. Submit mediated host access and prove unsupported rejection before Docker
   mutation or credential release. Submit NVIDIA all-device and specific-device
   GPU grants with selected functions; compare exact Docker arguments and
   structured device-request inspection. Submit AMD, Intel, missing-runtime,
   and non-Windows cells and prove rejection before project mutation or
   credential release. On a host without a usable adapter, prove startup fails
   visibly and exact owned cleanup leaves no residue.
5. Run same-project revisions with identical internal names, tags, and requested ports while using different images and data.
6. Restart runtime and host, reconcile partial operations, apply every canonical
   provider scope/disposition pair, reject invalid pairs and controller-journal
   delegation, and clean only exact nonce-bound owned resources in separately
   authorized scopes.
7. Submit internal-cluster configuration and prove strict schema rejection
   before runtime discovery, mutation, or credential delivery.
8. Exercise the restrictive runtime-security baseline and every explicitly
   supported privileged, no-new-privileges, capability add/drop, seccomp,
   user-namespace, host-namespace, and SYS_PTRACE variant. Inspect exact
   realized state and reject unsupported or silently broadened combinations.
   In a normally created development container, run the qualified Codex
   Workspace sandbox: writing inside `/workspace` succeeds and writing to a
   different developer-owned directory fails. Inspect the exact qualified
   seccomp profile, drop-ALL and no-new-privileges. Replay the default-deny
   network smoke with the same profile and remove every owned fixture.
9. For each private engine allow, compare discovered and realized rootless/rootful mode, storage
   driver, snapshotter, and privilege requirements and inject drift.
10. On every required provider cell create a restricted environment behind the
    admission supervisor, install the namespace-scoped kernel policy with the
    pinned helper, and prove the helper is gone before credentials and Codex
    start. Verify one persistent primary environment container, zero persistent
    Spacesuit policy sidecars, final dropped capabilities/seccomp/devices,
    namespace identity and read-back IPv4/IPv6 rules. Independently qualify packet
    behavior outside the launch transaction and run no launch packet probes.
11. Inject helper failure, helper persistence, namespace mismatch, automatic
    restart, checkpoint restore, namespace recreation, late network attachment,
    VPN/proxy/DNS/IPv6 drift and observed authority changes. Affected new boots
    stay closed and observed drift cuts traffic and halts work. Test provider
    restart and missing Engine events separately: ADR-013 observation loss
    preserves admitted work and real same-boot remote control while new
    authority remains blocked; reconcile exact state on return.
12. Carry Radio-only app-server stdio and the authenticated host-loopback
    Remote byte tunnel over exec/attach without publishing an app-server port.
    Prove the tunnel cannot reach another port, environment, protocol, or
    general network destination.

## Expected results

- Backend selection alone grants no engine, host path, route, credential, privilege, or device.
- The generated configuration's explicit raw host grant exposes only the selected
  backend endpoint and reports host-administrative residual authority without
  an isolation claim. Strict deny starts after installed-state comparison;
  separate qualification proves every applicable host-engine path is denied.
- Every verified restricted cell has one persistent primary environment
  container and no persistent Spacesuit policy sidecar. A setup helper exists
  only during closed admission and is conclusively removed. Any unprovable
  provider behavior fails the cell instead of changing topology or weakening
  the claim.
- All enabled stack components remain environment-unique and all denied components are unreachable from every applicable origin.
- Runtime-security and private-engine facts match the resolved request
  exactly or readiness fails before project execution; unsupported platform
  cells produce stable fail-closed evidence rather than weaker settings.
- A supported GPU cell realizes only its exact NVIDIA selection and functions;
  absence of usable hardware never becomes a successful GPU claim.
- Path, port, ownership, restart, inspection, and cleanup outcomes match across every required local cell.
- Unowned and every unselected resource survive cleanup exactly as configured,
  regardless of disposition.

## Test data

- Per-cell runtime fact records, security-context matrices,
  rootless/rootful and storage/snapshotter private-engine fixtures,
  four host/private authority combinations, admission/helper/restart/restore
  and app-server tunnel fixtures, fault points, and unowned sentinels.

## Evidence / observability

- Provider receipts and inventories, requested-versus-realized
  runtime-security facts, private-engine discovery/inspection records,
  authority reports, port leases, restart traces,
  negative probes, and cleanup diffs.
