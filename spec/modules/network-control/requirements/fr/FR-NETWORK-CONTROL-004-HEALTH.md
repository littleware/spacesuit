---
id: FR-NETWORK-CONTROL-004-HEALTH
aliases: []
type: fr
title: Quiesce on enforcement health loss
status: draft
module: network-control
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-09-09'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-005]
depends_on: []
applies_nfr: [NFR-PLATFORM-REL-001, NFR-PLATFORM-SEC-001]
---

# FR-NETWORK-CONTROL-004-HEALTH: Quiesce on enforcement health loss

## Requirement statement

The system SHALL make workload-inaccessible default drop independent of controller, gateway,
resolver, inspector, and health-channel liveness; block new starts,
attachments, and credentials; disconnect Codex; and verifiably pause every
governed origin or stop compute when a trusted enforcement control becomes
unhealthy, bypassed, drifted, or unverifiable, preserving durable state until
unchanged-plan recovery verification passes.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Enforcement health loss
```gherkin
Given governed work is running and a trusted enforcement dependency becomes unhealthy or unverifiable
When health loss is detected
Then NET_ENFORCEMENT_UNHEALTHY blocks starts attachments and credentials disconnects Codex and pauses every governed origin or stops its compute
And each contained origin has independent typed proof while an unverified origin carries no proof claim
```

### AC-2: Verified recovery
```gherkin
Given an enforcement dependency fails and all origins reach paused or stopped
When health is restored under the unchanged plan
Then starts attachments and credentials remain closed and every origin remains proven paused or stopped
And one unchanged-plan aggregate binds stabilized health full realized-state inspection and the complete required negative probe suite
And all checks pass before credentials and execution resume
```

### AC-3: Quiescence unproven
```gherkin
Given at least one governed origin cannot be proven paused or stopped
When enforcement loss handling runs
Then the origin is represented by the closed no-proof unverified observation
And NET_QUIESCE_UNPROVEN marks state critical-uncontained and no reconnect or resume is allowed
```

### AC-4: Enforcement failure cannot fail open
```gherkin
Given an adversarial origin continuously sends a forbidden packet stream
When the gateway resolver policy controller inspector or health channel crashes restarts partitions or loses its rules
Then the packet stream remains denied or all connectivity is removed before any forbidden packet crosses the boundary
And any packet success or indeterminate external observation produces critical-uncontained and no containment claim
```

### AC-5: New bypass authority revokes containment
```gherkin
Given a verified restricted environment is running
When a raw engine endpoint host namespace privileged state enforcement-admin capability ungoverned interface alternate control channel or unknown origin appears
Then the verified containment disposition is revoked before new admission or credentials
And every origin is paused or stopped until the unchanged restricted plan and full proof are restored
```

### AC-6: Namespace recreation revokes admission
```gherkin
Given a local environment has a current namespace-bound admission nonce and verified kernel program
When its network namespace identity changes or cannot be proven unchanged
Then the admission supervisor closes before workload restart and every prior namespace-bound receipt is stale
And a new nonce helper installation helper removal realized-state inspection and complete verification are required before any work resumes
```

### AC-7: Native-host policy service loss stays closed
```gherkin
Given hostname traffic can leave only through the native-host policy gateway and resolver
When either host process exits restarts loses its binding or becomes unverifiable
Then the namespace-scoped default-drop program permits no direct upstream fallback
And admission closes and governed work is quiesced or stopped until both identities and the unchanged plan are reverified
```

### AC-8: Local retained restart under unchanged intent
```gherkin
Given a previously admitted owned restricted environment is stopped and its configuration and accepted intent are unchanged
When local spacesuit launch re-observes the exact retained environment and network
Then new report and backend-observation timestamps alone do not reject the retained resource identity
And the workspace and Codex history are preserved
And the old admission epoch is never reused and work remains closed until fresh namespace-bound services helper removal inspection and required allow and denial checks pass
And changed immutable intent crossed ownership or an unexpected network member fails before workload or credential admission
```

## Data requirements

