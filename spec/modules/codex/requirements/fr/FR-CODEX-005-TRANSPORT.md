---
id: FR-CODEX-005-TRANSPORT
aliases: []
type: fr
title: Protect transport reconnect and failure behavior
status: active
module: codex
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-10-27'
derived_from: [HLR-PLATFORM-002, HLR-PLATFORM-003, HLR-PLATFORM-005]
depends_on: []
applies_nfr: [NFR-PLATFORM-PERF-001, NFR-PLATFORM-SEC-001]
---

# FR-CODEX-005-TRANSPORT: Protect transport reconnect and failure behavior

## Requirement statement

The system SHALL run exactly one pinned app-server in the primary environment
container. The installation-scoped Radio Hub SHALL reach that existing
app-server only through the selected environment's private authenticated
session. The session SHALL expose documented app-server
frames and bounded attachment/result operations only. When Remote is enabled,
the app-server SHALL also use an authenticated backend raw tunnel to a
WebSocket published only on host loopback. Codex Desktop SHALL retain its
key-authenticated SSH and official proxy path to the same environment socket.
All supported client surfaces SHALL bind the same Codex thread. At each controlled client
or managed environment-socket boundary, the native Rust path-metadata shim SHALL be
pass-through unless locally known and negotiated platforms plus a
source/schema-qualified absolute-path value select one explicit bidirectional
mapping. Version identity alone SHALL NOT select or reject translation. The
shim SHALL change no non-path content and SHALL retain no frame or value.
Any connected authenticated client SHALL be able to command the environment
to which it is connected. Client age, environment age, a service restart,
replacement compute, and differences between recorded environment or process
generations SHALL NOT prevent connection, reconnection or command dispatch.
This owner correction applies equally to Radio and official clients. The
authenticated transport selects the environment; cached lifecycle observations
do not grant or withhold command authority. The system SHALL NOT introduce an
epoch, lease or replacement token that recreates this synchronization requirement.
Ordinary loss SHALL reconnect to the selected environment and resume the retained
thread through current app-server state without uncertain replay.
During Controller/engine observation loss, ADR-013 SHALL preserve authenticated
remote control and reconnect to the same independently protected admitted boot on
both backends, using existing credentials and unchanged authority. Authentication
failure SHALL be refused. Admission of compute and enforcement of its configured
network policy remain the runtime's responsibility, independent of client age.
Observed protection drift SHALL cut traffic,
disconnect clients and halt compute. No host harness, second-server,
second-container or sidecar fallback is permitted.

The native CLI, Codex Desktop, Codex Remote, and Radio SHALL be able to connect
to the same app-server and thread without Spacesuit coordination, a prior
disconnect, or a handoff ceremony. Spacesuit SHALL NOT track client presence or
use it as an admission input. Upstream MAY keep clients connected concurrently
or cleanly displace an existing client; a displaced client SHALL be able to
later reconnect to the same authoritative thread. Documented app-server state
and methods SHALL arbitrate active turns, pending server requests, and stale
controls. A
Radio-local fence SHALL protect only Radio controller commands and recovery
from stale Radio work; it SHALL NOT govern an official client.

These interactive connection and same-thread guarantees remain unchanged by
FR-CODEX-004-HEADLESS's allowance for an explicit headless resume to fail after
an automatic Codex update.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Ordinary reconnect
```gherkin
Given the selected Radio session, Remote WebSocket, or Desktop SSH transport is lost while enforcement is verified or ADR-013 permits same-boot continuation
When reconnect is attempted
Then the same pair app-server and thread reconnect within the p95 budget without public exposure duplicate work or uncertain replay
```

### AC-2: Observation loss and protection drift
```gherkin
Given an independently protected boot has been admitted on either backend
When Controller or engine observation becomes unavailable without observed protection drift
Then authenticated chat steer interrupt and reconnect to that exact boot remain available on reachable transports
And new boots credential delivery and authority changes remain blocked
And observation recovery inspects current state without restarting the agent or replaying uncertain work
When protection drift is observed
Then traffic including existing connections is cut and compute is halted
And access cannot reopen until fresh admission verifies the unchanged accepted plan
```

### AC-3: Transport discrimination
```gherkin
Given Radio is the only enabled client surface
When the Hub attaches to the app-server
Then it uses the exact authenticated environment session and no public or unauthenticated app-server endpoint is observed

Given Remote is enabled
When a connection lacks the authentication handle or targets a non-loopback host address
Then it fails and no public or unauthenticated app-server endpoint is observed
```

