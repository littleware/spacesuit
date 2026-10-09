---
id: TC-SEC-PLATFORM-004
aliases: []
type: testcase
title: Preserve protected remote control during observation loss and halt on drift
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-09'
level: security
verifies: [CTRL-SEC-004, FR-HOST-CONTROL-002-LIFECYCLE, FR-HOST-CONTROL-004-DURABILITY, FR-NETWORK-CONTROL-004-HEALTH, NFR-PLATFORM-REL-001, NFR-PLATFORM-SEC-001]
spec_refs: [SPEC-CODEX-001-SESSION, SPEC-HOST-CONTROL-001-OPERATIONS, SPEC-NETWORK-CONTROL-001-ENFORCEMENT]
use_case_refs: [UC-OPEN-001, UC-RECOVERY-001]
automated_by: []
---

# Protected continuation and complete halt on observed drift

## Preconditions

Run on each required Docker and Kubernetes cell with an active real credential-bearing
Codex task, durable dirty workspace and applicable service, build, private-engine,
registry and external-target origins. Independently inspect every origin. Control
faults can interrupt Controller/API/engine/inspection, policy services and transports
or alter rules, bindings and authority. Allowed and forbidden IPv4/IPv6/raw-protocol
streams have reachable positive controls and independent external observation.

## Steps

1. Lose each observation component independently while the admitted boot edits/tests.
   Keep a required real control transport reachable. Exchange chat, steer, interrupt,
   disconnect and authenticate again with existing credentials to that exact boot.
   Inspect a distinguishable edit, independent test and unchanged upstream thread.
2. Race new boots, new credential delivery, projection and authority changes against
   observation loss; refuse them. Exercise ordinary existing upstream auth refresh
   through an already granted live file/route. Try reconnect to a different or unknown
   boot using a stale capability, IP, label or receipt; reject it.
3. Stop each gateway/resolver/transport and the Hub separately. Its routes become
   unavailable without broader fallback. Verify unaffected control routes and denials.
   Restore the dependency and observe automatic recovery without restarting the
   agent, duplicating a turn or replaying uncertain input.
4. Restore observation with unchanged program, authority, namespace and boot. Return
   to healthy without stopping work. Missing events or provider restart alone cannot
   be reported as a changed boot. Deliberately replace a boot: it starts closed.
5. Alter installed rules while a real allowed stream is already open. Verify drop-all
   cuts that stream and new traffic and the workload stops normally. Repeat for a
   changed namespace, route, attachment, product-control publication, raw engine
   endpoint, enforcement-admin capability, ungoverned origin and other bypass authority.
6. Where complete pause is supported, verify every origin paused independently.
   Make one child resist pause; require stop. Make halt or cutoff unverifiable;
   require critical-uncontained and bounded visible retries with no containment claim.
7. Restore health without repairing drift, then change the plan: neither is recovery.
   Restore exact unchanged state and compare current read-back while every origin
   remains independently proven halted. Only passing recovery permits resume.
8. Restart/restore/recreate the namespace and suppress provider events. Race work and
   credentials against fresh admission; a historical nonce/receipt never opens it.
   On Docker prove setup helper exit/removal; on Kubernetes prove current exact
   engine/namespace binding and protected policy readiness. Run no launch probes.
9. For a claimed denial that depends on a live component without qualified independent
   protection, fail that component and require complete quiescence, not continuation.

## Expected results

- Observation loss retains installed policy, admitted work and authenticated same-boot
  remote control. Status is degraded with historical proof; new authority is blocked.
- A down communication transport is reported unavailable. Restored transport recovers
  automatically without agent restart, fallback grants or uncertain request replay.
- Observed drift cuts open/new traffic and halts every origin. Unproven containment
  remains critical. A discovered bypass is never adopted as an intentional grant.
- Durable workspace, history, credentials and other declared scopes remain intact.
- Every new boot has fresh closed admission; drift recovery requires unchanged intent,
  stabilized health and exact installed-state inspection. No packet-probe gate exists.

## Test data

Backend fault matrix, real client interactions, continuous traffic and positive
controls, generation/nonce mismatches, pause/stop variants and durable byte sentinels.

## Evidence / observability

Concise binding and gate transitions, real edit/test and client outcomes, independently
observed traffic cutoff and origin halt, recovery comparisons and durable-scope hashes.
No raw transcript, credentials, user content or bulk packet corpus is retained.
