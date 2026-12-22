---
id: TC-INT-RADIO-001
aliases: []
type: testcase
title: Recover one ordered Radio thread across failures
status: draft
module: radio
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-09-24'
level: integration
verifies: [FR-RADIO-002-SLACK-SOCKET, FR-RADIO-004-AGENT-DRIVER, FR-RADIO-006-DELIVERY, FR-RADIO-007-LIFECYCLE, NFR-PLATFORM-REL-003]
spec_refs: [SPEC-RADIO-001-CORE, SPEC-RADIO-002-SLACK]
use_case_refs: [UC-RADIO-001]
automated_by: []
---

# TC-INT-RADIO-001: Recover one ordered Radio thread across failures

### Bounded reply recovery and durable throttling

Capture the inclusive oldest and latest on every provider page. Supply older
and newer sentinels, lose the connection during a walk and send a live prompt.
Verify once-only native order, the resumed checkpoint and the original ceiling.
Inject HTTP 429 with Retry-After, restart, and attempt another reply read in a
sibling chat sharing the quota. Require zero wire requests before expiry and
successful recovery afterwards. Verify an unaffected method can progress.
Compare with real Slack and Desktop on a disposable installed task.

## Preconditions

- A fake provider and fake driver implement the published contracts with
  controllable retry, reorder, loss, rate-limit, crash, and stale-Radio-lease
  points.
- Provider-history, Hub-admin, environment-session/app-server, and Runtime
  Controller I/O spies can independently block and count calls.
- One live Slack installation and accepted official Codex
  runtime/generated-schema tuple are available for a non-simulated conformance
  pass.

## Steps

1. Inject a failure before and after every ingress persist, provider
   acknowledgement, attachment download/stage/normalize boundary, Hub
   dispatch, driver acceptance, terminal result, and provider post. Hold one
   large file acquisition beyond the live Socket acknowledgement deadline.
2. Duplicate and reorder provider envelopes and driver events while queuing
   later turns and issuing a control action against the current generation.
   Deliver the same logical Slack message once through Socket Mode and once
   through history reconciliation with distinct delivery-event IDs.
3. Restart the provider connection, Hub, optional Runtime Controller,
   environment, and host independently;
   rotate the Socket Mode URL and lose the provider connection beyond its
   retry window.
   Also lose app-server stdio, lose the authenticated WebSocket, and crash
   before and after a Radio-local lease transition.
   Keep one official client attached and connect Radio to the same exact thread
   without a prior disconnect or quiescence check. Exercise the outcome supplied
   by the accepted upstream app-server and use the fake app-server to exercise
   the alternative: co-subscription, or clean displacement followed by exact-
   thread reconnect on the same app-server process. During co-subscription, race turn
   input and exact controls while proving one active turn, then race two valid
   responses to one pending request and verify only the first app-server-
   accepted response has an effect. Separately change app-server process and
   environment observations in both directions; authenticated reconnect and
   useful commands must succeed without counter synchronization. Exercise wrong thread, stale turn or request,
   stale Radio fence, and stale signed correlation.
   Crash before and after persisting, presenting, and resolving a native server
   request, then replay its Slack interaction after restart.
4. Reconcile recoverable history, inject an unfillable retention gap, expire a
   queued command, fill the bounded spool, and rate-limit final presentation.
5. Repeat the critical corpus against live Slack and the accepted official
   app-server in Radio-only stdio and Remote-enabled WebSocket modes on every
   supported host cell.
6. Block provider, agent-session/app-server, and Controller I/O one at a time
   while issuing bounded Hub status and route administration. Mark an exact
   environment unavailable, wait for its worker to quiesce, and prove no later
   route work occurs. Leave Socket Mode connected for one registered retained
   but unavailable environment with no pushed event, and prove history reads
   occur only after an injected reconnect/gap, not as an idle work poll. Remove
   the last environment and lifecycle profile, prove Socket Mode remains
   available while history and all local downstream call counts stay zero, then
   relaunch and exact-register/revalidate one route.

## Expected results

