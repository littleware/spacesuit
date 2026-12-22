---
id: FR-RADIO-004-AGENT-DRIVER
aliases: []
type: fr
title: Drive Codex through an accepted official app-server surface
status: active
module: radio
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-14'
updated: '2026-10-27'
derived_from: [HLR-PLATFORM-002, HLR-PLATFORM-007]
depends_on: [FR-RADIO-003-AUTHORITY, IFC-RADIO-AGENT-DRIVER-001, IFC-ENVIRONMENT-RADIO-SESSION-001]
applies_nfr: [NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003]
---

# FR-RADIO-004-AGENT-DRIVER: Drive Codex through an accepted official app-server surface

## Full conversation continuity (2026-11-16)

Given a registered task used from Desktop, CLI, Remote or Slack, when a user
message or assistant reply becomes available, then its original supported text
SHALL appear with the correct speaker in the same Slack thread. This includes
every final answer and commentary selected by the project Slack progress preference.
Native history includes all commentary. Recover
available native history after attachment/reconnect; preserve order and distinct
message identities, and suppress proven Radio-input echoes. Internal compaction
SHALL NOT be advertised as an agent answer or a successful reply-ready result.


## Requirement statement

Radio SHALL use a native Rust app-server client in the installation-scoped
Radio Hub to control the exact version-qualified official `codex app-server`
inside a selected running environment. The normalized Codex operations SHALL
conform to `IFC-RADIO-AGENT-DRIVER-001` and SHALL traverse only the authenticated
bounded `IFC-ENVIRONMENT-RADIO-SESSION-001` endpoint for the connected environment.
Radio SHALL NOT require its saved environment or process generations to match
the runtime before dispatching a command on an authenticated connection. Radio SHALL
preserve app-server thread state plus the bounded Hub journal as authoritative
and support start, fork, resume, exact Codex status, model and effort catalog
and selection, native steer, interruption, bounded attachment input, progress,
final results, and documented native server requests.

The Hub client SHALL NOT use direct Docker or backend exec/attach, an engine
socket, another runtime-management credential, a Runtime Controller call, a Python
or TypeScript SDK, a TUI/PTY, a substitute app-server, or a provider relay in
the environment. Exact upstream app-server frames MAY transit the authenticated
environment session but SHALL NOT be retained as Radio state or projected to a
provider. The environment endpoint SHALL expose no caller-selected shell,
forwarding, PTY, lifecycle, path, or cross-environment operation. An owner
answer to a question in a terminal
agent response is a normal resumed turn. Native inner approvals are distinct:
Radio MAY return a route-owner answer to the exact pending app-server request
only when it stays within the unchanged outer plan. Experimental
`requestUserInput` SHALL work in ordinary Default collaboration mode on the
qualified app-server, independently of execution approval policy. Preserve the
question text, option labels/descriptions and explicit alternative-answer
allowance. Qualification requires a real native question, explicit owner answer
and useful continuation in the same task. Advertised runtime support and the
request/response, reconnect and failure fixtures remain mandatory. An
unqualified or malformed request fails the exact turn visibly without sending
an empty answer; that safe failure does not satisfy question acceptance.

Radio and official clients SHALL be able to read or resume the same exact
thread without a Spacesuit-required prior disconnect, client-ownership lock,
idle state, or absence of a pending request. The authoritative app-server MAY
keep multiple clients subscribed or cleanly replace an existing connection; a
displaced client SHALL be able to later reconnect to the same app-server and
thread.
When several clients remain subscribed, the app-server SHALL remain the sole
arbiter of the thread's one active turn, native steer and interrupt admission,
and pending server requests. The first valid server-request response accepted
by the app-server SHALL win, and its `serverRequest/resolved` event SHALL invalidate every
remaining Hub interaction for that request. The Radio lease governs only
Radio-local commands, events, and interactions. Client presence is not a
conflict, and neither client nor environment age creates one. The connected
app-server resolves thread, turn and request references from its current state;
provider authentication and signed-correlation validation still apply.

