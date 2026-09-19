---
type: feature-plan
feature_id: '023'
title: Remote restart with fresh strong-network admission
status: draft
owners: ['@emyhrer']
created: '2026-09-02'
updated: '2026-09-02'
spec_ref: spec/work-packages/023-strong-network-remote-restart/spec.md
requirements_impacted:
- HLR-PLATFORM-008
- FR-HOST-CONTROL-002-LIFECYCLE
- FR-HOST-CONTROL-009-RUNTIME-CONTROLLER
- FR-NETWORK-CONTROL-001-PROGRAM
- FR-NETWORK-CONTROL-004-HEALTH
- NFR-PLATFORM-REL-003
- NFR-PLATFORM-SEC-001
- NFR-PLATFORM-SEC-003
interfaces_touched: [IFC-HOST-CONTROL-RUNTIME-002, IFC-NETWORK-CONTROL-ENFORCEMENT-001]
risk_level: high
rollout_strategy: feature-flag
---

# Implementation plan: Remote restart with fresh strong-network admission

## Approach

This package begins only after separate owner activation. First reconcile the
native policy authority and Runtime Controller contracts around one exact
default-deny restart. Then implement the smallest closed coordination path that
reuses the existing admission pipeline and keeps the workload blocked until
fresh policy verification completes.

## Implementation sequence

1. Source-review the pinned implementation and supported provider behavior;
   record the single authority owner, private coordination contract, lifecycle
   state machine, and failure model. Amend ADR-018 and ADR-022 only as required
   to remove ambiguity without weakening either trust boundary.
2. Extend the Runtime Controller capability and request result so default-deny
   restart is advertised only when the exact native admission authority is
   reachable and generation-matched. Do not add remote creation or overrides.
3. Reuse the existing closed-start, external setup-helper, policy install,
   inspection, gateway/resolver health, negative-probe, and admission-release
   code for the exact retained environment and new namespace.
4. Reconcile Hub route quiescence before mutation and reopen the route only
   after the Runtime Controller reports a new verified admission and current
   app-server generation.
5. Test crashes and retries at every boundary, then qualify Windows Docker
   Desktop and the required macOS Docker Desktop/OrbStack cells on real hosts.

## Completion criteria

- Remote default-deny restart passes the required future journey without
  remotely creating or reconfiguring an environment.
- Every failed or uncertain admission leaves the workload stopped or gated.
- Prior network receipts and nonces are never reused after restart.
- Runtime Controller, Hub, and environment retain only their declared
  authorities and secrets.
- No speculative process, store, broker, compatibility layer, or migration
  framework is added.
- One concise package result and its owner-approved gate record the proof.

