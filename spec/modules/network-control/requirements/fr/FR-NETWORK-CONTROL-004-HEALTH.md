---
id: FR-NETWORK-CONTROL-004-HEALTH
aliases: []
type: fr
title: Preserve admitted work and remote control during observation loss
status: draft
module: network-control
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-10-09'
derived_from: [HLR-PLATFORM-003, HLR-PLATFORM-005]
depends_on: []
applies_nfr: [NFR-PLATFORM-REL-001, NFR-PLATFORM-SEC-001]
---

# Enforcement observation, continuation and recovery

## Requirement statement

The system SHALL preserve independently enforced kernel policy, admitted work and
authenticated remote control of the same boot during Controller, engine, API or
health-observation loss on Docker and Kubernetes. It SHALL block new boots, new
credential delivery and authority changes while observation is unavailable. Observed
protection drift SHALL cut existing and new traffic and quiesce all governed origins
without deleting durable state, as defined in ADR-013.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Observation loss preserves useful remote control
```gherkin
Given an admitted Docker or Kubernetes boot has independently enforced policy
When Controller engine API or health observation is lost while the control transport remains reachable
Then state is degraded and admitted work and allowed traffic continue under existing grants
And chat steer interrupt and authenticated reconnect to that exact boot remain available
And new boots new credential delivery and changes to authority are refused
And the prior verification is historical and never presented as fresh proof
```

### AC-2: Observation recovery preserves the running boot
```gherkin
Given a degraded boot remains running
When observation returns with the same boot identity authority and matching installed program
Then state becomes healthy without restarting the agent or replaying uncertain work
And no packet probes run in admission or recovery
```

### AC-3: Drift cuts already open connections
```gherkin
Given governed work has open connections
When actual rule identity namespace or authority drift is observed
Then drop-all cuts existing and new traffic and every governed origin is paused or stopped
And attachments and credential delivery remain closed until unchanged-plan recovery passes
And failed or unverified cutoff or complete halt is critical-uncontained with bounded visible retry
And durable state remains intact
```

### AC-4: Service loss never broadens traffic
```gherkin
Given hostname traffic can leave only through its bound gateway and resolver
When either service or its transport becomes unavailable
Then its routes become unavailable with no direct or broader fallback
And independent routes and kernel denials remain enforced
And restored service is rebound and verified automatically without restarting the admitted agent
```

### AC-5: Continuation is bound to the admitted boot
```gherkin
Given a client holds authority for one admitted environment plan namespace and boot
When it reconnects while observation is unavailable
Then existing control authentication proves that exact binding before granting access
And unavailable transport or required provider verification refuses reconnection until it recovers
And a replaced unknown or differently owned boot cannot inherit the old admission
And ordinary child work inside the admitted boundary does not count as a new boot
```

### AC-6: Fresh boots and drift recovery stay closed
```gherkin
Given a namespace or boot is new or compute has stopped after protection drift
When launch or recovery runs
Then credentials and execution remain closed until exact ownership authority service identity and installed-state comparison pass
And Docker also proves installer removal and binds a fresh supervisor nonce
And only the unchanged plan can be restored as recovery
```

### AC-7: Qualification proves independent protection
```gherkin
Given real work and continuous allowed and forbidden traffic on each backend
When each observation component fails or restarts and each protection is deliberately changed
Then loss cases preserve policy and same-boot remote control with no new authority
And drift cases cut open streams and stop all origins
And a live-dependent denial without independent protection follows quiescence on dependency loss
```

### AC-8: Local retained restart under unchanged intent
```gherkin
Given a previously admitted owned restricted environment is stopped and its configuration and accepted intent are unchanged
When local spacesuit launch re-observes the exact retained environment and network
Then new report and backend-observation timestamps alone do not reject the retained resource identity
And the workspace and Codex history are preserved
And the old admission is never reused and work remains closed until fresh namespace-bound services helper removal and installed-state comparison pass
And changed immutable intent crossed ownership or an unexpected network member fails before workload or credential admission
```

## Data requirements

Inputs bind the immutable plan, environment, boot/nonce, namespace, kernel program,
complete origin inventory, policy service identities and existing control authority.
The degraded record retains the last verified admission with its original time and
explicitly limited gates. A new observation time cannot refresh historical proof.
Same-boot reconnect uses existing authenticated control identity; a cached label,
IP address or admission receipt alone is insufficient.

Outputs distinguish observation loss, unavailable routes and observed drift. Halt
observations require independent typed per-origin proof; an unverified origin carries
no proof. Recovery binds stabilized health and exact installed-state inspection under
the unchanged plan. Existing upstream credential refresh through an already granted
live file or route is ordinary use; a new source or projection is new delivery.

## Error handling

- Observation loss reports degraded, blocks new authority and retries observation.
- `NET_ENFORCEMENT_UNHEALTHY` distinguishes unavailable service from observed drift
  in its bounded facts; it never turns a missing response into proof of drift.
- `NET_ADMISSION_BINDING_STALE` refuses unknown or replacement boot admission.
- `NET_SETUP_HELPER_UNVERIFIABLE` keeps a new boot closed. `NET_PRODUCT_CONTROL_PUBLISHED`
  on a running boot is authority drift. `NET_HOST_POLICY_SERVICE_UNHEALTHY` closes new
  admission and makes that service's routes unavailable without stopping the admitted boot.
- `NET_QUIESCE_UNPROVEN` keeps the critical condition and forbids resume.
- A changed plan is new admission. No fallback route, credential or backend is allowed.

## Edge cases to test

Test Controller exit, API partition, engine exit, inspector loss, policy-service loss
and restoration while a real agent edits/tests. Test chat, steer, interrupt and fresh
authenticated transport to the same boot, unavailable transport recovery, stale
capability/replaced-boot rejection, duplicate uncertain requests, continuous forbidden
IPv4/IPv6 traffic, drift on open streams, incomplete halt and exact-plan recovery.

## Observability evidence

Record concise identities, historical verification time, dependency/gate transitions,
real client outcomes, installed-state comparison and independent cutoff/halt facts.
Packet results belong to setup and automated qualification, never per-launch probes.

## Open questions

- None.
