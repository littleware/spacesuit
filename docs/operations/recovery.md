# Recovery

Spacesuit treats process crashes, host/runtime restarts, provider timeouts,
network transitions, and ambiguous external acknowledgements as normal failure
boundaries. Recovery is journaled and evidence-driven; it is never a
best-effort cleanup script.

## Inspect before applying

```text
spacesuit recover inspect
spacesuit recover apply
```

`recover inspect` is read-only. It compares the durable host journal,
immutable receipts, current configuration/plan identity, and fresh provider
inspection. It returns only recovery actions supported by current evidence.

`recover apply` selects one exact `recoveryActionId` from that inspection. It
requires the current accepted plan and destructive authorization bound to the
same environment, action, scope, and candidate set. If any fact changes,
Spacesuit refuses the apply and requires a new inspection.

## Journal and receipts

Before mutation, the controller acquires the minimum affected lock and durably
records operation intent, stable operation/idempotency identity, selected plan,
and expected transition. Every provider response appends an immutable receipt.
The journal is host-owned durable state and never lives inside a provider
resource that the same operation can remove.

After interruption, a recorded intent may not prove whether the provider acted.
Spacesuit inspects the provider before retrying. Reusing an idempotency key with
different request bytes is rejected; uncertain state remains partial rather
than being declared ready or absent.

## Classification

Recovery classifies each expected and observed object as:

- proven owned and matching its immutable receipt;
- proven owned but missing, stopped, changed, or unexpected;
- retained under its durable/refreshable/replaceable/ephemeral disposition;
- unowned; or
- ambiguous because identity, receipt, or inspection is incomplete.

Names, prefixes, labels, age, and proximity are not ownership proof. A resource
recreated under a familiar name has a different immutable identity.

## Offered actions

Depending on evidence, recovery may offer an exact reconcile, continuation of
an idempotent controller step, a declared hook retry or compensation,
checkpoint, export, recreation of replaceable state, scope-exact reset/removal,
or manual review.

The operation does not assume package publication, schema migration, cloud
provisioning, Git push, project hook, or another external effect is idempotent.
Without a declared retry/compensation contract, it shows the evidence and
stops. Repeated recovery against unchanged evidence converges without
duplicating acknowledged work.

## Enforcement recovery

When outer policy enforcement is lost or unverifiable, Spacesuit immediately
closes new-work, attachment, publication, credential, and reconnect gates and
disconnects Codex. Each workload origin is independently proven paused/stopped
or recorded as unverified; any runnable or uninspectable origin keeps the
system critical-uncontained.

Recovery keeps every gate closed while it proves:

1. enforcement health has stabilized;
2. realized resources match the same unchanged plan fingerprint; and
3. the full required negative-probe suite passes for every applicable origin.

Only a same-plan passed aggregate reopens admission. Repairing one firewall
rule or stopping one container never waives the remaining inspections.

## Radio recovery

Radio has three separate scopes: durable `radio-state`, encrypted TTL-bound
`radio-spool`, and replaceable/ephemeral `radio-staging`. On controller or
connector restart it reconciles stable provider-event, Radio-job, command,
session, delivery, and watermark identities before retrying anything.

Provider redelivery or presentation uncertainty may produce a repeated Slack
post, but never a second agent command. Per-thread FIFO order is preserved;
out-of-order events wait only within bounded buffers. A Slack history gap is
reported as degraded and ambiguous messages are not dispatched.

After host sleep, provider outage, or network change, only unambiguous work
inside the 24-hour admission bound may resume. Pending final presentation may
remain recoverable for at most seven days. Attachment acquisition must complete
and verify before dispatch; failure after Socket acknowledgement terminates the
job visibly rather than sending a text-only partial turn.

Plan drift, stale binding/lease, token revocation, missing/corrupt spool key,
or incompatible official SDK blocks new Radio dispatch without harming the
local CLI/TUI or unrelated environments. A missing key is never regenerated
over retained ciphertext. Local `radio panic` closes provider routes and
cancels Radio-owned work where safe; re-entry requires local enablement.

## Durable user work

Dedicated workspace and Codex-session state survive detach, stop, host/runtime
restart, and supported compute replacement. An absent container, expired pool
lease, or missing receipt is never evidence that workspace bytes may be
deleted.

A worker lease is released only after required results are published/exported,
its work has stopped, and its exact reset contract passes. If preservation,
publication, ownership, or reset cannot be proven, Spacesuit quarantines the
state or requires manual action instead of silently losing it.

See [environments and state](../concepts/environments-and-state.md),
[cleanup](cleanup.md), and [state and files](../reference/state-and-files.md).