A valid correlated app-server rejection of an exact thread read or resume
SHALL fail that conversation without treating the healthy shared environment
session as unreachable. The retained thread reference and unresolved work
SHALL remain intact, and owner inspection or use SHALL report that task's
unavailability. Other conversations and new work in the same ready environment
SHALL remain usable. Transport loss, malformed responses and unverifiable
runtime identity SHALL retain their existing failure protections.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Resume the authoritative thread

```gherkin
Given a Radio thread has an accepted opaque Codex thread reference
When the owner posts the next turn
Then the Hub client uses the documented app-server resume operation through the exact authenticated environment session for that reference
And does not reconstruct agent context from Slack history
```

### AC-2: Native steering, interruption, and Radio cancellation

```gherkin
Given an exact turn generation is running
When the owner issues a typed steer or interrupt action or cancels that exact Radio job
Then the Hub client uses the accepted official steer or interrupt operation against that exact turn
And the Hub returns a typed applied refused stale unsupported interrupted or cancelled result
```

### AC-3: Missing required app-server capability

```gherkin
Given the selected app-server cannot prove a required Radio operation or transport at G1R
When compatibility is evaluated
Then G1R fails and production Radio remains blocked
And Spacesuit does not screen-scrape emulate use an SDK wrapper or privately implement the missing capability
```

### AC-4: Same-thread client admission and continuity
```gherkin
Given an official client is using an exact Codex thread
When Radio reads or resumes that thread without a prior client disconnect
Then Spacesuit does not block the connection because another client is present
And the app-server may keep both clients subscribed or cleanly replace an existing connection
And a displaced client can later reconnect and read or resume that same exact thread
And the app-server remains authoritative for one active turn and exact steer interrupt and server-request resolution
And no second app-server agent container or provider sidecar is created
And Spacesuit does not claim to enumerate evict exclude or prevent reconnect of official clients
```

### AC-5: Route-owner server-request response

```gherkin
Given a documented app-server request is pending for the exact active turn
When the exact route owner answers its Hub-authored signed Slack interaction
Then the Hub resolves the signed correlation to that request thread plan fence and expiry
And the Hub client returns only the normalized answer to that request through the exact environment session
And an inner approval that could widen outer authority is denied before forwarding

Given that request is available through Radio and another subscribed official client
When either surface supplies the first valid response accepted by the app-server
Then the app-server resolution is authoritative
And the Hub invalidates every remaining signed interaction for that exact request
And a later response cannot produce a second app-server effect

Given a qualified Default-mode task under default YOLO or explicit approval settings
When it asks a native structured question
Then the owner can answer the exact pending request and the agent consumes the answer in the same task
And opening or dismissing its form sends no answer
And explicit saved permission settings remain unchanged

Given requestUserInput is unqualified or malformed
When the app-server emits it
Then the exact turn fails visibly as unsupported without hanging or auto-answering
And this failure does not satisfy the required structured-question journey
```

### Active-turn asynchronous questions

Given a completed native assistant item with structured questions in the
current active turn, Radio SHALL offer each unanswered question independently
in Spacesuit with its actual options and a write-in answer. On explicit owner
submission, Radio SHALL validate the exact current thread, turn, item and
question index and send the native correlated user input within that turn.
Desktop SHALL show the accepted answer and both clients SHALL retire that
question. If two clients answer while it is open and Codex accepts both
messages, project each by native item identity in recorded order and retire
that question once. An exact delivery retry produces no additional user
message. Native answers from Desktop and terminal turns retire the matching
controls. Reconnect SHALL restore outstanding questions without reopening
resolved ones. A plain assistant message supplies no question authority.

### AC-6: Exact Codex status without runtime authority

