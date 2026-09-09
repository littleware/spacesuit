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

## Direct Remote enrollment

Codex retains Remote enrollment in its own state volume. Use Spacesuit's
supported retained stop/launch or eligible Runtime Controller restart to
restore app-server and SSH. Do not treat a bare `docker restart` as equivalent:
the current normal-mode container does not automatically restart processes
that setup launched through Docker exec. If those processes are missing, run
`spacesuit launch` from the project again, adding `--session` to select a
non-default environment. Local launch verifies retained ownership, restores
the missing app-server and SSH, and revalidates the Radio route. It reuses an
existing healthy app-server and preserves retained workspace and Codex state.
This repair requires local launch; a bare runtime restart does not trigger it.
Strong-mode restart still requires its existing local admission process.

Preserve the Codex volume and authentication to retain enrollment. A connected
relay is not evidence that a particular phone is paired; inspect the phone
separately. Disabling Remote does not revoke upstream device grants.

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
an idempotent controller step, a declared hook retry or compensation, export,
recreation of replaceable state, scope-exact reset/removal, or manual review.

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

1. the recreated primary container or network namespace is again behind closed
   provider admission;
2. a pinned short-lived setup instance installed and inspected the complete
   namespace-scoped kernel policy, then dropped every handle, exited, and was
   removed;
3. the native host policy DNS and pass-through gateway are healthy;
4. realized resources match the same unchanged plan fingerprint; and
5. the full required negative-probe suite passes for every applicable origin.

Only a same-plan passed aggregate reopens admission. Repairing one firewall
rule or stopping one container never waives the remaining inspections.
A required provider cell that cannot prove the one-primary-container topology,
departed helper, workload-inaccessible policy, and restart closure remains
failed.

## Radio recovery

Radio has three separate provider-control scopes: durable `radio-state`,
encrypted TTL-bound `radio-spool`, and replaceable/ephemeral `radio-staging`.
The durable `codex-session` scope separately holds the canonical app-server
thread. On controller or connector restart, Spacesuit reconciles stable
provider-event, Radio-job, command, app-server-thread, controller-generation,
delivery, and watermark identities before retrying anything.

Provider redelivery or presentation uncertainty may produce a repeated Slack
post, but never a second agent command. Per-thread FIFO order is preserved;
out-of-order events wait only within bounded buffers. A Slack history gap is
reported as degraded and ambiguous unaccepted provider messages are not
dispatched. The gap never causes Slack history to replace, rebuild, or truncate
the canonical app-server thread or local accepted-command journal.

After host sleep, provider outage, or network change, only unambiguous work
inside the 24-hour admission bound may resume. Pending final presentation may
remain recoverable for at most seven days. Attachment acquisition must complete
and verify before dispatch; failure after Socket acknowledgement terminates the
job visibly rather than sending a text-only partial turn.

Plan drift, stale Radio binding or fence, token revocation, missing/corrupt spool key,
or incompatible official app-server contract blocks new Radio dispatch without
harming official Codex Remote or unrelated environments. A missing key is never
regenerated over retained ciphertext. Local `radio panic` closes provider
routes and cancels Radio-owned work where safe; re-entry requires local
enablement.

Recovery also fences Radio mutations. Slack and official Codex clients may
attach to the same app-server thread without a required prior disconnect, but a
stale Radio generation cannot submit a turn, steer, interrupt, or cancel.
Recovery reads the exact thread and adopts its authoritative active turn and
pending requests without claiming ownership of work started elsewhere. It
never blocks connection or reconnection based on client presence, and cannot
evict or exclude official clients. Upstream displacement is acceptable only
when the displaced client can later reconnect to the exact thread.

Radio-only recovery uses app-server standard input and output over backend
exec/attach and never creates a Remote WebSocket listener. Loss of the optional
authenticated raw tunnel to the host-loopback Remote transport does not delete
the app-server thread or stop Slack recovery.

## Durable user work

Dedicated workspace and Codex-session state survive detach, stop, host/runtime
restart, and supported compute replacement. An absent container or missing
receipt is never evidence that workspace bytes may be deleted. If preservation
or ownership cannot be proven, Spacesuit requires manual action instead of
silently losing state.

See [environments and state](../concepts/environments-and-state.md),
[cleanup](cleanup.md), and [state and files](../reference/state-and-files.md).
