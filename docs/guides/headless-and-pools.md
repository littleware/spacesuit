# Headless use and independent environments

Interactive and headless Codex use the same accepted environment, managed
workspace, exact official Codex release pair, services, projections, and
capability plan. Headless operation changes input and output handling; it is
not a second or weaker execution path.

## Run official Codex headlessly

Select exactly one prompt source, then place unrelated official `codex exec`
options after `--`. Spacesuit preserves those options as literal arguments and
owns only the noninteractive mode, JSON event stream, working environment, and
full-control setting inside the outer Spacesuit boundary. Headless execution
remains an official Codex mode; Spacesuit does not implement an agent runtime.

```console
spacesuit codex --prompt "Summarize the repository" -- --model gpt-5
spacesuit codex --prompt-file request.txt -- --model gpt-5
Get-Content request.txt | spacesuit codex --stdin -- --model gpt-5
```

The three mutually exclusive sources are `--prompt`, `--prompt-file`, and
`--stdin`. After recording the selected input kind, Spacesuit sends the prompt
through the official `codex exec -` stdin sentinel so it is not repeated in
the downstream Docker/Codex process arguments.

The supervised interface accepts exactly one supported input mode: argument,
prompt file, or stdin. It provides a stable result correlation ID, positive
timeout, bounded process supervision, ordered native events, identifiable
final output, and the observed backend process result. JSON emits one
versioned result; JSONL emits contiguously sequenced versioned events. Machine
stdout is payload-only and diagnostics remain on stderr.

Output queues and retained streams are bounded before launch. Confirmed
backpressure termination includes buffer and retained-byte accounting;
Spacesuit does not consume unlimited host memory. Cancellation, timeout,
upstream failure, operating-system signal, and backpressure remain distinct
terminal dispositions. If remote termination cannot be confirmed, completion
is reported as unknown instead of asserting a terminal disposition.

`spacesuit codex` remains attached to the invoking process and returns its
terminal result directly. V1 does not retain a durable asynchronous run
registry or expose separate `follow`, `wait`, and `cancel` commands. Starting
again creates an independent foreground run.

After an automatic Codex update, start a fresh headless task. Explicit official
resume options are still passed through, but resuming an earlier headless task
may fail; Spacesuit reports that failure without retrying or starting a substitute
task. Interactive clients retain the same conversation across the update.

For foreground Kubernetes `codex` or `exec`, Ctrl+C explicitly cancels the
invocation by force-stopping its command process with SIGKILL, even while input
or output is blocked. A cancelled result requires confirmed process exit and
the numeric exit returned by the original execution. Spacesuit preserves that
code without inferring a signal from values such as 137 or 130. Missing exit
confirmation reports a non-retryable unknown-completion failure; a confirmed
stop without its numeric exit also fails without a fabricated terminal record.
Neither failure automatically replays work.
An interrupted headless Codex thread is not guaranteed to remain resumable;
ordinary interactive interruption is unchanged. Connection loss, the native
wait deadline and output-capacity failure release local supervision without
cancelling admitted work.

Radio uses the same accepted Codex session and driver contract. A bound private
Slack thread may start or resume work, steer or interrupt the active turn, or
cancel an exact queued job, but it cannot change configuration, grant
authority, approve destructive work, or select another environment. See
[Radio and Slack](radio-and-slack.md).

## Run a project command

`spacesuit exec` runs one argv inside the selected environment. No shell is
implied; invoke a shell explicitly only when that is the intended program.
Model-generated commands never enter a host runner.

```console
spacesuit exec -- pnpm test
spacesuit exec -- cargo clippy --all-targets
```

The command receives only the workspace, tools, services, projections, and
authority in the accepted plan. It is suitable for builds, tests, linters, and
diagnostics that do not require Codex.

## Independent parallel work

Concurrency limits apply separately to environments, Codex sessions, and
headless runs. Independent revisions receive independent managed workspaces,
compute, credentials, service state, ports, networks, engines, and
ownership. Matching internal names do not join resources.

There is no implicit cross-environment registry, volume, mutable workspace,
credential, session, network, or writer lease.

## Worker pools are deferred

The current product has no reusable worker-pool configuration, commands,
leases, heartbeats, scheduler, quarantine state, or reset-before-reuse path.
Parallel work uses independently owned top-level environments. A future pool
design requires a separate owner-ratified contract and cannot be inferred from
the existing concurrency limits.

## Failure and recovery

A controller crash, lost transport, stale lock, unhealthy service, or policy
loss leaves typed partial state. `spacesuit status --format json` reports the
known lifecycle and compatibility facts. `spacesuit recover inspect` offers
only actions supported by current receipts and provider inspection; it never
silently restarts a run or discards uncertain state.

See [machine output](../reference/machine-output.md),
[environments and state](../concepts/environments-and-state.md), and
[recovery](../operations/recovery.md).
