# State and files

Spacesuit separates state by purpose so that stopping compute, refreshing a
credential, reclaiming a cache, and deleting a workspace can never be mistaken
for the same operation.

## State scopes

| Scope | Allowed lifecycle | Typical contents |
| --- | --- | --- |
| `compute` | replaceable or ephemeral | Primary runtime and transient processes |
| `workspace` | durable in a dedicated environment or lease-scoped ephemeral in a reusable pool | Managed Git repository and working tree |
| `codex-session` | durable in a dedicated environment or lease-scoped ephemeral in a reusable pool | Official harness session state |
| `credentials` | refreshable or ephemeral | Opaque auth and secret projections |
| `caches` | replaceable or ephemeral | Dependency and runtime caches |
| `copied-input` | replaceable or ephemeral | Owned snapshots of host inputs |
| `runtime-overlay` | replaceable or ephemeral | Mutable non-durable environment layer |
| `service-state` | durable, replaceable, or ephemeral | Databases, queues, emulators |
| `controller-journal` | durable | Host-owned operation intents and receipts |
| `environment-context` | replaceable | Redacted generated environment briefing |
| `engine` | durable, replaceable, or ephemeral | Private-engine images, containers, volumes |
| `registry` | durable, replaceable, or ephemeral | Registry blobs and metadata |

Omitted dedicated workspace, Codex-session, and controller-journal lifecycle
resolves to durable. A reusable pool lease instead requires the `workspace`
and `codex-session` scopes to be ephemeral and binds them to that lease;
combining a reusable lease with either durable scope is invalid. Retention
does not authorize destruction. Reset, remove, and garbage collection each
require exact scopes, ownership proof, preview, and the appropriate
authorization.

The controller journal remains on the host. It is never delegated to a Docker
volume, external Kubernetes target, or other destructive provider scope.

## Host locations

Spacesuit follows native per-user data and cache conventions. The controller
reports the resolved paths through `spacesuit inspect`; automation should use
machine output rather than constructing them.

| Host | Durable controller data | Replaceable cache |
| --- | --- | --- |
| macOS | `~/Library/Application Support/Spacesuit` | `~/Library/Caches/Spacesuit` |
| Windows | `%LOCALAPPDATA%\Spacesuit\Data` | `%LOCALAPPDATA%\Spacesuit\Cache` |

Project intent remains in `spacesuit.yaml`. Provider-owned state may live in
runtime volumes or other provider storage and is referenced by immutable
receipts in controller data. Secret storage uses host-protected permissions and
is not mixed with replaceable caches or ordinary logs.

## Workspace boundary

`/workspace` is a remote clone or an empty local-only Git repository in a
managed state scope. A dedicated project environment uses a durable workspace;
a reusable worker lease uses a fresh ephemeral lease workspace. Neither is a
hidden mount, copy, import, or inspection of the host checkout. Each dedicated
revision or lease gets its own workspace scope.

Host inputs use explicit typed projections:

- host paths map only to a copied snapshot, live read-only view, or explicitly
  broad live writable mount;
- generated and inline non-secret inputs map only to generated files;
- selected contexts map only to their narrowed context mechanism;
- environment values map only to declared environment projections; and
- secrets and authentication map only to opaque credential channels.

Mechanisms are not interchangeable. If a live read-only mount is unavailable,
Spacesuit does not substitute a writable copy or writable mount. A writable
mount is never inferred from a generic Dev Container bind. Target overlaps,
reserved paths, ancestor/descendant collisions, and path traversal are
invalid.

Generated environment context lives under `/run/spacesuit/context`, outside
the managed repository. It is replaced atomically from redacted accepted-plan
and observed-state data and cannot become ownership or denial proof on its own.

## Ownership

Every provider object is bound to stable project, environment, operation, and
nonce identities plus the immutable provider identity returned at creation.
Human-readable names aid inspection but are not deletion proof.

State records include their scope, lifecycle, provider, exact owner, current
resource receipt, dependencies, and storage attribution. Unknown or ambiguous
ownership prevents mutation even when the object appears stale.

## Checkpoint and export

A checkpoint records acknowledged durable state without changing its owner. An
export copies selected scopes to a user-chosen destination and produces a
manifest of included and excluded content.

Credentials are excluded by default. Including them requires a separate
explicit selection. Controller logs, caches, and replaceable overlays are not
included merely because they share an environment identity.

## Reset and removal

Reset removes only selected resettable scopes and preserves the environment
identity. Releasing a reusable worker lease destroys its lease-scoped
workspace after required result publication and may reset declared
`service-state`; it cannot reset a dedicated durable workspace, durable Codex
session, or controller journal.

Removal previews every selected scope and its proof. Durable state not selected
for removal remains, and unowned or ambiguous resources remain untouched.

## Faults

An absent compute object does not mean durable storage is absent or disposable.
After interruption, Spacesuit compares the host journal, provider receipts, and
fresh inspection before offering recovery. Repeating an operation with the same
idempotency identity converges without inventing success or losing acknowledged
workspace data.

See [workspaces](../guides/workspaces.md), [recovery](../operations/recovery.md),
and [cleanup](../operations/cleanup.md).
