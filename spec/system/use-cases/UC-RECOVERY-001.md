---
id: UC-RECOVERY-001
aliases: []
type: use-case
title: Recover export or remove an owned environment
status: draft
owners: ['@emyhrer']
created: '2026-07-20'
updated: '2026-09-02'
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
supports: [HLR-PLATFORM-003, HLR-PLATFORM-005]
---

# UC-RECOVERY-001: Recover export or remove an owned environment

## Journey overview

After interruption or partial failure, a developer inspects the journal and
owned resources, chooses a safe reconcile, export, retry, reset, remove, or
garbage-collection action, and preserves every unselected component and every
unowned resource. Environment removal is bounded to one selected environment;
installation-wide removal is a separate, strongly acknowledged command.

## Sequence diagram
```mermaid
sequenceDiagram
  participant U as Developer
  participant H as host-control
  participant B as Selected backend
  participant W as workspace
  U->>H: Inspect failed environment
  H->>B: Observe resources without mutating
  B-->>H: Provider handles and ownership facts
  H-->>U: Journal state, exact owned set, safe actions
  U->>H: Select reconcile, export, exact scopes/components, or remove all
  H->>W: Preserve or export selected durable workspace
  H->>B: Mutate only resources with proven ownership
  H-->>U: Terminal state and evidence
```

## Steps

1. Acquire the environment lock and read the last journaled intent, receipts,
   retention policy, and immutable identity.
2. Inspect current provider resources without assuming a missing receipt means
   no mutation occurred. Classify owned, unowned, durable, ephemeral, missing,
   unexpected, and unsafe-to-decide state.
3. Present exact reconcile, retry, export, restore, reset, remove, and garbage-
   collection consequences. Environment removal accepts only `compute`,
   `workspace`, `codex-session`, and `engine`; omission selects all four for
   one project environment and never selects shared services. `remove hub` and
   `remove controller` target only their named workload. `remove all` accepts
   no selectors and names every environment plus both workloads. Destructive
   operations name every effect and refuse noninteractive execution without
   their required authorization or `--yes` confirmation.
4. Export or preserve selected workspace and other durable scopes before any
   authorized destructive step.
5. Apply idempotent controller-owned transitions only to resources with exact
   ownership proof. Full environment removal uses the Controller's independent
   administration path and does not depend on Hub availability before removing
   exact local resources. Leave an ambiguous resource untouched and report it.
6. Journal the terminal state, remaining resources, recovery result, and any
   manual action without secret values. A temporarily unavailable Hub leaves a
   bounded generation-fenced cleanup pending for exact retry.
7. After successful Hub cleanup, remove the environment's inert host lifecycle
   record. A normal removal retains shared installation state and every other
   environment record. `remove all` retains installation authentication,
   configuration, named service volumes, images, build caches, the installed
   binary, and project definitions after removing all environment records and
   both shared workloads and their now-unused system network.

Failure paths cover termination during every lifecycle step, host and backend
restart, full disk, failed builds or pulls, gateway and transport loss, malformed
state, stale locks or leases, port/subnet collisions, expired credentials,
interrupted exports, and repeated recovery attempts.

## E2E scenario
```gherkin
Given an environment operation was interrupted after an external resource may have been created
When the developer inspects and reconciles the environment
Then Spacesuit distinguishes proven owned resources from ambiguous or unowned resources
And preserves the configured durable workspace or exports it before authorized deletion
And repeated reconciliation converges to the documented state
And no ambiguous or unowned resource is modified or removed
```

## Metrics / SLIs

- Zero unowned mutation and zero silent acknowledged-workspace loss across the
  ratified failure-injection matrix.
- Every interrupted controller-owned transition has at least one documented
  safe inspection and recovery outcome.
- Diagnostic and evidence records meet the ratified local retention, size,
  redaction, and consent limits.
