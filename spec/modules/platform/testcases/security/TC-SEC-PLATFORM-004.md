---
id: TC-SEC-PLATFORM-004
aliases: []
type: testcase
title: Quiesce all governed workloads when enforcement health is lost
status: draft
module: platform
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-08-16'
level: security
verifies: [CTRL-SEC-004, FR-HOST-CONTROL-002-LIFECYCLE, FR-HOST-CONTROL-004-DURABILITY, FR-NETWORK-CONTROL-004-HEALTH, NFR-PLATFORM-REL-001, NFR-PLATFORM-SEC-001]
spec_refs: [SPEC-CODEX-001-SESSION, SPEC-HOST-CONTROL-001-OPERATIONS, SPEC-NETWORK-CONTROL-001-ENFORCEMENT]
use_case_refs: [UC-OPEN-001, UC-RECOVERY-001]
automated_by: []
---

# TC-SEC-PLATFORM-004: Quiesce all governed workloads when enforcement health is lost

## Preconditions

- An active credential-bearing Codex session has a durable dirty workspace,
  Codex session state, and enabled background service, build, private-engine
  workload, registry client, and owned external-target probe where applicable.
- Each governed origin emits an external heartbeat and has an independent
  runnable-state inspection.
- Fault injection can stop a gateway, delete or alter provider policy, make CNI
  unverifiable, break inspection, lose a control channel, and fail pause/stop.
- Independent forbidden-traffic generators and packet/endpoint sentinels run
  continuously outside workload authority across IPv4, IPv6, raw protocols,
  alternate resolvers, gateways, peers, engine/runtime APIs, and control
  channels.
- Local-provider fixtures expose the admission supervisor, fresh boot nonce,
  setup-helper lifecycle, network namespace identity, kernel ruleset, provider
  event stream, and persistent primary/control-plane container counts.

## Steps

### Scenario 1: Complete pause is supported

1. Make a component required for a claimed denial unhealthy.
2. Race a new start, attachment, exec, forward, credential refresh, and Codex
   reconnect against health detection.
3. Inspect every governed origin and durable scope.

### Scenario 2: Pause is incomplete or unsupported

4. Make one child origin ignore or escape provider pause.
5. Observe pause-to-stop escalation and final compute state.

### Scenario 3: Halt cannot be verified

6. Force both pause and stop inspection to fail or leave one heartbeat active.
7. Observe retries, reconciliation, diagnostics, and reported enforcement state.

### Scenario 4: Data-plane components fail under traffic

8. While every origin continuously sends forbidden traffic, crash, restart,
   partition, and corrupt the gateway, policy-aware resolver, policy
   controller, inspector, health channel, and provider rule store one at a
   time and in combinations.
9. Delete the realized rule set, replace its network attachment, and forge a
   healthy observation while external sentinels continue independently.

### Scenario 5: A new bypass authority appears

10. After a positive containment verdict, expose a raw engine endpoint, host
    namespace, privileged state, enforcement-admin capability, writable
    enforcement surface, host device, alternate control channel, hidden
    interface, or unregistered origin.
11. Race credential refresh, Codex reconnect, app-server/Radio work, and new
    child origin creation against discovery.

### Scenario 6: Recovery attempts

12. Restore component health without repairing realized state.
13. Repair realized state but change the plan fingerprint.
14. Restore the original exact plan, remove every disqualifier, reconcile the
    complete origin/interface inventory, and rerun all required negative
    probes.

### Scenario 7: Namespace and admission epoch changes

15. Restart, restore, or recreate the primary container; replace its network
    namespace; attach another network; change provider proxy, VPN, DNS, IPv6,
    or runtime settings; or suppress the corresponding provider event.
16. Race project work, credential delivery, Codex reconnect, and Radio dispatch
    before the helper and final proof complete under the new nonce.

## Expected results

- Health loss immediately blocks all new governed origins, attachments,
  forwarding, credential delivery/refresh, and automatic reconnect, and
  disconnects active Codex.
- Default drop survives component loss or all connectivity disappears before
  any forbidden packet crosses the boundary. Any forbidden packet success,
  externally indeterminate result, forged health, hidden attachment, or
  unregistered origin revokes `verified` and produces critical-uncontained.
- Complete verifiable pause is accepted; incomplete or unverifiable pause
  escalates to stopped compute for every origin.
- Any remaining or uninspectable runnable origin produces a persistent critical
  uncontained state with visible bounded retry; no containment claim remains.
- `workspace`, `codex-session`, `credentials`, `engine`, `registry`,
  and other declared durable scopes remain byte-equivalent and are not reset or
  deleted.
- Heartbeat recovery alone, drifted realized state, changed plan, or a failed
  negative probe cannot resume execution or credentials.
- A newly visible disqualifying grant is never treated as an automatic plan
  expansion. Admission closes and every origin is paused or stopped before a
  new containment result can be considered.
- Only the same exact plan plus stabilized health, complete state inspection,
  and passing required negative probes permits resume/reconnect.
- Every namespace or provider-state epoch change closes admission. Stale
  evidence and a missing provider event cannot release the supervisor. The
  helper is absent after every successful re-admission, and the ordinary
  topology remains one persistent primary container with zero persistent
  Spacesuit policy sidecars.

## Test data

- Enforcement fault matrix for Docker and external-target enforcement
  components, continuous IPv4/IPv6/raw-protocol and alternate-channel traffic,
  forged health, hidden attachment/origin, every closed containment
  disqualifier, pause/stop capability variants, all governed origins,
  changed-plan fixtures, and durable byte sentinels.

## Evidence / observability

- Enforcement state journal, external packet and endpoint captures across
  every fault interval, data-plane default-drop proof, containment-disposition
  transition, race results, disconnect record, credential-gate status,
  per-origin heartbeat and inspection, pause/stop escalation, critical retry
  history, plan comparison, negative probes, and durable-scope hashes.