- Lose a start/continuation acknowledgement after the native turn is accepted,
  leaving a durable command ID and thread but no saved turn reference. Recover
  only the unique turn whose user message contains that exact client ID; prove
  active continuation, completed/failed delivery, result-file recovery and no
  second dispatch. Repeat recovery after persisting acceptance and terminal
  delivery. Missing, ambiguous, malformed, different-command and wrong-thread
  evidence cannot settle the job. Ordinary external-client work stays separate.

- Disconnect Radio while its exact retained turn completes or fails. Return
  the terminal text/error in the first read, resume response, or confirming
  read and prove normal durable final/failure delivery, correct job outcome,
  no uncertain-interruption substitution and no duplicate delivery on another
  recovery. Include the namespace-denial message from issue 113 as synthetic
  error text. Repeat across a current authenticated runtime observation change.
  A different turn's result cannot settle the retained job. A proven still-
  active turn continues across those reconnects without `turn/start` or
  `turn/interrupt`; superseded pending interactions cannot authorize a reply.
  Missing terminal/active proof remains visibly uncertain without replay.
  Include refreshed plan and driver-compatibility observations on the verified
  same route: the proven dispatched turn remains observable and its terminal
  result is delivered. Queued and attachment-pending work continues under
  current effective permissions without requiring cached plan, compatibility
  or lifecycle observations to match. Uncertain dispatched work is not replayed.

- On a ready shared environment, make a retained thread read/resume return a
  valid correlated upstream rejection while another task remains usable.
  Preserve its reference, queued/uncertain work and existing error code; prove
  visible task unavailability, a successful other/new conversation and no
  environment-unavailable transition. Repeat after Hub recovery. Never create
  a replacement thread or recover content from provider history. Include wrong
  response IDs, malformed errors, transport closure and initialization failure
  to prove that only the exact valid conversation rejection receives this scope.

- One provider event creates at most one agent-side turn, one Codex thread holds
  one active Radio lease, and ordinary turns dispatch in provider order.
- One logical message creates at most one turn even when live delivery and
  history reconciliation use different envelope identities.
- Live acknowledgement follows durable ingress within the provider deadline
  and does not wait for file bytes; attachment failure or restart cannot cause
  partial or duplicate normalization and dispatch. The immediate receipt,
  pending acquisition, visible failure, and cancellation retain one stable job
  ID even when no driver command is created.
- Retry reuses stable IDs; the connected app-server resolves actual control targets;
  ambiguous gaps and expired work stop visibly rather than execute.
- Provider presentation may be duplicated, but agent work is not; pending
  final delivery remains durable and visible until terminal disposition.
- Restart preserves the authoritative app-server thread reference and local
  journal boundary and never reconstructs either from Slack history. Recovery
  starts no second app-server, agent container, or sidecar.
- Pending server-request recovery preserves one signed correlation and one
  response disposition. A replay, wrong fence, or already-resolved request
  never reaches app-server, and an unaccepted `requestUserInput` never hangs.
- A new client is never blocked by Spacesuit because another is connected.
  Upstream co-subscription preserves common authoritative thread events and one
  active turn; clean displacement permits exact-thread reconnect on the same
  process. The first accepted pending-request response wins, and every later
  response is stale. Radio does not enumerate, evict, exclude, or prevent
  reconnection by official clients.
- Hub administration remains bounded while each live external I/O boundary is
  stalled. Stop does not mutate compute until exact-route unavailability is
  durable and its worker is quiescent. An unavailable retained environment
  produces zero idle provider-history/environment-session/app-server/Controller
  calls, but its push connection can receive an inspect request or an eligible
  default-allow restart request.
  With no registered environment/profile, provider ingress stays available
  while history and all local downstream calls remain zero. An admitted
  lifecycle operation may finish after fencing; exact relaunch revalidation is
  the only transition that resumes route work.

## Test data

- Deterministic fault schedule, event/command/event IDs, TTL and clock-skew
  fixtures, history watermarks, rate-limit responses, and process kill matrix.

## Evidence / observability

- State-machine journal replay, unique-key results, FIFO trace, Radio lease
  fencing and client-admission, displacement/reconnect, and active-turn
  observations, app-server transport/process identity, first-response server-
  request and signed
  interaction dispositions, provider/app-server-client receipts, spool bounds, live
  conformance capture, and a count proving no duplicated
  agent effect, plus admin-latency, state-revision/quiescence, provider-history,
  session/app-server, and Controller call-count evidence.
