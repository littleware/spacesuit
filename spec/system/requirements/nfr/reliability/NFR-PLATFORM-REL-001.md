---
id: NFR-PLATFORM-REL-001
aliases: []
type: nfr
title: Preserve owned durable state through failure
status: draft
category: reliability
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-24'
derived_from: [HLR-PLATFORM-001, HLR-PLATFORM-004, HLR-PLATFORM-005]
applies_to:
  modules: [host-control, workspace, projections, codex, environment, network-control, backend-docker, kubernetes-targets]
  interfaces: []
compliance: []
---

# NFR-PLATFORM-REL-001: Preserve owned durable state through failure

## Requirement statement

The system SHALL make every controller-owned mutating lifecycle transition
owned, locked, journaled, idempotent, and safely reconcilable so a controller,
backend, host, or network failure does not silently lose declared durable state
or affect an unowned resource. User hooks and external-system operations have
explicit retry and compensation semantics and are never assumed idempotent.

## Applicability and scope

- Applies to environments, workspaces, copied inputs, Codex state, credentials,
  caches, services, engines, ports, networks, leases,
  updates, exports, removal, and garbage collection.
- Applies to normal operation, cancellation, partial creation, repeated
  commands, backend restart, host reboot, sleep/wake, stale leases, full disk,
  and malformed or interrupted state covered by the failure matrix.
- Does not guarantee availability of an external provider, model service,
  source repository, registry, or agent-managed Kubernetes cluster.

### Default durability contract

- An environment is persistent by default.
- The managed workspace and official Codex session state are durable by
  default across ordinary stop/start, controller restart, backend restart, and
  host restart.
- Credential material is an owned environment snapshot whose source of truth
  remains the host; it is re-synchronized according to the projection contract.
- Caches are replaceable and never part of the acknowledged-work guarantee.
- Private-engine data persists only when its enabled capability subtree
  explicitly requests persistence. Registry state is not a Spacesuit-owned
  retention scope.
- Compute resources are reconcilable rather than durable; they may be stopped
  and recreated around retained scopes.
- Storage is scope-explicit: `storage.workspace` and `storage.codex_home`
  default to `container`, with independently selectable `volume` retention.
  External deletion of a container intentionally deletes its container-local
  scopes. Configuration-driven replacement preserves the prior complete source
  until transfer succeeds; stop/start/reconnect retain both scopes.
- Reset, remove, and garbage collection name every affected scope and require
  the documented explicit destructive authorization.

## Verification approach (mandatory)

- Acceptance: the complete failure-and-recovery matrix preserves every
  configured durable scope and never modifies an unowned sentinel.
- Integration: inject termination and dependency failure at each mutating
  lifecycle boundary, then retry, inspect, reconcile, export, or remove.
- Unit/static analysis: prove state transitions, lock and lease recovery,
  ownership selection, retention decisions, and replay behavior deterministically.
- Runtime guardrails: require immutable resource identity and recorded
  ownership before mutation; require explicit confirmation for selected
  durable-data destruction.

## Evidence

- Zero unrecoverable durable-workspace loss, cross-environment state access,
  or unowned mutation across the required release matrix.
- Repeated successful and failed operations converge to the documented state
  with reviewable journal and reconciliation records.

## Notes

- Zero acknowledged workspace loss applies within the trusted host hardware,
  filesystem, and Docker-runtime storage assumptions. It excludes explicitly
  authorized reset or removal, physical device or filesystem corruption,
  malicious trusted administrators, and damage to deliberately granted
  external systems.
- Availability and recovery objectives that require elapsed-time thresholds
  are defined separately from the durability and ownership invariants.
