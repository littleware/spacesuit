---
id: FR-CODEX-005-TRANSPORT
aliases: []
type: fr
title: Protect transport reconnect and failure behavior
status: draft
module: codex
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-07-20'
updated: '2026-09-01'
derived_from: [HLR-PLATFORM-002, HLR-PLATFORM-003, HLR-PLATFORM-005]
depends_on: []
applies_nfr: [NFR-PLATFORM-PERF-001, NFR-PLATFORM-SEC-001]
---

# FR-CODEX-005-TRANSPORT: Protect transport reconnect and failure behavior

## Requirement statement

The system SHALL run exactly one pinned app-server in the primary environment
container. The installation-scoped Radio Hub SHALL reach that existing
app-server only through the selected environment's private authenticated,
generation-fenced session. The session SHALL expose documented app-server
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
Ordinary loss SHALL reconcile the exact environment/session/app-server
generations and reconnect that exact thread and pair without uncertain replay. Enforcement failure
SHALL disconnect and block every client with no host harness, second-server,
second-container, or sidecar fallback.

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

## Scenarios / acceptance criteria (source of truth)

### AC-1: Ordinary reconnect
```gherkin
Given the selected Radio session, Remote WebSocket, or Desktop SSH transport is lost while all enforcement prerequisites stay verified
When reconnect is attempted
Then the same pair app-server and thread reconnect within the p95 budget without public exposure duplicate work or uncertain replay
```

### AC-2: Enforcement loss
```gherkin
Given an outer enforcement component is unhealthy or unverifiable
When transport supervision observes it
Then Codex disconnects and reconnect remains blocked until unchanged-plan recovery verification passes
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

## Data requirements

- Inputs: Fixed environment/session/thread IDs and generations, canonical
  compatibility-pair key, primary container and stable app-server identities,
  process generation, selected transport kind, opaque authentication handle,
  host-loopback publication claim, Radio fence for Radio-originated commands,
  enforcement-health state, and reconnect deadline.
- Outputs: Discriminated authenticated environment-session, authenticated
  WebSocket, or Desktop SSH transport handle, optional bound host-loopback endpoint, connection state, same-thread
  reconnect record, and closure or enforcement-block outcome.
- Validation rules: the Radio Hub authenticates the exact environment session
  and current generations; that session is private and exposes no shell,
  forwarding, provider credential, or lifecycle operation; WebSocket
  authenticates every connection and the backend raw tunnel publishes only on
  host loopback; Desktop uses environment-terminated key-authenticated SSH and
  the official proxy; all use the same app-server/thread; raw
  frames are not persisted; the bounded path-metadata boundary changes only a
  recognized mapped path selected by handshake and content;
  reconnect only the same pair, stable app-server identity, and thread;
  do not use connected-client presence as an admission input;
  let documented app-server turn, request, and target state arbitrate operations;
  bind Radio-originated mutation to the current Radio fence;
  every process generation is positive and strictly increases without
  overlap; reject or disconnect when enforcement is unhealthy or unverifiable.

## Error handling

- `CDX_TRANSPORT_LOST` permits bounded reconnect only while the exact plan,
  app-server, thread, and enforcement prerequisites remain verified.
- `CDX_ENFORCEMENT_BLOCKED` is not retryable until unchanged-plan health, inspection, and negative verification pass; authentication failure never falls back to an unauthenticated endpoint.

## Edge cases to test

1. expired, replayed, wrong-session, or guessed authentication handle.
2. port race across concurrent sessions and provider reconnects.
3. IPv4 and IPv6 wildcard-binding attempts.
4. transport loss coincident with enforcement-health loss.
5. A new client connects while another is connected; upstream either keeps
   both or cleanly displaces one, the displaced client can later reconnect,
   and current and stale controls are resolved from app-server turn/request
   state.
6. attempted second app-server, second agent container, or sidecar.
7. same-platform and already-destination-native paths pass unchanged; mapped
   cross-platform paths translate; unmapped required paths fail closed; and
   path-looking non-path values remain byte-for-byte unchanged.

## Observability evidence

- Radio session authentication, identity/generation, private-scope, and
  operation-bound probes; WebSocket host-loopback publication and
  authentication allow/deny probes; credential replay results;
  app-server/container process inventory; reconnect timing bound to the same
  thread/pair; uncoordinated client-attachment and exact-thread reconnect results;
  Radio-fence validation for Radio-originated commands; redacted translated/pass-through path-field counts and
  canary verdicts without values; and enforcement-loss disconnect/block traces.

## Open questions

- None.
