---
id: FR-BACKEND-KUBERNETES-002-LIFECYCLE
aliases: []
type: fr
title: Realize the existing Controller lifecycle on Pods and claims
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-08'
priority: must
risk: high
derived_from: [HLR-PLATFORM-011]
applies_nfr: [NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
---

# Realize the existing Controller lifecycle on Pods and claims

## Requirement statement

The system SHALL use the existing Controller admission, inventory, journal,
quotas and operation identity for both CLI and Hub. The Kubernetes adapter
realizes selected effects; it cannot make lifecycle decisions or keep a second
checkpoint. Each environment has one primary and two independently retained
workspace/Codex claims, with at most one live writer.

Docker and Kubernetes SHALL use one implementation of the Controller service
and executable, private admin protocol, registration, prepared launch and Fresh
completion, setup sequencing, recreation and Codex update orchestration. The
CLI SHALL share command semantics, validation and result formatting through
the backend-neutral admin API. Hub and environment-session behavior remain
shared. Backends implement infrastructure effects and transport; they SHALL
NOT duplicate these shared decisions or sequences. Shared contracts remain in
core and concrete adapter selection occurs at the executable boundary.

An unedited init project SHALL complete a real task, agent sudo package install,
Docker build/run/Compose and localhost publication through the qualified private
rootless endpoint. Default container storage has logical environment lifetime on
the two claims; stop and physical Pod replacement preserve it. No absent-engine
or privileged fallback satisfies this requirement.

Register creates no environment. Launch creates or reuses; Fresh retains
create-only session occupancy. Stop leaves replicas zero and preserves claims;
start reuses them. Recreate changes compute and fences old routes. Full removal
proves exact selected absence without deleting project registration or external
inputs. Partial creation is removable with its existing creation key.
A timeout, Forbidden or failed inspection is never absence. Lost replies and
retries reconcile exact owned resources before effects.

## Acceptance criteria

```gherkin
Given a saved project and an admitted environment operation
When the API reply is lost and the Controller restarts
Then replay of the same operation settles the same selected environment
And no additional Pod identity or claim is allocated for that retry
And a new conflicting Fresh request has no effect

Given the same supported lifecycle case and injected failure at the shared boundary
When the shared Controller and service execute it with each backend
Then operation selection, conflicts, retention and uncertainty have the same meaning
And Fresh creation and update recovery pass the same behavioral assertions
And structural review finds one implementation of the shared responsibilities
```

## Data, errors and evidence

Validate K04-K07, K11-K13, K18-K21, K27, K30 and K31. K31 includes shared-code
conformance in addition to Docker regression. Evidence compares RuntimeId,
project/environment IDs, generations, Kubernetes UIDs, claim UIDs and synthetic data digests.
Use the closed inputs/errors in IFC-BACKEND-KUBERNETES-PROVIDER-001.
Individual I/O is bounded; retry does not authorize another target, broaden
policy or erase uncertainty. SPEC-BACKEND-KUBERNETES-001-HOSTING supplies the
exact operational rules and WP-026 acceptance.md supplies executable procedures.
