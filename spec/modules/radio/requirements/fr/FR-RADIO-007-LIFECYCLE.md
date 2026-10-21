---
id: FR-RADIO-007-LIFECYCLE
aliases: []
type: fr
title: Operate Radio as an explicit bounded installation service
status: active
module: radio
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-14'
updated: '2026-10-20'
derived_from: [HLR-PLATFORM-005, HLR-PLATFORM-006, HLR-PLATFORM-007, HLR-PLATFORM-008]
depends_on: [FR-RADIO-001-BINDING]
applies_nfr: [NFR-PLATFORM-OPS-001, NFR-PLATFORM-PERF-002, NFR-PLATFORM-REL-003]
---

# FR-RADIO-007-LIFECYCLE: Operate Radio as an explicit bounded installation service

## Requirement statement

Radio SHALL be disabled by omission and SHALL run only after explicit local
owner enablement as one installation-scoped, independently stoppable Hub
container or workload with visible status, bounded state, restart recovery,
credential revocation, disable, uninstall, and panic behavior. Container or pod
restart policy SHALL own its residency. The native `spacesuit` launcher SHALL
bootstrap, inspect, or control the Hub and exit; it SHALL never remain as the
Radio process or install native login autostart.

The Hub SHALL keep its private local administration, durable state ownership,
and state-commit path isolated from blocking provider, environment-session,
app-server, and Runtime Controller I/O within the same Hub process. Local
status, route fencing, and bounded lifecycle administration SHALL remain
responsive when any live external I/O boundary stalls. This isolation SHALL
add no service, process, broker, or store.

An admitted owner-directed retained Stop or separately confirmed Delete SHALL
fence new and queued Radio work on its exact route and release its live Hub
services before compute mutation. The live worker SHALL acknowledge its actual
in-flight I/O boundary. Task completion, native Idle, per-task interruption,
pending-request resolution and provider delivery SHALL NOT be preconditions.
The runtime's normal shutdown terminates remaining work. Active, archived,
deleted and unavailable tasks SHALL NOT block teardown. Retained Stop preserves
saved data and durable Radio state without claiming unfinished work completed.
Delete removes only separately confirmed data. Current authority, exact
ownership and uncertain-command non-replay remain required.

Ordinary Spacesuit operation SHALL remain daemonless and unaffected when Radio
is disabled. Remote lifecycle capability SHALL be separately provisioned and
its absence SHALL not prevent Radio from controlling threads in already-running
environments.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Disabled no-effects

```gherkin
Given Radio is omitted disabled or ancestor-suppressed in the accepted configuration
When Spacesuit performs ordinary local operations
Then no Hub or Controller is started no provider credential is resolved and no Radio state staging or history inspection occurs
```

### AC-2: Explicit setup and persistent Hub

```gherkin
Given the owner enables Radio and configures the provider credentials and project channel registration
When the ephemeral launcher ensures the installation stack
Then one non-root Hub starts under container restart policy and the launcher exits
And status reports Hub provider route environment queue and reconciliation health without content or credentials
And the Hub has no engine socket runtime-management credential or project workspace mount
And a blocked provider agent-session app-server or Controller call cannot block bounded local Hub administration
```

### AC-3: Offline and panic truth

```gherkin
Given the Hub provider environment or host is unavailable
When a provider message or local panic occurs
Then Spacesuit states the exact unavailable boundary and never claims computation continues while offline
And panic closes provider dispatch and bounded queued work without harming official clients or unrelated environments
And local re-enable is required
```

### AC-4: Unavailable retained environment has no idle downstream work

```gherkin
Given the Hub is enabled and its provider connection is available
And one registered retained environment route is unavailable
And no exact lifecycle operation admitted before fencing remains pending
When the Hub remains idle or receives a provider event for unavailable ordinary work
Then it starts no environment-session or app-server operation
And schedules no Runtime Controller probe or mutation
And it reports the exact unavailable route instead of dispatching or polling for agent work
```

An explicitly admitted lifecycle event remains limited to its existing exact
authority. In particular, a fresh authorized owner Stop after a terminal
failed Stop may start a new teardown attempt; the unavailable route alone grants none.

### AC-5: No environment has no local downstream work

```gherkin
Given no registered environment or admitted lifecycle job remains
When the Hub becomes idle
Then its push-driven Socket Mode connection remains available
And it performs no history read environment-session app-server or Runtime Controller call
```

### AC-6: Stop cancels unfinished work without task settlement

```gherkin
Given the current registered owner admits retained Stop for an exact authorized environment
And it has active archived deleted or unavailable tasks and held Radio work
When the Hub fences the route unavailable and its live worker releases route I/O
Then the Controller may stop compute without reading or resuming tasks or waiting for their completion
And runtime shutdown terminates remaining processes without awaiting approvals or provider deliveries
And saved files history queued work and durable uncertainty remain retained
And no task is falsely marked completed and no uncertain command is replayed
And pending Stop is visible until the runtime operation succeeds or fails
And a terminal failed Stop permits a fresh authorized owner Stop without reopening ordinary work
And held targeted controls require current target and route validation before later dispatch
```

## Data requirements

- Inputs: accepted installation and project configuration, mounted provider
  secret files, route records, queue/spool limits, reconnect policy, and owned
  Hub state inventory plus monotonically observed Hub state revisions used to
  coordinate the isolated live-I/O worker.
- Outputs: closed lifecycle state, redacted health, panic receipt, and exact
  owned resource inventory.
- Validation rules: Hub runs non-root with read-only root filesystem and has no
  public listener in Socket Mode, engine socket, project mount, or other
  runtime-management credential. Provider secrets exist only in Hub-owned secret storage.
  The Runtime Controller is absent unless separately enabled.

## Error handling

- Provider or Hub failure blocks only Radio. Native CLI/Desktop/Remote and
  healthy environments remain usable.
- A sleeping or powered-off local runtime cannot execute work; provider
  retention and later reconciliation are the only offline promise.

## Edge cases to test

1. Host sleep/wake, container restart, image upgrade, and token revocation.
2. Panic races inbound receipt and driver completion.
3. Uninstall with pending outbox or attachment staging.
4. Radio disabled while environments and Codex sessions remain active.
5. A second Hub process attempts to own the same installation store.
6. Provider, agent-session/app-server, and Controller calls each block while
   local status, route-unavailable, and unregister administration is attempted.
7. A retained route becomes unavailable while Socket Mode remains connected,
   followed by full removal of the final environment/profile and zero local
   downstream work while provider ingress remains available.

## Observability evidence

- Logs: `error.code` (the existing typed error's `code` field) from typed lifecycle failures and sanitized workload/quiescence outcomes.
- Metrics: `downstream_call_count` is the disabled/no-effects test spy's call count; `retained_state_bytes` is bounded state accounting.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- Container/workload and mount inventories, no-effects outcomes, bounded state
  accounting, admin latency under blocked live I/O, worker revision/quiescence
  traces, zero-downstream-work spies, restart/panic traces, and official-client
  regression results.

## Open questions

- None.
