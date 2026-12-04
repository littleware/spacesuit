---
id: FR-RADIO-006-DELIVERY
aliases: []
type: fr
title: Deliver ordered idempotent recoverable conversations
status: active
module: radio
owners: ['@emyhrer']
priority: must
risk: high
created: '2026-08-14'
updated: '2026-10-27'
derived_from: [HLR-PLATFORM-005, HLR-PLATFORM-007]
depends_on: [FR-RADIO-001-BINDING]
applies_nfr: [NFR-PLATFORM-REL-001, NFR-PLATFORM-REL-003]
---

# FR-RADIO-006-DELIVERY: Deliver ordered idempotent recoverable conversations

## Requirement statement

Radio SHALL persist adapter-private ingress before provider acknowledgement,
complete attachment acquisition and normalization before authorization or
dispatch, preserve FIFO ordering independently for every immutable provider
attachment and Codex thread, use stable idempotency identities through Hub and
environment-session dispatch, bound every route queue and retry, isolate
simultaneous routes across projects and environments, and recover visibly from
provider, Hub, environment session, app-server, environment, and installation
interruptions without claiming exactly-once provider delivery or silently
losing a final result or pending native server request.

The durable writer lease SHALL govern only Radio-local commands, events, and
interactions. An official-client connection, disconnect, displacement, or
reconnect SHALL NOT be a Radio delivery conflict or require Spacesuit
coordination. When the app-server keeps several clients subscribed, they SHALL
observe its authoritative thread events. For one pending server request, the
first valid response accepted by the app-server SHALL win; its
`serverRequest/resolved` event SHALL invalidate every remaining Radio
interaction, and a repeated or late
response SHALL cause no second agent effect. If the app-server cleanly displaces
a client, that client SHALL be able to later reconnect to the same authoritative
thread.

## Scenarios / acceptance criteria (source of truth)

### AC-1: Duplicate and reordered provider events

```gherkin
Given Slack retries or reorders original message envelopes
When Radio ingests them
Then one durable provider-event key maps through one immutable provider attachment to one Radio job and at most one later driver command and agent-side effect
And eligible commands dispatch in provider conversation order without blocking or crossing another route
```

### AC-2: Crash reconciliation

```gherkin
Given the Radio Hub or exact environment session crashes after persistence acknowledgement dispatch or outbound post
When it restarts
Then the Hub reconciles the durable route Radio writer fence and actual driver job outcome before any retry
And differing cached runtime observations do not prevent connection or new commands
And it never creates a second Codex turn for the same command
```

### AC-3: Offline expiry and final delivery

```gherkin
Given the Hub installation was offline or Slack was unavailable
When contact returns
Then unambiguous commands within their configured TTL may resume in order
And expired or unrecoverable commands and undelivered final results remain visibly terminal or pending rather than disappearing
```

### AC-4: Continuous catch-up

A recoverable backlog of any size SHALL make durable forward progress in
bounded steps across Hub restarts. Newly received owner input and recovered
input SHALL execute in provider order with duplicate suppression. A pacing or
page budget SHALL yield an incomplete result. Only an actual loss of evidence
may mark history unavailable. Confirmed native delivery SHALL be compactable
without losing an outstanding obligation or duplicating a completed effect.

## Data requirements

- Inputs: stable Radio job ID, provider delivery ID, logical message ID and
  timestamp, content digest, ingress digest, durable ingress ID, optional later
  command ID, provider attachment and
  action-specific target state, idempotency key, expected thread generation,
  Radio lease, optional pending-request/signed-correlation state, TTL, delivery
  receipt, and history watermark.
- Outputs: durable job state transition among received, ingress-persisted,
  attachment-pending, normalized, authorized, queued, dispatched, running,
  cancel-requested, succeeded, failed, interrupted, cancelled, and expired;
  separate presentation delivery state among delivery-pending, delivered, and
  delivery-failed; coalesced provider updates and explicit reconciliation
  uncertainty.
- Validation rules: state, content spool, and attachment staging are separate;
  payload bodies are user data rather than logs/evidence; one atomic Radio lease
  guards each Codex thread; each provider attachment admits at most 100 queued jobs and 512 MiB
  of spool content. A job older than 24 hours is never newly dispatched;
  ingress and staging content have a 24-hour hard bound, and pending outbound
  content has a seven-day hard bound. Limits fail with explicit backpressure.

## Error handling

- Retry only idempotent provider posts or Hub/environment-session/app-server calls with the same
  key. A changed payload under the same command ID, wrong actual thread/turn,
  provider attachment or journal fence is a hard conflict. Cached runtime
  observations are not part of connected-client permission.
- Attachment acquisition and queued work remain inspectable and cancellable by
-  stable job ID through explicitly labeled Radio diagnostics even when no
  driver command exists. The exact Codex `status` action is never replaced by
  Radio queue or transport health. Failures remain visible immediately. Successful internal
  acceptance, acquisition, and queue transitions do not produce ordinary
  Slack transcript messages.
- Provider post uncertainty may yield duplicate presentation, never duplicate
  agent work. Every repeated presentation retains its stable presentation and
  Radio job IDs, and includes the stable command ID only when one exists.
- A pending app-server request, Hub-authored interactive presentation,
  signed opaque correlation, and response disposition recover as one unit. A
  repeated, expired, stale-fence, or already-consumed interaction cannot send a
  second response.

## Edge cases to test

1. Crash at every persist/ack/attachment-stage/normalize/dispatch/post boundary.
2. Provider retention gap, clock skew, and days-old queued prompt.
3. Cancel races with queued and running commands.
4. One route's bounded spool is full while another route continues and a final result is pending.
5. Crash before and after presenting or resolving an approval/question request.
6. A second client connects while the first remains attached; both receive the
   same thread events or one is cleanly displaced and later reconnects.
7. Two subscribed clients race to resolve one blocking server request. Its
   first accepted response resolves that request. For an asynchronous
   question, retain every distinct accepted user message in native order.
   Redelivery of an already accepted input keeps its original disposition.

## Observability evidence

- Logs: `error.code` (the existing typed error's `code` field) from typed Radio failures and sanitized state-transition/delivery outcomes.
- Metrics: `duplicate_dispatch_count` is the replay test's dispatch count beyond the single authorized dispatch; `spool_high_water_bytes` is the bounded spool measurement.
  These are measurements derived by the existing tests and qualification
  records; no production telemetry exporter is required.

- State-machine replay, unique-key database constraints, per-route and per-thread ordering
  and pending-request trace, Radio-lease state, client-admission and continuity
  observations, first-response and signed-correlation single-use results, crash
  matrix, queue/spool high-water records, and delivery receipts.

## Open questions

- None.
