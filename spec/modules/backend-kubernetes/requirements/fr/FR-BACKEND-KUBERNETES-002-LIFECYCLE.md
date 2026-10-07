---
id: FR-BACKEND-KUBERNETES-002-LIFECYCLE
aliases: []
type: fr
title: Realize the existing Controller lifecycle on Pods and claims
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-06'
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
```

## Data, errors and evidence

Validate K04-K07, K11-K13, K18-K21, K27 and K30. Evidence compares RuntimeId, project/environment IDs, generations, Kubernetes UIDs, claim UIDs and synthetic data digests.
Use the closed inputs/errors in IFC-BACKEND-KUBERNETES-PROVIDER-001.
Individual I/O is bounded; retry does not authorize another target, broaden
policy or erase uncertainty. SPEC-BACKEND-KUBERNETES-001-HOSTING supplies the
exact operational rules and WP-026 acceptance.md supplies executable procedures.
