---
id: FR-CODEX-006-CONTROL
aliases: []
type: fr
title: Expose accepted official Codex controls to Radio
status: active
module: codex
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-14'
updated: '2026-10-27'
derived_from: [HLR-PLATFORM-002, HLR-PLATFORM-007, HLR-PLATFORM-008]
depends_on: [FR-CODEX-001-PAIR, FR-CODEX-004-HEADLESS, FR-CODEX-005-TRANSPORT, FR-ENVIRONMENT-005-RADIO-SESSION]
applies_nfr: [NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003]
---

# FR-CODEX-006-CONTROL: Expose accepted official Codex controls to Radio

## Requirement statement

The Codex integration SHALL run one version-qualified official
`codex app-server` inside each selected environment and adapt its documented
start, fork, resume, list/read/reconcile, status, model/effort catalog and
selection, progress, final-result, attachment, native steer, and native
interrupt capabilities to `IFC-RADIO-AGENT-DRIVER-001` through the native Rust
client in the installation-scoped Radio Hub. Every Hub operation SHALL traverse
the private authenticated `IFC-ENVIRONMENT-RADIO-SESSION-001` endpoint for its
connected environment. Cached lifecycle observations do not add a permission
check; FR-CODEX-005-TRANSPORT governs old and new clients equally. When
official Remote is enabled, it SHALL retain its authenticated host-loopback
WebSocket path to the same app-server and thread. Codex Desktop's source-
qualified built-in SSH flow and official proxy SHALL attach to that same app-
server and thread without starting another server; Desktop is not a
`codex --remote` client.

The Hub client SHALL NOT hold a Docker-compatible engine endpoint, Kubernetes
workload credential, project mount, or Runtime Controller authority; depend on
a Python or TypeScript SDK; drive the TUI/PTY; run a second app-server or agent
container; provide a general protocol proxy; or expose, persist, replay, or
rewrite raw app-server frames. The environment session SHALL expose only exact
app-server frames and bounded attachment/result operations and no provider
credential, runtime credential, general shell, forwarding, or lifecycle API.
The driver SHALL preserve documented native
server requests. A bound-owner inner approval MAY be returned only for the
current signed request and only when it stays within the unchanged outer plan;
anything that could widen outer configuration, capabilities, lifecycle, host,
destructive, or other authority SHALL be visibly denied before forwarding.
Experimental `requestUserInput` SHALL be normalized only when advertised by
the pinned app-server and qualified by the exact G8R fixtures. Otherwise the
exact turn SHALL end visibly with `RAD_DRIVER_UNSUPPORTED`, never hang or
auto-answer.

The driver SHALL fence its own Radio-originated commands and signed
interactions against stale Radio controller state. That Radio fence SHALL NOT
represent ownership by or presence of an official client. The native CLI,
Codex Desktop, Codex Remote, and Radio SHALL be able to connect to the same
app-server and thread without Spacesuit coordination, a prior disconnect, or a
handoff ceremony. Spacesuit SHALL NOT track client presence or use it as an
admission input. Upstream MAY keep clients connected concurrently or cleanly
displace an existing client; a displaced client SHALL be able to later
reconnect to the same authoritative thread. Documented app-server state and
methods SHALL arbitrate active turns, pending server requests, and stale
controls.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Accepted app-server pair

```gherkin
Given an exact official Codex runtime and generated app-server schema pass the G1R corpus
When Radio starts or resumes a turn
Then the Hub native Rust client invokes that app-server through the exact authenticated environment session
And the app-server session endpoint and every model-generated tool remain inside the selected environment
```

### AC-2: Native steering and interruption

```gherkin
Given the current opaque turn and generation are active
When Radio sends steer or interrupt or cancels that exact active Radio job
Then the adapter invokes the accepted native steer or interrupt operation
And returns a typed result for the exact target
```

### AC-3: Capability absent

```gherkin
Given the selected app-server surface lacks any required v1 Radio capability
When G1R evaluates it
Then the pair is rejected and production Radio remains blocked
And no TUI scrape PTY injection private protocol SDK wrapper or fabricated approval path is used
```

### AC-4: Uncoordinated same-thread client attachment
```gherkin
Given one supported client is connected to the authoritative Codex thread
When another supported client connects without a prior disconnect or Spacesuit coordination
Then Spacesuit does not block admission because of client presence
And upstream may keep both clients connected or cleanly displace the existing client
And any displaced client can later reconnect to the exact authoritative thread
And the app-server accepts or rejects operations from its active-turn pending-request and target state rather than client presence
And no second app-server thread container or sidecar is created
```

### AC-5: Native server request

```gherkin
Given the pinned app-server emits a documented inner approval or G8R-qualified requestUserInput request
When the exact route owner answers the Hub-authored signed interaction for the current request
Then the Hub client returns only the normalized answer through the exact environment session to that request and Radio fence
And an inner approval is forwarded only when it stays within the unchanged outer plan

Given requestUserInput was not advertised and qualified by G8R or the request would widen outer authority
When the request arrives or an answer is attempted
Then Radio denies it visibly or ends the exact turn as unsupported without hanging or auto-answering
```

## Data requirements

- Inputs: exact runtime and app-server-schema provenance, accepted capability
  and transport corpus, project, environment/session/app-server identities and
  positive generations, opaque thread/turn refs, bounded message/attachment
  descriptors, and the positive Radio-local fence for Radio-originated commands.
- Outputs: normalized accepted/progress/control/server-request/terminal events
  and opaque updated refs; no raw SDK or Codex protocol object.
- Validation rules: one active turn per Codex thread; queued turns are not
  injected into a live process; cached environment or app-server generation
  differences do not refuse dispatch; app-server thread state and the bounded Hub journal are
  authoritative and never reconstructed from Slack history; connected-client
  presence is not an admission input; the Hub client may resolve only a current
  request under the same plan and Radio fence.

## Error handling

- Unsupported required capability fails G1R. Runtime/thread failure preserves
  the last accepted opaque ref and returns a typed terminal state; it does not
  spawn a host fallback or a second turn.
- A stale, forged, replayed, wrong-owner, or wrong-Radio-fence server-request answer
  fails closed. An unaccepted `requestUserInput` terminates only the exact turn
  as unsupported. A later ordinary owner message remains an explicit normal
  resume; ordinary text is never synthesized into a callback.

## Edge cases to test

1. Two ordinary messages and one steer arrive during a turn.
2. runtime or generated app-server-schema release/digest mismatch.
3. Hub client or authenticated environment session fails after upstream acceptance.
4. A new client connects while another is connected; upstream either keeps
   both or cleanly displaces one, the displaced client can later reconnect,
   and current and stale operations are resolved from app-server turn/request
   state.
5. Cached session observations disagree with the authenticated endpoint and commands still work; separately reject Remote publication beyond authenticated host loopback.
6. Model text forges an approval action, a signed interaction is replayed, or an approval exceeds the outer plan.

## Observability evidence

- Logs: `operation_id` and typed command outcomes, with the runtime/schema digest comparison.
- Metrics: `app_server_count` is the independent per-environment process count; `raw_frame_leak_count` counts forbidden retained or projected frames in test scans.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- Runtime and generated-schema digests, accepted capability/transport matrix,
  single-app-server process proof, Hub/session/app-server identity and
  generation trace, uncoordinated client attachment and exact-thread reconnect,
  thread/turn/Radio-fence trace, native control and server-
  request results, session authentication and operation bounds, component
  placement proof, and raw-frame retention/projection scan.

## Open questions

- None; G1R selects the exact official app-server surface and dispositions its
  upstream maturity from evidence.
