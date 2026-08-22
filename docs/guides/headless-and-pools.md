# Headless use and worker pools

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
prompt file, or stdin. It provides a stable run ID, positive timeout, explicit
cancellation, ordered native events, identifiable final output, and the exact
upstream exit or signal result. JSON emits one versioned result; JSONL emits
contiguously sequenced versioned events. Machine stdout is payload-only and
diagnostics remain on stderr.

Output queues and retained streams are bounded before launch. A caller that
stops reading receives a classified backpressure outcome with buffer and
retained-byte accounting; Spacesuit does not consume unlimited host memory.
Cancellation, timeout, upstream failure, operating-system signal, and
backpressure remain distinct terminal dispositions.

`spacesuit follow`, `spacesuit wait`, and `spacesuit cancel` operate on the
exact operation, session, run, or pool-lease identity returned by the initiating
operation. Repeating cancellation is idempotent. Starting again creates a new
run and never appends events to the previous sequence.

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
compute, credentials, service state, ports, networks, engines, registries, and
ownership. Matching internal names do not join resources.

Cross-environment sharing is limited to named runtime-cache,
build-cache-import, and service-network grants. There is no shared registry,
shared volume, mutable workspace, credential, session, or writer lease.

## Reusable worker pools

A pool reuses bounded owned compute only after a verified reset. It never
treats an expired lease or a familiar worker name as proof of cleanliness.

```yaml
# Schema 1 excerpt: $defs/ConcurrencyConfiguration
concurrency:
  enabled: true
  maximumEnvironments: 6
  maximumSessions: 12
  maximumRuns: 24
  pools:
    - id: review-workers
      capacity: 4
      leaseSeconds: 2700
      heartbeatSeconds: 15
      idleSeconds: 1200
      queue:
        mode: wait
        capacity: 50
        timeoutSeconds: 600
      resetScopes:
        - workspace
        - codex-session
        - credentials
        - caches
        - runtime-overlay
        - service-state
      resources:
        cpuMilli: 2000
        memoryBytes: 4294967296
        processLimit: 1024
        storageBytes: 21474836480
```

Each worker has at most one fenced active lease. The holder renews it within
the configured heartbeat and lease bounds. Release requires the selected
workspace, credential, process, mount, network, session, and reusable-layer
state to be removed or reset and then independently inspected. The host-owned
`controller-journal` is never a pool reset scope.

If a holder becomes stale, the worker is quarantined first. Lease expiry does
not prove the old process stopped or its data disappeared. Failed or
unverifiable cleanup keeps the worker quarantined and reduces available
capacity rather than assigning it to another caller. A worker cannot create a
recursive Spacesuit environment.

Use `spacesuit pool status`, `spacesuit pool acquire`, `spacesuit pool release`,
and `spacesuit pool recover` with the exact pool, holder, and lease identities
required by each operation. Queue mode is bounded `wait` or `fail`; an
unbounded pending queue is not available.

## Failure and recovery

A controller crash, lost transport, stale lease, unhealthy service, or policy
loss leaves typed partial state. `spacesuit status --format json` reports the
known lifecycle and compatibility facts. `spacesuit recover inspect` offers
only actions supported by current receipts and provider inspection; it never
silently restarts a run or discards uncertain state.

See [machine output](../reference/machine-output.md),
[environments and state](../concepts/environments-and-state.md), and
[recovery](../operations/recovery.md).
