---
id: FR-BACKEND-KUBERNETES-006-OPERATIONS
aliases: []
type: fr
title: Recover upgrade and remove the installation safely
status: draft
module: backend-kubernetes
owners: ['@emyhrer']
created: '2026-10-06'
updated: '2026-10-11'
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

Workspace export SHALL be available only while the selected Kubernetes environment
is running. It reads that environment's owned workspace through its existing Pod
transport and writes a new local archive using the shared export receipt. A stopped
environment returns a clear error without starting compute or a helper.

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
and report that state; at the next start the closed supervisor verifies the staged
package against the Controller's digest and applies it before opening.

Compatible system upgrades preserve healthy environments. Upgrade and rollback
check declared state compatibility, refuse unsupported state without changing it,
and retain one live RuntimeId writer. Environment removal deletes its owned
environment-lifetime disk promptly through claim ownership. Explicit volume scopes
follow their selected retention. Foreign resources and unrelated inputs survive.

`spacesuit remove runtime NAME` SHALL completely uninstall the selected Spacesuit
installation after an exact preview and confirmation covering all its environments
and persistent data. Remove every installation-owned resource and node change,
verify reclaimed storage and completed cleanup, and preserve the underlying cluster
and foreign or pre-existing shared resources. Interrupted cleanup remains incomplete
and can resume by original ownership. `--retain-state` explicitly selects stopped
compute with preserved state bindings for reinstall; retention is never implicit.

## Acceptance criteria

```gherkin
Given a running Kubernetes environment with an owned workspace
When the owner exports it to a new local archive
Then the existing Pod streams the workspace and a verified export receipt is returned
And a stopped environment is refused without starting a Pod

Given a default environment with an installed tool and a saved thread
When a staged Codex update activates at observed idle
Then its Pod identity stays the same and the tool still runs
And the same thread continues using the new version

Given Kubernetes has safely released a dead node's Pod and volumes
When the Controller observes the replacement
Then the environment recovers automatically with its data and fresh admission
And no manual recovery step or uncertain-turn replay occurs

Given an installation with environments persistent data and foreign canaries
When the owner confirms complete runtime removal
Then every installation-owned resource and node change is removed
And storage reclamation finishes before success is reported
And the cluster and foreign canaries remain intact

Given the owner explicitly selects retained runtime removal
When the installation is removed and reinstalled
Then all compute stops and the original state bindings survive
And services start only after single-writer verification
```

## Data, errors and verification

K11-K13, K18-K25, K27 and K30-K32 verify recovery, updates, timing and cleanup.
No limitation statement may substitute for required persistence.