### AC-4: Uncoordinated same-thread client attachment
```gherkin
Given one supported client is connected to the authoritative app-server thread
When another supported client connects without a prior disconnect or Spacesuit coordination
Then Spacesuit does not block admission because of client presence
And upstream may keep both clients connected or cleanly displace the existing client
And any displaced client can later reconnect to the exact authoritative Codex thread
And the app-server accepts or rejects operations from its active-turn pending-request and target state rather than client presence
And no app-server process or environment generation is replaced
```

### AC-5: Connected clients need no lifecycle synchronization

```gherkin
Given authorized clients retain different environment and process observations
And each can authenticate a connection to the selected running environment
When each client sends a supported command before and after service or compute replacement
Then the command reaches the app-server on its authenticated connection
And the app-server resolves the requested thread turn or pending request from its current state
And no generation comparison client handoff or manual record repair blocks the command
And reconnect does not automatically replay an uncertain command
```

## Data requirements

- Inputs: Fixed environment/session/thread IDs and generations, canonical
  compatibility-pair key, primary container and stable app-server identities,
  process generation, selected transport kind, opaque authentication handle,
  host-loopback publication claim, Radio fence for Radio-originated commands,
  enforcement-health state, and reconnect deadline.
- Outputs: Discriminated authenticated environment-session, authenticated
  WebSocket, or Desktop SSH transport handle, optional bound host-loopback endpoint, connection state, same-thread
  reconnect record, and closure or enforcement-block outcome.
- Validation rules: the Radio Hub authenticates the environment session;
  recorded lifecycle generations are observations, not connection or command
  preconditions; that session is private and exposes no shell,
  forwarding, provider credential, or lifecycle operation; WebSocket
  authenticates every connection and the backend raw tunnel publishes only on
  host loopback; Desktop uses environment-terminated key-authenticated SSH and
  the official proxy; all use the same app-server/thread; raw
  frames are not persisted; the bounded path-metadata boundary changes only a
  recognized mapped path selected by handshake and content;
  reconnect to the selected environment and read its current app-server thread;
  do not use connected-client presence as an admission input;
  let documented app-server turn, request, and target state arbitrate operations;
  bind Radio-originated mutation to the current Radio fence;
  require no ordering or equality between client and runtime lifecycle observations;
  enforce ADR-013 continuation
  and drift closure without inferring fresh verification from a historical receipt.

## Error handling

- `CDX_TRANSPORT_LOST` permits bounded authenticated reconnect to the exact plan,
  admitted boot, app-server and thread while verified or eligible for ADR-013
  continuation. Loss of the transport itself remains visible until it recovers.
- `CDX_ENFORCEMENT_BLOCKED` requires current identity and unchanged-plan admission
  inspection/comparison before reopening. Authentication failure never falls back
  to an unauthenticated endpoint.

## Edge cases to test

1. expired, replayed, wrong-session, or guessed authentication handle.
2. port race across concurrent sessions and provider reconnects.
3. IPv4 and IPv6 wildcard-binding attempts.
4. Real chat, steer, interrupt and reconnect during observation loss on both
   backends; restored transport and observation recover without an agent restart,
   new authority or uncertain replay; drift closes existing traffic.
5. A new client connects while another is connected; upstream either keeps
   both or cleanly displaces one, the displaced client can later reconnect,
   and current and stale controls are resolved from app-server turn/request
   state.
6. attempted second app-server, second agent container, or sidecar.
7. same-platform and already-destination-native paths pass unchanged; mapped
   cross-platform paths translate; unmapped required paths fail closed; and
   path-looking non-path values remain byte-for-byte unchanged.

## Observability evidence

- Logs: `operation_id` and the typed transport/authentication result, with sanitized identity-agreement verdicts.
- Metrics: `app_server_count` and `reconnect_latency_ms` are independent process-inventory and elapsed-time test measurements.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- Radio session authentication, identity/generation, private-scope, and
  operation-bound probes; WebSocket host-loopback publication and
  authentication allow/deny probes; credential replay results;
  app-server/container process inventory; reconnect timing bound to the same
  thread/pair; uncoordinated client-attachment and exact-thread reconnect results;
  Radio-fence validation for Radio-originated commands; redacted translated/pass-through path-field counts and
  canary verdicts without values; same-boot continuation results and drift closure
  with observed compute halt. Synthetic handshakes cannot prove remote control.

## Open questions

- None.
