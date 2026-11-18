---
id: FR-HOST-CONTROL-009-RUNTIME-CONTROLLER
aliases: []
type: fr
title: Provide bounded Controller-owned environment lifecycle
status: draft
module: host-control
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-29'
updated: '2026-10-25'
derived_from: [HLR-PLATFORM-005, HLR-PLATFORM-008]
depends_on: [FR-HOST-CONTROL-002-LIFECYCLE, FR-HOST-CONTROL-003-OWNERSHIP, FR-HOST-CONTROL-004-DURABILITY]
applies_nfr: [NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
---

# Bounded runtime lifecycle authority

## Requirement statement

The Runtime Controller SHALL own the default-allow environment inventory and
management lifecycle for both native commands and the Hub as defined by
FR-HOST-CONTROL-010-RUNTIME-LAUNCH. The Hub SHALL select only authorized registered
projects/environments through IFC-HOST-CONTROL-RUNTIME-002. It SHALL NOT receive
the engine socket, arbitrary launch configuration or secret launch inputs.
Controller failure SHALL block lifecycle mutation without stopping healthy
compute or preventing otherwise healthy client attachment.

Mutations SHALL preserve immutable resource ownership, current mutation fences,
existing quota and journal semantics. Transport replay SHALL preserve operation
identity. After correcting a failed launch, the owner SHALL use ordinary launch
or removal, without a lifetime retry lockout. Unknown partial effects SHALL be
inspected before further effects; absence SHALL NOT be inferred from a timeout.

Stop/removal SHALL release selected Hub route I/O before runtime teardown without
waiting for agent work, task history, approvals or provider delivery. Full removal
SHALL remove only the selected environment and its registrations; its project
definition, unrelated environments and host live sources SHALL survive.

Docker default-deny SHALL retain native enforcement and fresh admission. Its
remote retained restart remains deferred to WP-023. Qualified Kubernetes
strong mode SHALL use Controller-owned namespace-program admission as specified
in WP-026, including runtime-only Fresh and retained start/restart, without a
native worker. All shared capability, identity and no-replay boundaries and each
provider's explicit protection-loss behavior remain mandatory. Existing bounded
service recovery SHALL restore missing registered app-server services and the
accompanying SSH service in owned running default-allow compute, never start/replace
stopped or absent compute, change configuration/authentication, or replay agent
work. Independent SSH-only recovery remains deferred.

Retained-service detection SHALL run asynchronously at the quiet cadence defined
by SPEC-HOST-CONTROL-009, selecting one environment per attempt without blocking
queued owner requests. Its read-only result SHALL be only a detection hint, never
current readiness, refreshed full verification or execution authority. A current
no-repair result SHALL require no repeated provider survey on the owner.

Ongoing security and identity monitoring SHALL remain independent of this service
detection cadence and retain its existing checks, scheduling and protection-loss
semantics. Failed service inspection SHALL NOT erase a successful security
observation. Unknown observations SHALL NOT establish absence or permission to
repair. Normal launch, connection and unfinished journal reconciliation SHALL
retain their own current checks without waiting for periodic service detection.

Only the existing owner SHALL admit recovery after full fresh read-only validation
positively establishes a missing service in eligible compute. Changed ownership,
runtime identity, pending work or lifecycle state SHALL invalidate both detection
and validation results. Each effect SHALL recheck its current target, package and
authority through the existing journal. Recovery SHALL preserve healthy services.

For a registered Radio environment, automatic recovery after host or backend
restart SHALL restore the existing chat routes to the verified serving Codex
process. A retained restart is complete only after its private SSH service and
Hub route agree with the Controller. A previously recorded, interrupted Codex
restoration SHALL finish from the verified installed package and owned compute.
Existing task identities, Slack roots and completed conversation items survive.

## Scenarios / acceptance criteria

```gherkin
Given default-allow project registration exists and no native client is running
When an authorized client launches or manages its environment
Then the Controller owns the operation and both CLI and Slack see its inventory
And Ready requires the existing authenticated session and blank conversation
```

```gherkin
Given an operation reply is lost or the Controller restarts
When the same operation is observed or delivered again
Then exact recorded resources are inspected and no unintended duplicate is created
When the owner corrects a failure and launches normally again
Then the same selected environment can proceed without an attempt lockout
```

```gherkin
Given one selected environment has running or archived agent tasks
When its owner confirms complete removal
Then selected route I/O is released and its owned resources and registrations are removed
And task completion is not a precondition and other environments remain unchanged
```

```gherkin
Given owned default-allow compute is running with missing registered client services
When lightweight detection indicates a possible failure
And full fresh validation and current effect checks establish safe service recovery
Then only those services are restored while workspace history and SSH identity survive
And stopped absent foreign or default-deny compute is not started or replaced
```

```gherkin
Given no service repair is indicated by a current lightweight observation
When the owner accepts that observation
Then no full recovery validation or repair runs and full verification is not refreshed
And ongoing security monitoring remains independently scheduled
```

## Data requirements

Inputs and non-secret capability/receipt shapes are defined by
IFC-HOST-CONTROL-RUNTIME-002. The Controller owns current registrations and its
existing intent/outcome journal. Provider facts prove exact resources; the Hub
retains authorization/routing and its private session credentials.

## Error handling

Reject unknown authority, stale mutation targets, foreign ownership and forbidden
fields. Return concrete bounded errors for unavailable inputs/runtime and uncertain
effects; normal launch/removal remains the user recovery path.

## Edge cases to test

Use TC-CON-HOST-CONTROL-002 for current authorization, ownership, strong-mode,
idempotency and service-recovery boundaries. End-to-end ownership transfer uses
the six journeys in TC-ACC-HOST-CONTROL-002.

## Observability evidence

Logs: existing `operation_id`, safe selected identities and typed result.
Metrics: `owned_resource_count` is a test assertion from existing inspection,
not a new production metric. No credentials, private paths or provider content.
