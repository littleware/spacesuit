---
id: FR-RADIO-007-LIFECYCLE
aliases: []
type: fr
title: Operate Radio as an explicit bounded installation service
status: draft
module: radio
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-14'
updated: '2026-09-08'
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

An admitted owner-directed remote retained Stop or separately confirmed Delete
SHALL hold new and queued
Radio work on its exact environment route, automatically interrupt exact
active turns within that attempt's authority, and drain authoritative events
before worker quiescence and Controller compute mutation. Sending an
interrupt or clearing local state SHALL not establish saved state or
quiescence. Unconfirmed settlement SHALL remain visibly pending or failed.
This authority belongs only to the exact admitted remote Stop or separately
confirmed Delete; generic route
unavailability, Restart, local stop and recovery SHALL not acquire automatic
interrupt authority from it.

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
failed Stop may start a new drain; the unavailable route alone grants none.

### AC-5: No environment has no local downstream work

```gherkin
Given no registered environment or admitted lifecycle job remains
When the Hub becomes idle
Then its push-driven Socket Mode connection remains available
And it performs no history read environment-session app-server or Runtime Controller call
```

### AC-6: Remote retained Stop interrupts and proves settlement

```gherkin
Given the current registered owner admits remote retained Stop for an exact authorized environment
And that environment has active turns and held queued or authorized Radio work
When the Hub fences the route unavailable
Then it issues at most one durable exact-turn interrupt attempt per attached thread for that Stop
And it starts no queued or new turn and dispatches no other held control or attachment acquisition
And reconnect preserves the frozen target and never replays an interrupt already dispatched with uncertain outcome
And fresh exact upstream idle state without an in-progress turn and synchronized drained Radio state must prove quiescence before Controller compute mutation
And an interrupt acknowledgement cached idle display or locally synthesized terminal state alone cannot prove quiescence
And pending Stop is visible and prevents another Stop or Restart from being admitted for that environment
And a terminal failed Stop permits a fresh authorized owner Stop without reopening ordinary work
And any held targeted control requires full current route generation turn and writer-fence validation before later dispatch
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

- Container/workload and mount inventories, no-effects outcomes, bounded state
  accounting, admin latency under blocked live I/O, worker revision/quiescence
  traces, zero-downstream-work spies, restart/panic traces, and official-client
  regression results.

## Open questions

- None.
