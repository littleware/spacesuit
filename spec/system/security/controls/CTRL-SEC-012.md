---
id: CTRL-SEC-012
aliases: []
type: security-control
title: Bounded and Hub-authoritative Radio delivery
status: draft
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-08-30'
satisfies_nfrs: [NFR-PLATFORM-PRIV-002, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003]
compliance: []
scope: system
---

# CTRL-SEC-012: Bounded and Hub-authoritative Radio delivery

## Control intent

Prevent provider retries, reordering, outages, files, backlogs, route changes,
environment replacement, or component failures from causing duplicate work,
cross-route delivery, uncertain-turn replay, silent loss, unbounded retention,
attachment escape, or false claims about execution.

## Implementation guidance

- Assign stable installation, project, environment, environment-generation,
  app-server-generation, Codex-thread, provider-attachment, provider-delivery,
  logical-message, durable-ingress, command, active-turn, attachment, and
  response identities. Persist the immutable message body, route identity,
  attachment intents, and ingress disposition before a live Socket
  acknowledgement. Acquire, verify, and stage attachment bytes asynchronously
  before normalization or command creation.
- Treat provider ingestion as at least once and Hub dispatch as idempotent for
  the exact route. Serialize Radio commands under one fenced Radio-local
  writer lease per Codex thread and never claim end-to-end exactly-once
  delivery or cross-client connection exclusion.
- Define bounded queue item/byte/age, reorder-window, retry/backoff, provider
  acknowledgement, consumer-stall, attachment count/byte/type, staged-content,
  output, and retention limits. Reject or expire visibly at each limit.
- Represent ingress-persisted, attachment-pending, normalized, queued,
  dispatched, delivered, failed, expired, cancelled, uncertain, and
  reconciliation-required states explicitly. A provider-post
  timeout after local completion retries only the projection, never the Codex
  action.
- Reconcile reconnect and offline backlog against the immutable Hub route,
  Radio lease, event age/cursor, project, environment identity and generation, plan
  fingerprint, app-server identity and generation, Codex thread, active turn,
  Radio writer fence, restricted session, and pending interaction. Slack history
  never supplies missing execution truth.
- Permit any supported client to connect without first disconnecting another
  client or consulting a Spacesuit presence gate. Accept upstream coexistence
  or clean displacement, and let a displaced client reconnect to the exact
  authoritative thread. App-server turn and pending-request state plus exact
  route, generation, turn, request, and Radio-fence correlations determine
  operation admission; ambiguity never permits replay.
- Validate post-ack inbound attachment provider identity, authorization, stable source,
  declared and observed type, count, size, digest, target claim, destination,
  lifetime, and exact owned cleanup before environment delivery. For outbound
  results, enumerate only direct children through the fixed system-owned
  per-job result-drop root handle, reopen and hash a stable regular owned file,
  enforce frozen count/per-file/aggregate bounds, and publish only to the bound
  thread. Never follow traversal, ambiguous case, unsafe link/reparse,
  nested-path, changed-source, or partial-publication semantics. Accepted
  inbound archives remain opaque and are never automatically expanded.
- Apply backpressure and explicit scoped failure on Slack outage/rate limit,
  network loss, host sleep, Hub restart, full spool, restricted-session or app-
  server transport loss, environment unavailability, or enforcement loss.
  Hub failure affects Radio only; failure of one environment session affects
  only its routes; failure of the separately optional Runtime Controller blocks
  only observe/retained-stop for locally registered environments and restart
  for default-allow environments, and
  does not stop the Hub, running environments, app-server threads, or official
  Codex clients.
- Recover replaced compute only as the same stable environment over retained
  workspace and complete Codex storage, advance its environment generation,
  authenticate a fresh restricted session, and resume the exact upstream Codex
  thread. If a turn may have started before failure, record it as uncertain and
  never automatically replay it. Provider retry may repeat only a projection,
  never the uncertain or completed Codex action.
- On disablement, stop new Hub ingest/dispatch, reconcile or explicitly expire
  retained work, close Hub provider and environment sessions without deleting
  the canonical app-server thread, release Radio writer leases, and delete only exact
  owned ephemeral content under declared retention. Disabling Radio neither
  invokes nor stops the optional Runtime Controller or any environment.

## Verification

- Execute `TC-SEC-RADIO-003` with duplicate/replay/reorder/edit/delete,
  acknowledgement-loss, delayed large files, post-ack acquisition failure,
  reconnect, provider outage and rate limit, host sleep, Hub crash at every
  ingress/staging/normalization persistence boundary, Radio-lease takeover, full
  spool, expiry, environment-session and app-server transport loss,
  environment/app-server generation change, thread/plan change, new-client
  admission while another is connected, upstream displacement, exact-thread
  reconnect, disablement, and repeated recovery.
- Independently crash or remove the Hub, one environment session, one agent
  environment, and the optional Runtime Controller. Verify the declared blast
  radius, same-environment retained-volume recovery, exact-thread resumption,
  stale-generation rejection, and zero automatic replay of an uncertain turn.
- Exercise attachment count/size/type/digest/source-change/path/case/link/
  expansion/lifetime limits and verify zero partial or unauthorized
  environment delivery.
- Assert each accepted item has one route-scoped command identity and one
  inspectable terminal or reconciliation-required state, with zero duplicate
  dispatch or cross-route delivery across the retained recovery matrix.

## Evidence

- Redacted route/event/command correlations, environment and app-server
  generation transitions, durable Hub state transitions, ordering and Radio lease
  records, retry/backoff and rate-limit outcomes, queue and retention
  accounting, byte-size/media-class facts, integrity pass/fail results from a
  private oracle, per-evidence-run keyed pseudonyms, component-specific fault-
  injection points and blast-radius results, dispatch counts, exact-thread
  recovery decisions, cleanup receipts, and explicit uncertainty reports. Logs
  and exported evidence contain no raw provider IDs, content/attachment
  digests, filenames, or user bytes.