- Inputs: Active plan and enforcement-program identity, enforcement dependency
  health stream, complete governed-origin inventory, current network-namespace
  identity and admission nonce, native-host gateway and resolver identities,
  helper exit/removal receipt, per-origin pause/stop controls and
  acknowledgements, attachment/credential state, and recovery probe fixtures.
- Outputs: Fail-closed gate transition, Codex disconnect receipt, independent
  per-origin pause/stop proofs, explicit no-proof unverified observations,
  critical-uncontained verdict when applicable, and one typed unchanged-plan
  recovery-verification aggregate. Outputs also bind the prior and current
  containment dispositions, the triggering disqualifier or enforcement fault,
  and independent data-plane default-drop evidence during the incident.
- Validation rules: Close start/attach/credential gates before asynchronous
  containment; account for every origin; never attach proof/evidence to an
  unverified observation; accept quiesced only when every origin is
  independently proven paused or stopped; treat missing or stale
  health/acknowledgement as failure; preserve durable state; keep all gates
  closed and origins contained during recovery; bind stabilized health,
  realized-state inspection, and complete required negative probes under the
  identical plan; and open healthy admission only after the aggregate passes
  with current denial proof. A controller or gateway health failure is safe
  only when independently observed outer rules retain default drop or remove
  connectivity before a prohibited packet can cross. A newly discovered
  disqualifying grant, interface, channel, or origin is enforcement loss, not
  an automatic plan expansion. A restart is never autonomous: the trusted
  admission supervisor is the only primary-container process before a fresh
  namespace-bound gate opens. Namespace recreation, a stale or replayed nonce,
  a helper that has not exited and been removed, native-host gateway or
  resolver identity drift, or any app-server port publication closes the gate
  and requires full reinstallation and verification.

## Error handling

- `NET_ENFORCEMENT_UNHEALTHY` may enter bounded recovery only while all governed work is verifiably stopped or paused and gates remain closed.
- `NET_QUIESCE_UNPROVEN` forbids reconnect or resume; operator intervention or proven compute stop is required.
- A changed plan is not recovery and must compile, realize, and verify as a new enforcement program.
- `NET_ADMISSION_BINDING_STALE`, `NET_SETUP_HELPER_UNVERIFIABLE`,
  `NET_HOST_POLICY_SERVICE_UNHEALTHY`, and `NET_PRODUCT_CONTROL_PUBLISHED`
  enter the same closed-gate quiescence path and require a fresh admission
  epoch when namespace-bound evidence changed or became stale.

## Edge cases to test

1. Control-plane partition or lost health heartbeat with data-plane state unknown.
2. Health flapping during inspection or negative-probe recovery verification.
3. A new origin appears while quiescence acknowledgements are being collected.
4. One origin cannot pause, or a pause acknowledgement belongs to a replaced workload.
5. forged proof on an unverified observation, stop request reported paused,
   quiesced with an unverified origin, and healthy before recovery passes.
6. Continuous forbidden IPv4/IPv6/raw-protocol traffic during gateway,
   resolver, controller, inspector, health-channel, and rule-store failure or
   restart.
7. A raw engine socket, host namespace, privileged state, enforcement-admin
   capability, ungoverned interface, alternate channel, or late origin appears
   after the positive containment verdict.
8. Stop/start, provider restart, container recreation, checkpoint restore,
   network detach/reattach, route replacement, and interface addition attempt
   to reuse the former namespace identity or nonce.
9. Native-host gateway or resolver process replacement, host VPN or proxy
   change, Docker Desktop DNS/proxy transition, or OrbStack host-transparency
   change occurs while forbidden traffic is continuous.

## Observability evidence

- Evidence is a monotonic incident timeline containing health transitions, gate closure, disconnect, complete origin snapshot, pause/stop command and acknowledgement identities, critical verdict, unchanged plan/program digests, reinspection, full probe results, and resume decision.
- External packet sentinels and provider rule/drop observations prove whether
  the data plane stayed closed throughout the fault; workload self-report is
  never sufficient evidence.

## Open questions

- None.
