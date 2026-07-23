# Environments and state

A Spacesuit environment is a managed development workstation, not a disposable
command wrapper. Compute can be recreated; the state the developer expects to
keep has an explicit durability contract.

## State scopes

| Scope | Allowed disposition | Typical contents |
| --- | --- | --- |
| `compute` | replaceable, ephemeral | Main runtime and process state |
| `workspace` | durable | Git checkout, dirty files, untracked files, repository metadata |
| `codex-session` | durable | Official session state and reconnect metadata |
| `credentials` | refreshable, ephemeral | Owned snapshots whose source remains external |
| `caches` | replaceable, ephemeral | Tool and runtime caches |
| `copied-input` | replaceable, ephemeral | One-way owned host-input snapshots |
| `runtime-overlay` | replaceable, ephemeral | Mutable runtime filesystem outside named durable state |
| `service-state` | durable, replaceable, ephemeral | Named project-service data |
| `controller-journal` | durable | Host-owned operation intent, receipts, and recovery state |
| `engine` | durable, replaceable, ephemeral | Environment-private engine state |
| `registry` | durable, replaceable, ephemeral | Environment-private registry images and metadata |

Durability says what survives; it does not authorize deletion. Reset, remove,
garbage collection, migration, and uninstall have separate scope selection and
destructive authorization.

## Environment lifecycle

- **Create** allocates identities, storage, networks, and compute, then
  materializes workspace, projections, hooks, services, policy, and Codex.
- **Stop** leaves no runnable owned compute while preserving every selected
  state scope.
- **Start** reconciles the same environment identity and reuses durable state.
- **Detach** disconnects the client without implying stop or state mutation.
- **Resume** attaches to the existing official session when compatible and
  healthy.
- **Recreate** replaces selected replaceable resources while preserving
  declared durable scopes.
- **Reset** previews and resets only explicitly named scopes.
- **Remove** deletes only separately authorized, ownership-proven scopes.

Controller, runtime, or host restart does not turn a dirty workspace into a
fresh clone. Reconciliation inspects journal intent, provider receipts, and
actual state before deciding whether to continue, repair, or stop for review.

## Ownership

Display names and labels help humans, but they are not sufficient for cleanup.
A mutable resource must match the environment owner ID, provider-native ID,
creation nonce, plan fingerprint, and observed receipt. Ambiguous or mismatched
resources remain untouched.

The controller journal is always host-owned. It is never represented as a
runtime volume, target resource, or selectable provider cleanup scope.

## Checkpoints and exports

Before destructive workspace recreation or reset, Spacesuit can create a
recoverable checkpoint and keeps it until the replacement is durably ready.
Exports name their included scopes and produce an explicit Git patch, bundle,
archive, or remote result. Secrets are excluded unless separately and
deliberately selected through a secret-aware export channel.

## Reusable workers

Worker pools lease complete environments. A worker is not returned to the pool
until every configured resettable scope has been reset and independently
verified. Dirty workspace, stale credentials, running services, uncertain
engine state, or failed cleanup quarantines the worker instead of assigning it
to another run.

`service-state` can be included in a pool reset contract;
`controller-journal` cannot.

## Fault behavior

Interrupted creation, disk exhaustion, runtime restart, partial receipt loss,
and state-schema mismatch leave a visible partial state. Repeated recovery uses
stable operation and resource IDs, so safe steps converge without recreating
the workspace or deleting uncertain resources.

See [state and files](../reference/state-and-files.md),
[workspaces](../guides/workspaces.md), and [recovery](../operations/recovery.md).
