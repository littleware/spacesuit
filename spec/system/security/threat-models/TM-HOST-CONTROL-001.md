---
id: TM-HOST-CONTROL-001
aliases: []
type: threat-model
title: Prepared project and lifecycle authority
status: review
module: host-control
owners: ['@emyhrer']
created: '2026-09-26'
updated: '2026-09-29'
interfaces: [IFC-HOST-CONTROL-RUNTIME-002, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-BACKEND-DOCKER-PROVIDER-001]
data_assets: ['selected private project inputs', 'owned resource records', 'workspace and Codex history', 'Hub session credentials']
---

# Authority retained by the move

The approved change moves selected launch inputs and lifecycle ownership to the
existing Controller. It does not broaden the Hub's engine authority or the
workload's access to Controller state. Selected live RW auth deliberately grants
write access to that file; it grants no access to the rest of the host Codex home.

| Threat | Existing boundary to preserve |
| --- | --- |
| A Hub/provider request injects engine policy | Closed authenticated runtime requests select registered identities; only the private admin path accepts prepared project inputs. |
| Input delivery escapes its target or exposes a secret | Reuse projection validation, exact target claims, private permissions and safe atomic file installation; credentials are excluded from diagnostics and public receipts. |
| A stale or interrupted operation mutates another environment | Existing journal and immutable ownership proofs bind inspection and effects to the selected environment. A failed observation is not proof of absence. |
| Auth sharing grants more host authority than selected | Bind only the selected auth file with explicit live/copy semantics; preserve RO/RW mode and host source on cleanup. |
| Controller downloads malicious or incomplete runtime content | Retrieve only official releases over verified HTTPS and validate the complete package before publication. Ordinary outbound connectivity adds no listener, published port or workload access to the Controller. |
| An interrupted updater races its replacement | Every managed writer holds the same exclusive package lock across inspection/publication; compare the exact recorded intent and package, retain quiescence checks and report unverifiable contents. |
| The optional builder reaches runtime secrets or becomes a lifecycle owner | Its owner-approved engine credential is trusted host-level authority. Accept closed immutable build inputs only, with no Controller, workspace, Codex home, auth, pairing or lifecycle mounts. |
| An idle sample misses concurrent work | Require a qualified atomic drain covering turns and direct/background commands. Unsupported behavior defers without a signal; timers never authorize interruption. |
| Cleanup changes another owner's image | Verify official digest and exact parent/recipe provenance, bound retention, and remove only precisely labeled unused artifacts without force or global prune. |
| Strong enforcement is bypassed by moving execution | Preserve ADR-018 native enforcement and fail closed when its required authority is unavailable. |

TC-ACC-HOST-CONTROL-002 reuses the relevant security tests and a small synthetic
file canary. No new credential service, probe scheduler, cloud login campaign
or permanent evidence store is justified by this ownership transfer.
