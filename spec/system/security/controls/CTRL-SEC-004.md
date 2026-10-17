---
id: CTRL-SEC-004
aliases: []
type: security-control
title: Preserve protected work and remote control during observation loss
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-09'
satisfies_nfrs: [NFR-PLATFORM-REL-001, NFR-PLATFORM-SEC-001]
compliance: []
scope: system
---

# Enforcement continuation and drift response

## Control intent

Preserve protected admitted work and remote control during observation loss on both
backends. Cut traffic and stop on observed protection drift without deleting durable
state or overstating current verification.

## Implementation guidance

- Qualify workload-inaccessible independent kernel enforcement before admission.
  Controller, inspector and health-channel liveness cannot be required to keep its
  denials active. Failed gateway/resolver routes remain unavailable without fallback.
- Under observation loss, retain admitted work and authenticated same-boot chat,
  steer, interrupt and reconnect. Refuse new boots, credential delivery and authority
  changes. Reconnection proves the exact admitted boot under existing control authority.
  An old receipt cannot admit a replacement or unknown identity.
- Report degraded with explicitly historical proof. Reconcile matching live state to
  healthy without agent restart or request replay. Restore unavailable transport using
  its existing authenticated route. Hub outage affects Radio only.
- Observed rule, identity, namespace or authority drift installs drop-all that cuts
  old and new connections, closes every gate, disconnects clients and halts all origins.
  Complete verified pause is permitted; otherwise stop. Failed or unverified cutoff
  or halt is critical-uncontained with bounded visible retry.
- A claimed live-dependent denial without independent protection must quiesce on
  dependency loss; it cannot assume the continuation rule applies.
- Preserve durable scopes. Every new boot starts closed. Recovery from drift requires
  complete halt proof, unchanged plan, stabilized health and matching installed-state
  inspection; packet probes are qualification checks, not recovery steps.

## Verification

Execute TC-SEC-PLATFORM-004 and WP-026 K12/K19/K31/K35 with real remote clients on
Docker and Kubernetes, independently injecting observation loss and protection drift.

## Evidence

Concise binding, gate, remote-control, traffic, halt and recovery observations plus
durable-scope comparisons. Record unavailable transport separately from policy denial.
