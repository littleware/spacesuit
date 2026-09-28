---
id: FR-HOST-CONTROL-010-RUNTIME-LAUNCH
aliases: []
type: fr
title: Own registered launch inputs and lifecycle on the runtime
status: review
module: host-control
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-09-26'
updated: '2026-09-26'
derived_from: [HLR-PLATFORM-010, HLR-PLATFORM-008]
depends_on: [FR-HOST-CONTROL-003-OWNERSHIP, FR-HOST-CONTROL-004-DURABILITY, FR-HOST-CONTROL-009-RUNTIME-CONTROLLER]
applies_nfr: [NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-001, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
---

# Runtime-owned launch requirements

These clauses are the owner-accepted WP-024 successor for eligible default-allow
projects. They do not silently override the current native strong-mode contract.

| Clause | Required behavior |
|---|---|
| R01 Registration | With runtime management explicitly enabled, successful setup or first launch SHALL register the project automatically. An explicit registration command SHALL support zero environments. Registration alone SHALL create no workload or model turn. Disabled management SHALL create no privileged resident service. |
| R02 Publication | `project.registration.autoUpdate` SHALL default true. Native launch SHALL atomically publish its current validated configuration and selected prepared inputs before requesting a launch. False SHALL preserve an existing remote definition while applying current local inputs to that local request. Explicit registration SHALL publish regardless of the flag. No change SHALL bump a revision. A failed update SHALL preserve the complete previous definition and visibly fail the requested update; no stale-definition fallback. |
| R03 Input independence | Remote execution SHALL consume only runtime-available prepared inputs, registered live mounts and scoped credentials. It SHALL neither read an unavailable client path nor depend on a native keychain/helper/worker. Engine-accessible RO/RW mounts SHALL remain supported without a native launcher, preserving exact source/target/access and never silently becoming copies. Eligibility SHALL identify unavailable inputs. Git source overrides SHALL NOT change repository identity or execution/security policy. |
| R04 One lifecycle | The Controller SHALL own default-allow environment management for CLI and Slack, using the same operation state machine and backend effects. The CLI SHALL prepare host inputs, forward requests and connect clients without owning a default-allow lifecycle, and SHALL exit after command work. Connection to a compatible running app-server SHALL remain independent of Controller availability, registration revisions and publication success. |
| R05 Durable launch | Creation SHALL reserve exact identity/quota and durably record intent before effects. Duplicate delivery SHALL return the same operation. Recovery SHALL inspect owned resources before resuming the same effect. Uncertainty SHALL NOT allocate another environment, replay a model command or imply absence. Repeating normal launch after a reported failure SHALL request another bounded attempt against the same identity, without a lifetime retry-count or expired-deadline lockout. It SHALL use latest published configuration only for a not-yet-realized new attempt. Normal removal SHALL discard unwanted state without requiring separate user retry/cancel commands. |
| R06 Readiness | Runtime readiness SHALL require a working app-server/project registration and requested client service. Slack Ready SHALL additionally require its exact authenticated session and one blank task destination. No initial prompt SHALL accompany creation. Missing authentication SHALL be reported distinctly from compute or route readiness; an online task turn is separate evidence. |
| R07 Lifecycle and cleanup | Stop SHALL retain existing scopes and terminate unfinished work without task-completion barriers. Delete SHALL require separate owner confirmation, remove only the selected environment's owned resources and credentials, and preserve project definitions and unrelated environments. The Controller SHALL complete eligible Delete without a native worker. External compute deletion SHALL not resurrect intentionally deleted compute. |
| R08 Applied state | Running environments SHALL retain their applied inputs until an actual supported reconfiguration. Stop/start recovery SHALL preserve workspace, Codex home, thread identity and refreshed environment auth. Fresh acquisition SHALL use the configured storage modes. Missing container-local data SHALL never be reported as recovered. |
| R09 Authority | Hub requests SHALL be closed, owner-authorized and scoped to registered project/environment identities. They SHALL NOT publish configuration, select images/mounts/privileges, import credentials, or invoke arbitrary runtime commands. Controller and Hub state SHALL have separate credential domains. Administrative mutation SHALL be unavailable to workloads and provider events. |
| R10 Migration | Adoption SHALL prove exact ownership, preserve live work, transfer one writer at a durable cutover, and support interruption and rollback. Older binaries SHALL refuse unknown new state without changing it. Native records SHALL stop being lifecycle authority for migrated environments. Unmigrated strong environments SHALL retain their existing authority. |
| R11 Stage boundary | Strong networking SHALL retain current native enforcement and its failure behavior. It SHALL NOT be advertised as host-independent. Default-allow SHALL never fall back to native Fresh execution. Existing strong-mode worker support SHALL be a thin shared-lifecycle adapter, not a second implementation. |
| R12 Operability | Status SHALL distinguish unregistered, launchable, host-dependent, missing-input, authentication-required, pending, failed and uncertain conditions with bounded safe reason codes. Logs and receipts SHALL contain no credentials or private input paths/content. Uploads, queues, histories and operation durations SHALL have enforced bounds and ownership-scoped cleanup. |
| R13 Authentication mode | When Codex authentication is selected, `authentication.codex.mode` SHALL accept `live` or `copy`, defaulting to live for new environments. Live SHALL bind only the selected auth file read-write, including deliberate sharing of that source; copy SHALL preserve the existing one-way snapshot behavior. No whole Codex home, silent mode fallback, new token service or automatic remount of existing compute is permitted. Adoption SHALL preserve applied mode. Cleanup SHALL preserve host sources. |

## Scenarios

```gherkin
Given a project has definition A and autoUpdate is true
When native launch successfully publishes edited definition B
Then subsequent Slack creation uses B without accessing the native checkout
And an already running environment using A is not restarted
```

```gherkin
Given a project has definition A and autoUpdate is false
When native launch uses edited local definition B
Then that local operation applies B and Slack still uses A
When the owner explicitly registers B
Then subsequent Slack creation uses B
```

```gherkin
Given creation has durably allocated an environment and Docker performed an effect
When the Controller loses its acknowledgement and restarts
Then it inspects and settles that same owned resource before deciding another effect
And a duplicate request cannot create a second environment
```

## Observability evidence

- Logs: `operation_id`, `stage`, `reason`, with credentials and private paths
  excluded from existing operation diagnostics.
- Metrics: `operation_duration_ms` and `queue_depth` qualification measurements
  verify the existing operation deadline and queue bounds; no new metric
  service or retained evidence corpus is introduced.

For R03/R13 the amendment adds only a small canary file check covering host-to-
container changes, container-to-host writes, read-only denial and copy isolation;
use the existing contract fixture for mode/default parsing. No AWS/AKS logins,
online Codex-auth refresh or concurrent-token qualification is required.

The four WP-024 testcases map case IDs to these clauses. Record concise
observations, resource counts, identities and safe outcome codes. Use canary
credentials and synthetic projects; use real accounts only for the explicitly
selected live acceptance turn. Keep token bytes and raw transcripts out of evidence.
