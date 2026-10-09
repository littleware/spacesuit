---
id: FR-HOST-CONTROL-010-RUNTIME-LAUNCH
aliases: []
type: fr
title: Controller-owned project registration and lifecycle
status: review
module: host-control
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-09-26'
updated: '2026-10-09'
derived_from: [HLR-PLATFORM-010, HLR-PLATFORM-008]
depends_on: [FR-HOST-CONTROL-003-OWNERSHIP, FR-HOST-CONTROL-004-DURABILITY]
applies_nfr: [NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-001, NFR-PLATFORM-SEC-003, NFR-PLATFORM-PRIV-002]
---

# Controller-owned project registration and lifecycle

| Required behavior | Contract |
| --- | --- |
| Register | Setup and explicit registration SHALL save the selected prepared project and enroll its existing Hub route when enabled, without creating an environment or agent turn. |
| Name conflict | A name already registered to a different canonical local project root SHALL be rejected with a visible conflict and the saved definition preserved. The same root MAY refresh its registration. Native launch SHALL enforce the same check even with autoUpdate disabled. |
| Refresh | Native launch SHALL refresh the saved definition by default. `project.registration.autoUpdate: false` SHALL preserve the saved remote definition while using current local inputs for that invocation. Explicit registration SHALL update regardless of the flag. Failed registration SHALL preserve the previous complete definition and report failure. |
| Own lifecycle | The Controller SHALL own default-allow inventory and launch/start/stop/recreate/maintenance/remove for CLI and Slack. CLI SHALL only prepare local inputs/images, submit requests, display results and attach clients. |
| Select remote session | The Controller SHALL resolve an omitted remote creation session name to `default` and honor an explicit valid session name through the same launch path as native requests. A new create-only request for an existing or reserved project session SHALL report that the session already exists, without reusing, replacing, renaming or creating another environment. Exact request replay SHALL return its original result. Slack SHALL only submit input and display the Controller result; no automatic session allocator exists. |
| Use available inputs | Remote launch SHALL use the prepared image, selected copied inputs and engine-accessible live mount bindings. Unavailable required inputs SHALL produce a specific failure, without silently changing access, network policy or credentials. |
| Retry normally | Launch SHALL record intent before effects and inspect exact owned resources after interruption. Duplicate delivery or a lost reply SHALL not create another environment. After correcting a failure, the owner SHALL be able to launch again or remove normally, without lifetime retry lockout or separate recovery commands. |
| Preserve work | Registration changes SHALL not restart or reconfigure existing environments. Existing storage and client-continuation behavior SHALL remain unchanged. Healthy attachment SHALL not depend on registration revisions. |
| Remove | Removal SHALL default to the complete selected environment, with explicit component retention. It SHALL preserve unrelated environments and project registration, require existing authorization/confirmation, and not wait for agent tasks to finish. |
| Mount auth | Selected Codex auth SHALL support `live` and `copy`, default live RW. Only the selected auth file SHALL be shared. RO/RW live mounts SHALL preserve source, target and access; cleanup SHALL not delete host sources. |
| Restrict authority | Hub requests SHALL only select authorized registered projects/environments. They SHALL not supply arbitrary engine commands, mounts, images, privileges or launch policy. Credentials and private input content SHALL not enter logs or public receipts. |
| Preserve strong mode | Existing Docker native strong enforcement SHALL remain host-dependent and functional. Qualified Kubernetes strong mode SHALL use the existing runtime path with fresh installed-program read-back/comparison and actual-security admission. Neither Kubernetes hosting nor default-allow SHALL require the Docker native worker or silently fall back to its lifecycle. |

```gherkin
Given project A is registered and autoUpdate is false
When native launch uses edited local inputs B
Then that launch uses B and later Slack creation still uses A
When the owner explicitly registers B
Then later Slack creation uses B without changing already running work
```

```gherkin
Given an operation created an owned resource before its reply was lost
When the Controller resumes the same requested environment
Then it inspects that resource before deciding the next effect
And ordinary retry or removal remains available
```

## Observability evidence

Use existing operation status and safe error codes to report the failed step.
Record concise commands, outcomes and owned resource identities. No new metrics
service, upload history or evidence corpus is required. Test file propagation
with synthetic content; do not require cloud logins or online token renewal.

- Logs: existing `operation_id` (serialized as `operationId`) identifies the result.
- Metrics: `owned_resource_count` is a test assertion from existing resource
  inspection for duplicate prevention and cleanup, not new production telemetry.
