# Recovery

Spacesuit assumes that native processes crash, laptops restart, runtimes time
out, networks disappear, and external APIs acknowledge work at inconvenient
moments. Recovery is therefore part of every mutating operation, not a separate
best-effort script.

## Journal and receipts

Before a controller-owned mutation, Spacesuit acquires the minimum affected
lock and appends an operation intent with a stable operation and idempotency
identity. Every provider response appends an immutable receipt. The host-owned
controller journal is durable and is never placed inside a provider resource
that the same operation may remove.

On restart, the journal can show that an action was intended but not prove
whether the external provider completed it. Recovery always combines journal
history with fresh provider inspection.

## Classification

`spacesuit recover` classifies each expected and observed object as:

- owned and matching the current receipt;
- owned but missing, stopped, or changed;
- durable, replaceable, or ephemeral;
- unexpected but provably owned;
- unowned; or
- ambiguous because identity or inspection is incomplete.

Display names and labels alone are insufficient ownership proof. A resource
recreated under a familiar name has a different immutable identity.

## Available actions

Recovery offers only actions supported by current evidence: reconcile,
continue an idempotent step, retry an explicitly retryable hook, compensate a
declared external action, restore, checkpoint, export, recreate replaceable
state, reset a selected scope, remove exact owned state, or stop for manual
review.

Read-only inspection needs no destructive authorization. Reset, remove,
recreate, and other destructive choices preview their exact scopes and require
authorization bound to that operation and environment. Ambiguous ownership
blocks mutation.

## Hooks and external effects

A command that timed out may have succeeded remotely. Spacesuit does not assume
that package publishing, schema migration, cloud provisioning, Git push, or an
arbitrary project hook is idempotent. The hook must declare a bounded retry or
compensation contract; otherwise recovery shows the evidence and waits for an
owner decision.

Repeated recovery with the same evidence converges. It must not duplicate an
acknowledged mutation merely because the local controller missed its final
response.

## Enforcement recovery

When outer policy enforcement is lost, recovery begins from a closed state:
new work, attachment, publications, and credentials remain gated, Codex is
disconnected, and every workload origin is paused or stopped where proof is
available.

Admission reopens only when the original plan fingerprint is unchanged,
enforcement health is stable, realized resources match the plan, and the full
required denial-probe suite succeeds again. Repairing one firewall rule does
not waive checks for other origins or bypasses.

## Durable user work

Dedicated workspace and durable Codex-session state remain durable through
compute recreation. A pool lease workspace is disposable only after required
results are published or exported and the exact release operation owns it.
Recovery never treats an absent container or expired lease as evidence that
workspace bytes should be deleted. When preservation or publication cannot be
proven, the safe outcome is quarantine, export, or manual action—not silent
data loss.

See [environments and state](../concepts/environments-and-state.md),
[cleanup](cleanup.md), and [state and files](../reference/state-and-files.md).
