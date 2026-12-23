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

## Failed network startup

If default-deny network startup fails after Docker resources are created,
`spacesuit list` keeps the environment visible as failed. Fix the reported
network problem and retry `spacesuit launch` from that project, or use
`spacesuit stop --project NAME` / `spacesuit remove --project NAME`.
The retry retains owned workspace and Codex history; stop and removal verify
the recorded resources before acting. `recover inspect` keeps the partial
attempt visible until a proven retry, stop, or complete removal resolves it.
An unknown resource or incomplete ownership record still requires inspection.

## Direct Remote enrollment

Ordinary default-allow environments use Docker's `unless-stopped` policy.
After Docker or WSL returns, Docker restarts environments that were running;
explicitly stopped environments stay stopped. Local launch upgrades older
owned containers to this policy in place, preserving their container identity,
workspace, and Codex home. Restricted environments retain disabled automatic
restart because they require fresh native network admission.

An enabled Runtime Controller restores missing app-server and SSH services in
its registered, running default-allow environments. Native launch registers
these environments even when Slack Radio is disabled. Recovery needs no local
SSH connection or phone action to start. It reuses retained enrollment and
public keys, preserves task history, and never stops, starts, removes, or
recreates compute. A missing or changed owned resource blocks repair. The
Controller's health check describes the service, not every environment's
readiness; inspect the affected environment if reconnection still fails.

Codex retains Remote enrollment in its environment Codex home.

## Local SSH connections

The generated alias belongs to the computer running Docker. Its preparation
command runs on that computer's SSH client; the SSH server runs inside the
container. Codex Remote and Slack do not use this hook. SSH from another computer
requires a separate route through the Docker host; copying the local alias does
not provide remote access.

After a container or Docker restart, reconnecting through the generated SSH
alias runs a short-lived preparation command to restore missing app-server and
SSH processes and select the current published port. Recovery verifies the exact
retained container is still running,
uses current local launch and admission checks, and preserves its workspace and
Codex history. A healthy app-server is reused. Host-key verification remains
strict even when the port changes.

OpenSSH runs preparation when connecting to the selected alias or inspecting its
settings, including `ssh -G`. Spacesuit exits when preparation finishes; OpenSSH
then connects directly and owns the session. No native Spacesuit process relays
ordinary SSH traffic. Codex Desktop is an optional SSH client, not a requirement
for container operation or the server-side recovery described above. The native
controller required for strong network enforcement has a separate lifetime.

When launching from a source build, put the installed Spacesuit `bin`
directory on your native `PATH`. SSH registration saves the absolute installed
command for preparation and the Kubernetes proxy. Package-manager links stay
intact across upgrades. If Spacesuit cannot find an installation, it reports
the problem and leaves the saved SSH connection in place.

After upgrading, run `spacesuit launch` for an existing environment to refresh its
generated SSH configuration. An already connected client keeps its current
session until it disconnects. On Windows, that client must close any old native
relay before the installer can remove the loaded previous executable.

SSH reconnect does not start a deliberately stopped container or recreate a
removed one. Run `spacesuit launch` from the project for those operations, adding
`--session` for a named environment. Without an enabled Runtime Controller,
a phone connection alone cannot trigger this local SSH recovery. Restricted
networking requires its existing native controller and
verified admission; otherwise run local launch explicitly.

Before reporting readiness, launch verifies authenticated SSH execution and
registers the selected `/workspace` with the running app-server's official
Remote project API. Repeated launches preserve the existing project ID and name.
A missing project is created idempotently; ambiguous or invalid results block
readiness. Choose that project when starting a task in Remote.

Launch also declares the SSH alias's `/workspace` in Codex Desktop through
`codex-app/config.json` beneath native `CODEX_HOME` (or `~/.codex`) and requests
Desktop to import it. The declaration is also available at startup. Repeated
launches preserve other projects and existing labels; named sessions have
separate aliases and project entries. Unsupported or invalid configuration is
reported without overwriting it. Existing projectless tasks keep their original
checkouts and client grouping; registration does not relocate or reassign them.

Full `spacesuit remove --project NAME` also removes that environment's generated
SSH alias, its SSH key pair and pinned host key, and the Desktop setup
declarations Spacesuit created. Reused manual
connections, other projects on the same connection and older declarations with
unrecorded ownership are preserved. It works after the container has
already been deleted through Docker; repeat the same command if registration
cleanup reports a failure. Stop, dry run and component-only removal retain
these registrations so the environment can be reused. Other projects and named
sessions are separate; add `--session NAME` to select a named environment.

If a container is deleted through Docker, Spacesuit also retires its owned
registrations during the next native activation or SSH reconnect. The existing
optional Fresh/Delete host worker performs the same check while running. It
requires successful proof that both the recorded container ID and name are
absent on the selected recorded Docker target. Stopped containers, replacements,
another Docker context and an unavailable daemon retain their registrations.
This cleanup preserves retained volumes, repositories, history and recovery
records. It adds no background process; when no native host process is running,
cleanup waits for the next activation or reconnect. Read-only commands and dry
runs do not trigger it.

Desktop keeps imported connections, projects and task pins separately from the
setup file. Its current importer does not remove them when a declaration is
deleted. Remove the obsolete connection in Desktop's connection settings and
remove the saved project using its three-dot menu, **Remove**. Removing a
declaration prevents later setup imports from adding it again. Removing the
obsolete saved connection resolved the reported unreachable pinned task too.
Automatic removal of these saved app entries still needs a supported external
Desktop operation; Spacesuit does not rewrite private app state or claim that
the setup cleanup removed them. See [Desktop troubleshooting](https://learn.chatgpt.com/docs/reference/troubleshooting).

To continue an existing task from the official terminal client, open its task
picker and select the task:

```text
spacesuit launch --connect -- agents
```

The qualified CLI's task picker preserves the task's saved directory and
permission profile; its direct `resume` command reapplies invocation settings.
In Slack, select the environment and use `/resume <task-id>`. Radio discovers
tasks throughout that environment and preserves the selected task's existing
directory and effective settings when continuing or forking it.

Preserve Codex home and authentication to retain enrollment. A connected relay
is not evidence that a particular phone is paired; inspect the phone separately.
Disabling Remote does not revoke upstream device grants.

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

When the Controller, engine, or inspection channel cannot be observed, installed
rules, admitted work, and authenticated reconnect to the same boot continue.
Status is degraded; new boots, new credentials, and authority changes wait.
Matching live inspection restores healthy status without a restart.

When outer policy enforcement is observed to have drifted, Spacesuit immediately
cuts traffic, closes new-work, attachment, publication, credential, and
reconnect gates and disconnects Codex. Each workload origin is independently
proven paused/stopped or recorded as unverified; any runnable or uninspectable
origin keeps the system critical-uncontained.

Recovery keeps every gate closed while it proves:

1. the recreated primary container or network namespace is again behind closed
   provider admission;
2. a pinned short-lived setup instance installed and inspected the complete
   namespace-scoped kernel policy, then dropped every handle, exited, and was
   removed;
3. the native host policy DNS and pass-through gateway are healthy;
4. realized resources match the same unchanged plan fingerprint; and
5. the program read back from the kernel equals the compiled program for every
   applicable origin. Recovery sends no packet probes.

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
