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

A pool amortizes startup by reusing owned compute and explicitly resettable
service layers. It does not reuse a prior lease's workspace or treat a used
worker as clean. Every lease receives new lease-scoped workspace storage,
acquires the declared remote revision into it, and binds the resulting exact
commit and accepted plan fingerprint to the lease.

A mutable branch, pull request, or explicit remote ref is resolved once for
each new lease. Movement after admission does not change the running lease.
Another lease may acquire a later commit. This is a new acquisition, not a
refresh or reset of the previous lease's Git state.

Pool configuration declares capacity, queue behavior, lease duration,
heartbeat interval, idle retention, resources, and reset scopes for reusable
layers.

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
          - runtime-overlay
          - service-state:review-db
```

Reusable pools require a reproducible remote workspace selector. A pool that
requests a durable or reused workspace, a local-only workspace, durable
Codex-session state, or reusable service/engine state without a complete
reset-and-verification contract is invalid. The workspace,
`codex-session`, and `controller-journal` scopes cannot appear in a pool reset
list. Durable project work belongs to a dedicated environment.

Allocation follows a strict lifecycle:

1. Reserve reusable compute and service capacity with an atomic lease.
2. Allocate empty lease-scoped workspace storage and acquire the declared
   revision as one verified exact commit.
3. Materialize lease-scoped projections and credentials, then bind the run,
   workspace receipt, and accepted plan fingerprint to the lease.
4. Renew the lease while the controller and worker remain healthy.
5. Stop work on cancellation, timeout, policy loss, or stale ownership.
6. Before release, require a clean no-result workspace or publish/export every
   result to an explicit reviewed destination.
7. Destroy and verify removal of the lease workspace, credentials, processes,
   mounts, and other lease-only state.
8. Reset and inspect every reusable compute, service, cache, runtime-overlay,
   or service-side engine/registry scope selected by the pool contract.
9. Return capacity to ready only after all removal and reset proofs succeed.

Dirty files, unfinished Git operations, or commits that have not been
published or exported block normal lease release. Spacesuit does not silently
stash, clean, reset, or discard them. Failed publication, uncertain workspace
removal, stale credentials, or an uncertain reusable-layer reset quarantines
the capacity instead of assigning it to another run.

An explicitly authorized discard is a destructive lease-removal operation, not
a successful publication or normal pool release. It still requires complete
post-removal inspection before the underlying capacity can become ready.
Dedicated durable workspaces and their Codex-session state are never converted
to pooled capacity or erased as a side effect of pool reuse. The host-owned
controller journal retains lease, acquisition, publication/export, reset, and
quarantine receipts.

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
