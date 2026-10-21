---
id: FR-WORKSPACE-003-DURABILITY
aliases: []
type: fr
title: Persist inspect export and recover workspace state
status: active
module: workspace
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-10-20'
derived_from: [HLR-PLATFORM-005]
depends_on: []
applies_nfr: [NFR-PLATFORM-OPS-001, NFR-PLATFORM-REL-001]
---

# FR-WORKSPACE-003-DURABILITY: Persist inspect export and recover workspace state

## Requirement statement

The system SHALL preserve acknowledged managed workspace state across detach, stop, controller/runtime/host restart, and supported compute replacement and provide explicit inspection, export, reset, and recovery without creating a second checkpoint store.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Durable restart
```gherkin
Given the workspace has committed uncommitted untracked and ignored sentinel data
When supported lifecycle restarts occur
Then all sentinel state remains and the workspace can be reattached or exported
```

### AC-2: Interrupted recreate
```gherkin
Given recreate fails before the replacement becomes durable
When recovery runs
Then the prior ready workspace remains available and no acknowledged state is lost
```

## Data requirements

- Inputs: Workspace ID and durable storage handle, last acknowledged receipt, Git and filesystem state, lifecycle interruption record, ownership proof, and requested inspect, export, reset, or recovery action.
- Outputs: Workspace state and integrity report, explicit archive export result, scope-exact reset preview, or recovery plan and receipt.
- Validation rules: Acknowledge writes only after the backend durable boundary;
  preserve committed, uncommitted, untracked, ignored, and Git metadata;
  destructive actions require ownership and exact authorization. Under
  `storage.workspace: container`, the owned primary filesystem is the durable
  source for the lifetime of that container and external container deletion is
  an intentional loss boundary. Supported configuration-driven replacement
  retains the old source until a complete transfer to the successor succeeds.
  Under `volume`, a separately owned volume survives container deletion.
  Caches never satisfy either scope's durability guarantee.

## Error handling

- `WSP_STORAGE_UNAVAILABLE` may retry without acknowledging the failed write. `WSP_DIRTY_DESTRUCTIVE` blocks reset or replacement without exact preview and authorization.
- Interrupted export or recreate preserves the last ready workspace; an export retry writes a new owned staging result.

## Edge cases to test

1. disk-full or destination disconnect during each export kind.
2. corrupt Git metadata with intact workspace bytes or recoverable object store.
3. host restart immediately after durable acknowledgement.
4. reset authorization names cache but omits workspace.

## Observability evidence

- Logs: `operation_id` and `environment_id` from durability/export/destructive-operation receipts.
- Metrics: `acknowledged_workspace_loss_count` counts missing acknowledged byte and Git-object sentinels after the required fault/restart boundaries.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- Byte and Git-object sentinels across every supported restart/fault point, durable-boundary timestamps, export verification, destructive preview/authorization records, prior-ready-pointer recovery, and zero acknowledged workspace loss.

## Open questions

- None.
