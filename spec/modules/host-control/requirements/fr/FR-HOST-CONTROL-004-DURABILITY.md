---
id: FR-HOST-CONTROL-004-DURABILITY
aliases: []
type: fr
title: Govern durability retention and destructive operations
status: active
module: host-control
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-10-20'
derived_from: [HLR-PLATFORM-005]
depends_on: []
applies_nfr: [NFR-PLATFORM-REL-001]
---

# FR-HOST-CONTROL-004-DURABILITY: Govern durability retention and destructive operations

## Requirement statement

The system SHALL enforce the canonical scope/disposition mapping for every
durability decision, keep destructive authority separate from retention, keep
the controller journal host-owned, and preview every destructive operation
before exact authorization or removal confirmation.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Ordinary restart
```gherkin
Given workspace and Codex session contain acknowledged state
When controller runtime and host restart through supported paths
Then durable state remains available while credentials refresh and compute is reconciled
```

### AC-2: Scope-exact reset
```gherkin
Given provider inspection shows a reset would mutate a durability scope that the request omitted
When the destructive preview is evaluated
Then the request is rejected instead of relying on an implicit delete set
```

### AC-3: Omitted scope is retained
```gherkin
Given a destructive request names an exact set of independently realizable scopes
When the request is authorized and applied
Then every omitted scope is retained and only the named proven-owned scopes are mutated
```

### AC-4: Intuitive full environment removal
```gherkin
Given the developer selects one project environment for removal
When Spacesuit previews the request and the developer confirms it
Then omission of --component removes its exact owned compute workspace Codex-session and engine resources followed by its inert lifecycle record
And a supplied --component list removes only the named independently realizable components
And full omission-based removal also generation-fenced and idempotently removes that environment's exact Hub routes records bounded artifacts Hub-owned SSH identity and Runtime Controller registration
And a route-absent retained lifecycle profile is still removed when its exact recorded identity and generations match
And full removal retires its exact native SSH alias and Desktop setup declaration even when the container is already absent, preserving other environments and reporting any remaining manual Desktop cleanup
And automatic Desktop registration remains enabled while saved connection and project cleanup is an owner-deferred known issue with a documented manual workaround
And the Radio Hub Runtime Controller workloads unrelated environments and shared installation state remain unchanged
```

### AC-5: Deliberate installation-wide removal
```gherkin
Given the developer requests spacesuit remove all without project session or component selectors
When the interactive developer types exactly remove all or a noninteractive caller supplies --yes
Then Spacesuit removes every exact owned project environment and the Radio Hub and Runtime Controller workloads
And removes the shared system network only after neither workload remains
And retains installation authentication configuration durable service volumes images build caches the installed binary and project definitions
```

## Data requirements

### AC-6: Docker storage scope and external container deletion
```gherkin
Given the Docker backend and storage.workspace and storage.codex_home each select container or volume with container as the default
When the developer deletes that environment's container or project group through its runtime manager
Then every container-local selected scope disappears with the container and every volume-backed selected scope remains for reuse
And a subsequent launch reacquires a removed workspace from the then-current configured source without reviving old orphan volumes
And ordinary stop/start and reconnect preserve both scopes regardless of storage selection
And native activation SSH reconnect and the existing enabled host worker retire owned SSH and Desktop setup declarations after successful proof that both the recorded container ID and name are absent on the selected recorded target
And stopped renamed replaced unreachable and different-target containers never authorize that cleanup
And reused or legacy declarations with unknown ownership and all retained runtime data remain unchanged
```

### AC-7: Kubernetes logical environment lifetime
```gherkin
Given a qualified Kubernetes environment with container or volume storage selection
When its Pod is stopped restarted drained or replaced through supported lifecycle recovery
Then the environment disk preserves installed packages and acknowledged filesystem changes without a timer
And stop and Pod replacement preserve its StatefulSet and disk
And only environment removal deletes that StatefulSet with whenDeleted Delete and whenScaled Retain claim ownership
And the storage reclaim policy deletes its underlying disk
And explicitly retained volume scopes remain separate and follow their selected disposal after positive quiescence
```

ADR-024 defines this Kubernetes physical mapping. It preserves logical container
lifetime on claims because a Pod is replaceable compute, not the environment.
The Docker writable-layer deletion/coupling rule remains unchanged.

