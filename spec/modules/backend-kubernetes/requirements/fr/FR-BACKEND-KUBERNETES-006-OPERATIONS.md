---
id: FR-BACKEND-KUBERNETES-006-OPERATIONS
aliases: []
type: fr
title: Recover upgrade and remove the installation safely
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-09'
priority: must
risk: high
derived_from: [HLR-PLATFORM-011]
applies_nfr: [NFR-PLATFORM-SEC-004, NFR-PLATFORM-REL-004, NFR-PLATFORM-OPS-005]
---

# Recovery, updates and removal

## Requirement statement

The system SHALL expose bounded, redacted readiness, lifecycle, quota, storage and
operation diagnostics. Useful readiness requires the exact admitted boot, selected
storage, SSH and one official app-server/session; Pod Ready alone is insufficient.

Kubernetes decides when a node is dead and releases its Pod and volumes. The
Controller then continues automatically with the same retained data, a new closed
Pod and fresh installed-rule read-back. Spacesuit never declares a node dead,
force-deletes or starts a second writer on a timeout. A partition with uncertain
old execution remains blocked. Recovery needs no administrator or manual launch.
Interrupted turns are visible and are never automatically replayed.

Default-mode Codex updates SHALL activate in place at observed idle: the supervisor
stops Codex, switches to the verified staged version and restarts it inside the
same Pod. Verification happens once when staged; the package survives Pod restart.
An installed tool and the same upstream thread survive activation. The default
agent can write Codex files as on Docker. Running strong environments defer updates
and report that state; the package plan governs the unresolved next-start mechanism.

Compatible system upgrades preserve healthy environments. Upgrade, rollback and
restore use declared state compatibility and coordinated quiesced backup; restore
never creates a second live RuntimeId. Environment removal deletes its owned
environment-lifetime disk promptly through claim ownership. Explicit volume scopes
follow their selected retention. Foreign resources and unrelated inputs survive.

## Acceptance criteria

```gherkin
Given a default environment with an installed tool and a saved thread
When a staged Codex update activates at observed idle
Then its Pod identity stays the same and the tool still runs
And the same thread continues using the new version

Given Kubernetes has safely released a dead node's Pod and volumes
When the Controller observes the replacement
Then the environment recovers automatically with its data and fresh admission
And no manual recovery step or uncertain-turn replay occurs
```

## Data, errors and verification

K11-K13, K18-K27 and K30-K32 verify recovery, updates, timing, backup and cleanup.
The package's entry conditions remain explicit for unresolved storage and strong
update realization. No limitation statement may substitute for required persistence.
