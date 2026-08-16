# Environments and state

A Spacesuit environment is a managed development workstation, not a disposable
command wrapper. Compute can be recreated; the state the developer expects to
keep has an explicit durability contract.

## State scopes

| Scope | Allowed disposition | Typical contents |
| --- | --- | --- |
| `compute` | replaceable, ephemeral | Main runtime and process state |
| `workspace` | durable in a dedicated environment; lease-scoped ephemeral in a reusable pool | Git checkout, dirty files, untracked files, repository metadata |
| `codex-session` | durable in a dedicated environment; lease-scoped ephemeral in a reusable pool | Official session state and reconnect metadata |
| `credentials` | refreshable, ephemeral | Owned snapshots whose source remains external |
| `caches` | replaceable, ephemeral | Tool and runtime caches |
| `copied-input` | replaceable, ephemeral | One-way owned host-input snapshots |
| `runtime-overlay` | replaceable, ephemeral | Mutable runtime filesystem outside named durable state |
| `service-state` | durable, replaceable, ephemeral | Named project-service data |
| `controller-journal` | durable | Host-owned operation intent, receipts, and recovery state |
| `environment-context` | replaceable | Redacted generated environment briefing |
| `engine` | durable, replaceable, ephemeral | Environment-private engine state |
| `registry` | durable, replaceable, ephemeral | Environment-private registry images and metadata |
| `radio-state` | durable | Binding, lease, queue, cursor, and delivery records |
| `radio-spool` | durable with bounded content TTL | Encrypted accepted ingress and pending egress user content |
| `radio-staging` | replaceable, ephemeral | Verified inbound files and per-job result staging |

Durability says what survives; it does not authorize deletion. Reset, remove,
garbage collection, migration, and uninstall have separate scope selection and
destructive authorization.

## Environment lifecycle

- **Create** allocates identities, storage, networks, and compute, then
  acquires a configured revision into new workspace storage and materializes
  projections, hooks, services, policy, and Codex.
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
An operation that could replace workspace bytes refuses dirty, unfinished, or
unpublished Git state until it is published, checkpointed, or exported through
an explicit reviewed path.

Ordinary start, open, attach, resume, and compute replacement never fetch,
reset, or rewrite managed Git state merely because the remote moved.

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

Worker pools lease reusable compute and service capacity, not a prior worker's
project workspace. Each lease receives empty owned workspace storage and
acquires its declared remote revision as one exact commit. Workspace,
credentials, projections, run processes, and ordinary session state are
lease-scoped. A moving branch or pull request can affect the next lease only;
it cannot change a running lease.

Before release, a lease must either have produced no workspace change or have
published/exported every result to an explicit destination. Its workspace and
other lease-only state are then removed and inspected. Every mutable reusable
layer named by the pool contract is reset and independently verified before
capacity returns to ready.

Dirty or unpushed work, stale credentials, running processes, uncertain
workspace removal, uncertain service or engine state, or failed reset
quarantines the capacity instead of assigning it to another run. The
host-owned controller journal retains the evidence; it is never reset.

A durable project workspace and durable Codex-session state require a
dedicated environment. Configurations that combine them with reusable pool
membership, include either scope in a pool reset, combine a reusable pool with
local-only mode, or retain mutable reusable state without a complete
reset-and-verification contract fail validation.

## Fault behavior

Interrupted creation, disk exhaustion, runtime restart, partial receipt loss,
and state-schema mismatch leave a visible partial state. Repeated recovery uses
stable operation and resource IDs, so safe steps converge without recreating
the workspace or deleting uncertain resources.

See [state and files](../reference/state-and-files.md),
[workspaces](../guides/workspaces.md), and [recovery](../operations/recovery.md).
