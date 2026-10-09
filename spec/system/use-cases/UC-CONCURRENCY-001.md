---
id: UC-CONCURRENCY-001
aliases: []
type: use-case
title: Run independent revisions concurrently
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-10-09'
modules_involved:
- backend-docker
- codex
- configuration-policy
- environment
- host-control
- kubernetes-targets
- network-control
- projections
- workspace
supports: [HLR-PLATFORM-001, HLR-PLATFORM-003, HLR-PLATFORM-004, HLR-PLATFORM-005]
---

# UC-CONCURRENCY-001: Run independent revisions concurrently

## Journey overview

A developer runs multiple revisions concurrently. Each is an independent
top-level environment with collision-free identities, ports, networks,
workspaces, credentials, services, engines, external-target boundaries, and
state unless an environment record references a named, active leaf grant under
the hierarchical sharing capability. Reusable workers and their lease/reset
lifecycle are outside the current product cut.

## Sequence diagram
```mermaid
sequenceDiagram
  participant U as Developer or automation
  participant H as host-control
  participant P as configuration-policy
  participant B as Selected backend
  U->>H: Start independently identified revisions
  H->>H: Allocate immutable IDs, locks, ports, and subnets
  H->>P: Resolve one plan per top-level environment
  H->>B: Create independent owned resources
  B-->>H: Readiness, receipts, and installed-state comparison
  H-->>U: Independent environment identities and readiness
  U->>H: Complete, stop, or remove one environment
  H->>B: Preserve or clean only its exact owned state
```

## Steps

1. Allocate stable project, environment, session, run, resource, port, and
   subnet identities under the correct locks.
2. Acquire each configured ref into its own managed workspace and compile its
   capability plan independently.
3. Materialize private state and resources. Named active sharing-leaf
   references and independent host/engine/external-target capability grants remain
   visible exceptions rather than accidental crossings; disabled ancestors
   make their sharing descendants inert.
4. Run at least two environments together and prove every owned container,
   workspace, network, engine resource, receipt, and controller operation
   remains environment-specific.
5. Stop and remove either environment through exact ownership authorization;
   prove the other remains running and unchanged, then clean the second.
6. Return stable structured results for each top-level run.

Official Codex subagents and ordinary subordinate workloads remain inside one
environment's effective boundary. V1 provides no command, configuration, grant
inheritance, result graph, or credential propagation for an environment to
create another Spacesuit-managed environment.

## E2E scenario
```gherkin
Given two revisions of one project use distinct Spacesuit environments
When interactive sessions and headless runs execute concurrently
Then each top-level environment has independent owned resources and durable state
And an active named sharing-leaf reference is the only permitted sharing crossing
And stopping or removing either environment leaves the other unchanged
And final ownership-authorized cleanup leaves no resources owned by either test identity
And no recursive managed environment is created
```

## Metrics / SLIs

- Concurrency stress observes zero unintended workspace, credential, route,
  port, service, engine, external-target boundary, registry, cache, or state crossings.
- Removing one independently owned environment never selects or alters the
  other environment's resources, state, or control records.
- Final cleanup leaves no resources owned by either test identity.
