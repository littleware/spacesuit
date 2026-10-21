---
id: HLR-PLATFORM-005
aliases: []
type: hlr
title: Operate persistent interactive headless and concurrent environments safely
status: active
module: platform
owners: ['@emyhrer']
priority: must
created: '2026-07-20'
updated: '2026-10-20'
---

# HLR-PLATFORM-005: Operate persistent interactive headless and concurrent environments safely

## Outcome

Interactive sessions, headless runs, and concurrent independent environments
share one recoverable environment model. Users can understand, reconnect,
repair, reset, export, update, and remove product-owned state without silent
work loss or effects on unrelated resources. Explicitly authorized destructive
actions and failures outside the stated trust and durability model remain
bounded exceptions.

## Scope

- In scope: immutable identities, ownership records, locks, lifecycle
  journals, reconciliation, retention scopes, diagnostics, stable machine
  output, cancellation, and owned-only cleanup.
- In scope: multiple independent top-level environments running together.
- Out of scope: recursive Spacesuit-managed environments, a general workflow
  language, reusable worker pools, a required background daemon, or unowned
  resource cleanup.

## Success metrics

- Create, start, stop, reconnect, reconcile, reset, export, remove, and garbage
  collection remain idempotent under the ratified failure-injection matrix.
- No tested crash, restart, or concurrent operation causes
  unowned deletion, cross-environment access, or silent durable-work loss.
- Machine-facing commands preserve versioned schemas, payload-only stdout, and
  stable exit behavior.

## Stakeholders

- Developers returning to persistent environments.
- Automation authors using headless runs and independent environments.
- Operators diagnosing failures and reclaiming owned resources.

## High-level acceptance criteria

```gherkin
Given a persistent environment contains uncommitted managed-workspace changes
When the controller or backend fails during a lifecycle operation and the host later restarts
Then Spacesuit reports the interrupted state and reconciles or offers a safe recovery action
And the workspace remains recoverable
And cleanup does not select any resource whose ownership cannot be proven
```

## Notes / assumptions

- Workspace, credentials, caches, Codex state, engine data, and compute are
  distinct retention scopes. Agent-managed Kubernetes clusters and registries are not
  Spacesuit environment-retention scopes.
- A disposable feasibility experiment does not become production state or a
  supported backend without a later explicit decision.
