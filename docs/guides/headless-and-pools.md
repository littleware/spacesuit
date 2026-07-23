# Headless use and worker pools

Interactive and headless work use the same environment definition, exact Codex
pair, workspace rules, and capability plan. Headless execution changes how a
run is started and observed; it does not create a weaker policy path.

## Headless runs

`spacesuit run` accepts a prompt from a file or standard input and passes
unrelated Codex arguments through to the official client unchanged. A run may
wait synchronously or return a stable run identity for later `follow`, `wait`,
or `cancel` operations.

```console
spacesuit run --prompt-file prompts/review.md --jsonl
```

```powershell
Get-Content prompts/fix.txt |
  spacesuit run --final-output result.md --timeout 30m
```

For asynchronous work:

```powershell
$run = spacesuit run --detach --json --prompt-file prompts/audit.md |
  ConvertFrom-Json

spacesuit follow --run $run.runId --jsonl
spacesuit wait --run $run.runId --timeout 45m
spacesuit cancel --run $run.runId
```

The output contract separates three streams:

- native ordered Codex events and the requested final result on stdout;
- lifecycle progress and diagnostics on stderr; and
- controller observability, which never records prompts or model output.

Human output is intended for a terminal. JSON produces one versioned result;
JSONL produces ordered versioned event envelopes. Redirected input, `NO_COLOR`,
timeouts, cancellation, operating-system signals, child termination, and a
consumer closing its pipe all have defined outcomes and stable exit categories.

Backpressure is bounded. Spacesuit does not accept unlimited model or tool
output into host memory merely because a caller is slow. A caller that stops
reading receives a typed broken-pipe or timeout outcome, and the run is
cancelled or contained according to its lifecycle policy.

## Arbitrary project commands

`spacesuit exec` runs an argument vector inside the selected environment with
the same workspace, projections, services, and authority. It does not pass the
command through a shell unless the argument vector explicitly invokes one.
TTY allocation is explicit, and noninteractive execution never waits on a
hidden confirmation prompt.

This is useful for builds, tests, linters, migrations, and debugging the exact
environment Codex sees. It is not a host-command escape hatch.

```console
spacesuit exec -- pnpm test
spacesuit exec --tty -- bash
```

## Parallel work

Concurrency limits exist at three levels:

- environments, which have independent compute and durable state;
- sessions, which attach Codex to an existing environment; and
- runs, which perform bounded headless work.

One project may have several revisions active at once. Each receives a unique
workspace, runtime resources, network identity, ports, credentials, engine,
registry, and external-target boundary. Identical internal names do not cause
cross-revision sharing.

## Reusable worker pools

A pool amortizes environment startup without treating a used worker as clean.
Its configuration declares capacity, queue behavior, lease duration,
heartbeat interval, idle retention, resources, and reset scopes.

```yaml
concurrency:
  enabled: true
  maximumEnvironments: 6
  maximumSessions: 12
  maximumRuns: 24
  pools:
    - id: review-workers
      capacity: 4
      lease:
        duration: 45m
        heartbeat: 15s
      idleTimeout: 20m
      queue:
        maximumPending: 50
        timeout: 10m
      reset:
        scopes:
          - caches
          - copied-input
          - runtime-overlay
          - service-state:review-db
```

Allocation follows a strict lifecycle:

1. Reserve a ready worker with an atomic lease.
2. Bind the run and accepted plan fingerprint to that lease.
3. Renew the lease while the controller and worker remain healthy.
4. Stop work on cancellation, timeout, policy loss, or stale ownership.
5. Reset every configured replaceable scope.
6. Inspect the reset and return the worker to ready only after proof succeeds.

An uncertain reset quarantines the worker. It is not returned to the pool for
the next project. Durable workspace, Codex-session state, and the host-owned
controller journal are never erased as a side effect of pool reuse.

## Subagents and delegated work

Official Codex subagents and processes they start remain inside the current
environment boundary. They receive no extra host path, credential, route, or
engine merely because the parent calls them an agent.

Starting a separate top-level environment is a separate owner operation with
its own plan, resources, and limits. Nested Spacesuit environments are not an
implicit consequence of tool execution, and a workload cannot recursively
claim controller ownership.

## Orchestration

Automation can combine `run`, `status`, `follow`, `wait`, `cancel`, and
machine-readable inspection without scraping terminal output. Stable project,
environment, session, run, operation, and lease identities let a scheduler
correlate work across retries.

The caller remains responsible for its workflow graph and business decisions.
Spacesuit owns environment admission, authority, lifecycle, and exact
termination reporting. Retrying a model run is not assumed safe when its tools
may have changed external systems; orchestration must make that decision
explicitly.

## Failure and recovery

A controller crash, lost transport, stale lease, failed heartbeat, unhealthy
service, or enforcement loss produces a typed partial state. `status` shows
whether work is running, stopped, unknown, or quarantined. Repeated recovery
uses the same operation and idempotency identities and does not silently start
the run again.

See [machine output](../reference/machine-output.md),
[environments and state](../concepts/environments-and-state.md), and
[recovery](../operations/recovery.md).