```gherkin
Given an immutable provider attachment identifies one project environment generation app-server and Codex thread
When the owner requests status
Then the Hub invokes the documented Codex status operation through that environment's authenticated session
And presents the exact Codex status for that thread
And performs no Docker exec attach engine or Runtime Controller operation
And does not substitute Hub provider session Controller or enforcement health
```

### AC-7: Isolate rejected conversation recovery

```gherkin
Given a ready environment has a retained conversation and another usable conversation
When its authenticated app-server rejects reading or resuming the retained thread with a valid correlated error response
Then that conversation remains unavailable with its original reference and work preserved
And owner inspection or use reports its unavailability
And the environment and other conversations remain usable without replacing or reconstructing the missing thread
And transport loss or malformed responses retain the existing environment-session recovery protections
```

## Data requirements

- Inputs: compatibility record, plan, project, environment, stable app-server
  ID, positive environment generation, authenticated session identity, thread reference,
  turn generation, typed command, bounded content, and staged attachment refs.
- Outputs: accepted capability set, opaque thread/turn refs, typed driver
  events, exact terminal result, runtime/generated-schema provenance,
  transport kind, Radio writer-fence state, client-admission and continuity
  observations, and server-request resolution dispositions.
- Validation rules: the native Rust client runs in the Radio Hub; the
  app-server and all agent tools remain in the selected environment; the only
  additional environment-side component is the bounded authenticated session
  endpoint; raw app-server frames are never retained in Hub state or provider
  interfaces; one turn per thread and one fenced Radio writer hold the active
  Radio lease. That lease is not an official-client connection lock.

## Error handling

- Unsupported required capability or session transport blocks G1R. Runtime failure
  reports a typed terminal result and preserves the last accepted opaque
  thread reference and journal boundary.
- A forged, replayed, already-resolved, wrong-owner, or wrong-fence
  server-request answer returns `RAD_DRIVER_AUTHORITY`. An unaccepted
  `requestUserInput` returns `RAD_DRIVER_UNSUPPORTED`, ends the turn, and leaves
  any later owner message as a normal explicit new/resumed turn.
- A stale control target never applies to a later turn.
- A wrong destination, actual thread/turn/request, forged or expired signed
  correlation returns a typed conflict without dispatch. Cached project/runtime
  observations are not permissions and cannot redirect the authenticated endpoint.
  Client age, environment age, connection or reconnect is not a conflict.
- Cancelling an undispatched Radio job requires no driver operation. Cancelling
  an active Radio job uses the same accepted upstream interrupt operation and
  records a distinct Radio job outcome; Spacesuit never invents a second
  cancellation method.

## Edge cases to test

1. While a turn runs, ordinary owner text steers that exact generation. Explicitly queued text enters the shared Codex pending list. At idle, ordinary text starts the next turn.
2. Generated app-server schema and runtime versions or digests disagree.
3. Hub client or environment session crashes after turn acceptance but before first progress event.
4. A second client connects while the first remains attached; the app-server
   keeps both subscribed or cleanly displaces one, and any displaced client
   later reconnects to the exact thread.
5. App-server emits request-user-input without an accepted capability, model
   text forges an action ID, or an interaction response exceeds the frozen plan.
6. Two subscribed clients answer one pending request; only the first response
   accepted by the app-server has an effect, and the later response is stale.

## Observability evidence

- Logs: `error.code` (the existing typed error's `code` field) from the existing Radio result and sanitized session/fence agreement verdicts.
- Metrics: `app_server_count` and `raw_frame_leak_count` come from the required process inventory and retention/projection scan.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- Exact runtime/generated-schema digests, capability/transport corpus digest,
  single-environment/app-server process proof, session authentication and
  operation-set probes, Hub-client/app-server placement, absence of direct
  Docker exec/attach, Radio thread/fence/server-request traces, client-admission
  and continuity observations, first-response dispositions, control-target
  results, and raw-frame retention/
  projection scans.

## Open questions

- None; the exact official app-server surface is selected only by accepted
  G1R evidence.