On 2026-09-25 the owner deferred automatic cleanup of saved Desktop connections
and projects until a suitable programmatic operation is available. This known
issue does not block the current release. Native declaration cleanup remains
required; manual removal of saved entries is a workaround, not evidence that
automatic saved-entry cleanup has passed.

`workspace` means the complete `/workspace` tree; `codex_home` means the complete
environment `~/.codex` tree. Worktrees follow their actual containing tree;
other paths such as `/tmp` are not retained by these settings. These are
physical storage choices, separate from logical durability dispositions and
explicit Spacesuit removal scopes. For Docker, container-local scope deletion is coupled
to compute deletion; a granular destructive operation that would lose an
omitted scope is rejected. Full explicit environment removal still removes
all named project scopes, including configured volumes.

- Inputs: Environment durability manifest over `compute`, `workspace`,
  `codex-session`, `credentials`, `caches`, `copied-input`, `runtime-overlay`,
  `service-state`, `controller-journal`, and `engine`;
  configured dispositions, observed provider storage coupling, named
  destructive scopes, ownership proofs, and interactive or versioned
  noninteractive authorization or removal confirmation.
- Outputs: Scope-by-scope retained/mutated preview, required confirmation record, durable-write acknowledgement, and post-operation disposition receipt.
- Validation rules: Compute is replaceable or ephemeral; workspace and
  Codex-session are durable; credentials are refreshable or ephemeral; caches,
  copied input, and runtime overlay are replaceable or ephemeral; service state
  is durable, replaceable, or ephemeral; the controller journal is durable;
  and engine is durable, replaceable, or ephemeral.
  Any other pair is invalid. Destructive scope and authorization are not fields
  of a durability decision. The host retains controller-journal ownership and
  never sends it to a provider as a resource or destructive scope. Omitted
  scopes in a granular request remain retained and any unavoidable undeclared
  impact rejects the operation. Environment removal accepts only the closed
  `compute`, `workspace`, `codex-session`, and `engine` component set. Omitting
  the component selector selects all four and removal of the inert lifecycle
  record follows only after all four are absent. `remove all` accepts no
  project, session, or component selector. Full environment removal is the
  omission-based four-component operation only; after owned runtime resources
  are absent it must remove the selected environment's exact Hub route/thread/
  attachment/outbox/lifecycle records and bounded artifacts, Hub-owned session
  SSH identity, and Controller registration/profile before deleting the inert
  local lifecycle record. Each boundary uses the recorded environment, route,
  credential, and profile generations and is idempotent on exact absence.
  Route absence does not retain an exact matching lifecycle profile. Granular
  component removal does not trigger this cascade.

## Error handling

- `OPS_DESTRUCTIVE_REFUSED` is non-retryable without the required exact
  authorization, removal confirmation, or `--yes`. Coupled or unknown provider
  impact fails before mutation.
- Interrupted authorized mutation reconciles only the named scopes and the
  mandatory exact full-environment registration/artifact cascade; it never
  expands the delete set during retry.

## Edge cases to test

1. replaceable cache loss while durable scopes remain intact.
2. explicit ephemeral compute on stop or process exit.
3. enabled private engine with omitted persistence disposition.
4. one backend volume physically contains multiple logical scopes.
5. durable service state is selected without exact destructive authorization,
   or a provider request attempts to select the host-owned controller journal.
6. `remove all` is combined with a project, session, or component selector, or
   an interactive caller enters anything other than the exact acknowledgement.
7. Full environment removal is retried after each external-resource, route-
   unavailable, worker-quiesced, Controller-unregistered, Hub-unregistered,
   SSH/artifact-removed, and local-finalization boundary, both with a current
   route and with only a retained lifecycle profile.

## Observability evidence

- Logs: `operation_id` and `environment_id` from durability/destructive-operation receipts.
- Metrics: `acknowledged_data_loss_count` counts missing acknowledged test sentinels; `unowned_resource_mutation_count` counts changes outside the authorized owned scope.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- Durability manifests, durable-write-boundary acknowledgements, restart sentinel checks, destructive before/after scope inventories, authorization binding, and evidence that omitted scopes and unproven resources remained untouched.

## Open questions

- None.
