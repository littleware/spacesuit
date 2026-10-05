---
id: NFR-PLATFORM-REL-003
aliases: []
type: nfr
title: Deliver Radio messages with bounded recoverable semantics
status: draft
category: reliability
module: platform
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-09-01'
derived_from: [HLR-PLATFORM-005, HLR-PLATFORM-007]
applies_to:
  modules: [host-control, projections, codex, environment, radio]
  interfaces: [IFC-HOST-CONTROL-OPERATIONS-001, IFC-PROJECTIONS-MATERIALIZATION-001, IFC-RADIO-AGENT-DRIVER-001, IFC-RADIO-PROVIDER-001, IFC-ENVIRONMENT-RADIO-SESSION-001]
compliance: []
---

# NFR-PLATFORM-REL-003: Deliver Radio messages with bounded recoverable semantics

## Requirement statement

The system SHALL provide at-least-once Slack event ingestion with idempotent
internal command dispatch, preserve per-provider-attachment and per-thread
order, acknowledge an event
only after its identity, original message bytes, and attachment-intent metadata
plus one stable Radio job ID are durably accepted, complete asynchronous attachment staging before
normalization or dispatch, and prevent a retry or Hub restart from
starting the same Codex turn twice.

Radio SHALL use bounded queues, attachment staging, retries, rate-limit
handling, and reconnect reconciliation. It SHALL expose ingress-persisted,
attachment-pending, normalized, accepted, queued, dispatched, running,
cancel-requested, interrupted, cancelled, delivered, failed, expired, and
delivery-unknown states
without claiming exactly-once provider delivery or silently losing a final
result.

CLI, Desktop, Remote, and Radio SHALL be able to connect to the same
authoritative app-server and exact thread without a prior-client disconnect.
Spacesuit SHALL NOT block a new connection based on client presence. Upstream
MAY keep clients connected concurrently or cleanly displace an earlier
connection; a displaced client SHALL be able to later reconnect to the exact
thread without replay. The app-server SHALL own its single active turn, event
fan-out for connected subscribers, and first-response resolution for pending
requests.
Radio-local writer fencing SHALL order only Radio-originated work.

## Applicability and scope

The durable ingestion, command dispatch, queue, FIFO and final-response delivery
clauses apply to ordinary Radio remote-control work. Optional provider-owned
collaboration instead uses FR-RADIO-012-COLLABORATION: provider post confirmation,
explicit reads, bounded typed failures and no automatic replay of possibly
submitted writes or possibly accepted native tool-output input. It does not
inherit a recipient delivery queue. Provider, notification and answer outcomes
are separate; bounded idempotent retirement reconciliation retains its progress.
The shared
client-access, uncertainty, rate-limit, retention and bounded-resource duties
still apply; this exception changes no ordinary Radio guarantee.

- Applies to Socket Mode envelopes, Web API requests, driver commands, streamed
  progress, final responses, attachments, Hub/session failure, driver
  failure, provider disconnect, duplicate delivery, reordering, rate limiting,
  host sleep/wake, and local restart.
- Applies to one owner, any bounded number of exact project/environment/thread/
  provider-attachment routes, and one active Radio writer lease per thread. A
  new Radio turn cannot overlap that thread's active generation, and the
  app-server rejects or exposes an active-turn or pending-request conflict
  independently of client origin.
- Does not guarantee Radio work while the Hub, selected environment, private
  session, or required provider is unavailable. It does not guarantee recovery of messages
  no longer available under Slack retention or supported history access.

## Verification approach (mandatory)

- Acceptance: G8R injects duplicate and out-of-order events, Socket Mode
  reconnects, Web API rate limits, process termination at each durable state,
  host sleep/wake, and environment loss while observing one ordered outcome.
- Integration: persist event identity, original message bytes, and attachment
  intents plus a stable job ID before a live acknowledgement; create command
  identity only after a complete normalized authorized envelope; replay the
  spool after restart; and reconcile
  from a stored provider watermark where supported. Large attachment download
  latency cannot delay the live acknowledgement, and a post-ack acquisition
  failure cannot dispatch a partial message.
- Unit/static analysis: exhaustively test queue bounds, Radio-lease generations,
  deduplication keys, state transitions, retry classes, expiry, backpressure,
  terminal delivery rendering, uncoordinated client connection, upstream
  coexistence or displacement, exact-thread reconnect, upstream-observed turns,
  event fan-out, and first-response request resolution.
- Runtime guardrails: apply bounded exponential backoff with jitter, honor
  provider retry guidance, throttle message updates, and stop admission before
  local storage or queue bounds are exceeded.

## Evidence

- Evidence-scoped keyed provider/route/job/command pseudonyms,
  turn-generation, and terminal-delivery metadata showing one internal dispatch
  for every duplicated test event without raw IDs or user-content digests.
- Crash-point replay and reconciliation records with explicit gap and
  delivery-unknown outcomes.
- Queue, spool, staging, retry, rate-limit, and update-throttle measurements at
  their configured limits.
- Zero silent final-result loss and zero overlapping active Radio writer lease
  in the G8R and release reliability suites; cross-client results prove one
  authoritative thread and active turn with no duplicate dispatch or replay.

## Notes

- Content-bearing Radio spool records are private user data, not Hub or Controller
  logs, diagnostics, telemetry, or evidence.
- Slack-native notification presentation depends on Slack and user settings;
  Spacesuit guarantees only the recorded provider-post outcome.
