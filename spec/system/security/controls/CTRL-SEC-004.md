---
id: CTRL-SEC-004
aliases: []
type: security-control
title: Fail-closed enforcement-health quiescence
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-16'
satisfies_nfrs: [NFR-PLATFORM-REL-001, NFR-PLATFORM-SEC-001]
compliance: []
scope: system
---

# CTRL-SEC-004: Fail-closed enforcement-health quiescence

## Control intent

Stop governed execution when Spacesuit can no longer substantiate an outer
denial, without deleting durable state or overstating containment.

## Implementation guidance

- Mark enforcement unknown and block starts, attachments, exec paths,
  forwarding, credential delivery, and refresh.
- Require the outer data-plane default drop to survive gateway, resolver,
  inspector, controller, and health-channel loss. A component failure must
  remove connectivity or leave denial intact, never bypass the policy path.
  A provider unable to prove that property is unsupported for a restricted
  plan before launch.
- In the single-primary-container realization, the namespace-scoped kernel
  program keeps allowing only the now-unreachable host policy gateway when
  controller, gateway, or resolver health is lost. No helper or privileged
  daemon must remain alive for the drop path to persist.
- Disconnect active Codex and prevent automatic reconnect.
- Verifiably pause every governed workload origin only when the backend proves
  complete pause; otherwise stop compute.
- Treat an unverifiable halt as critical-uncontained and continue visible,
  bounded halt and reconciliation attempts.
- Treat discovery of a disqualifying authority, ungoverned interface, new
  origin, alternate control channel, or packet success outside the plan as
  enforcement loss. Revoke any positive containment disposition immediately.
- Treat container restart, namespace recreation, restore, provider restart,
  late attachment, VPN/proxy/DNS/IPv6 change, or missing provider event as a
  new closed-admission epoch. Stale helper or ruleset evidence cannot reopen it.
- Preserve every durable scope. Resume only under the same plan after component
  health stabilizes, realized state matches, and all required negatives pass.

## Verification

- Execute `TC-SEC-PLATFORM-004` with fault injection against every enforcement
  component and origin class.

## Evidence

- State-transition journal, data-plane fail-closed proof, admission and
  credential blocks, disconnect event, pause/stop inspection, durable-state
  hashes, retry history, containment-disposition transition, and recovery
  probe bundle.
