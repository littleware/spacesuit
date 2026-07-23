# Environments and state

An environment is persistent by default. Managed workspace and official Codex
session state are durable across ordinary stop/start, controller restart,
runtime restart, and host restart. Credentials are refreshable or ephemeral
owned snapshots whose source of truth remains the host. The controller journal
is durable. Caches, copied inputs, and runtime overlay are replaceable or
ephemeral. Named service state, private-engine, and registry data are
durable, replaceable, or ephemeral exactly as declared.

Compute is reconcilable rather than durable. Stop leaves no runnable owned
compute. Reset, remove, and garbage collection must preview named scopes and
require the documented destructive authorization. A resource is mutable only
when immutable owner ID, provider ID, creation nonce, and observed receipt all
agree.
Durability classification never grants destructive authority. The controller
journal is host-owned and never delegated to a provider; external Kubernetes target
resources also exclude the engine scope.
Reusable workers reset only configured resettable scopes, including
`service-state` when selected; they never reset `controller-journal`.

See [state and files](../reference/state-and-files.md) and
[recovery](../operations/recovery.md).
