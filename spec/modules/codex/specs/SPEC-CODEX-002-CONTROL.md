---
id: SPEC-CODEX-002-CONTROL
aliases: []
type: spec
title: Radio Hub app-server driver and uncoordinated official-client attachment
status: draft
module: codex
owners: ['@emyhrer']
created: '2026-08-14'
updated: '2026-10-27'
implements: [FR-CODEX-006-CONTROL, FR-RADIO-004-AGENT-DRIVER, NFR-PLATFORM-REL-003, NFR-PLATFORM-SEC-003]
interfaces:
  provides: [IFC-RADIO-AGENT-DRIVER-001]
  consumes: [IFC-CODEX-SESSION-001, IFC-CONFIGURATION-POLICY-PLAN-001, IFC-ENVIRONMENT-RADIO-SESSION-001]
related_adrs: [ADR-012, ADR-013, ADR-016, ADR-022]
---

# SPEC-CODEX-002-CONTROL: Radio Hub app-server driver and uncoordinated official-client attachment

## Overview

This specification defines the native Rust Codex client in the installation-
scoped unprivileged Radio Hub, its private authenticated path through each
selected environment session to the existing official app-server, and its
independent attachment alongside the official full-fidelity Remote TUI and
Codex Desktop's source-qualified SSH/proxy path without a Spacesuit disconnect
ceremony or client-presence gate.
The client consumes only a G1R-accepted, documented app-server surface
generated from the exact pinned official Codex binary and maps normalized
Radio commands, server requests, and events without exposing upstream JSON-RPC
objects to the Radio core.

## Public interfaces

- Implements the Codex side of `IFC-RADIO-AGENT-DRIVER-001` and consumes the
  accepted release, app-server, thread, transport, and authoritative
  turn/request facts in
  `IFC-CODEX-SESSION-001`, the restricted route in
  `IFC-ENVIRONMENT-RADIO-SESSION-001`, and the immutable plan fingerprint.
- Exposes no general protocol proxy, terminal, host command, Python or TypeScript SDK,
  raw-frame stream, or general app-server escape hatch.

## Detailed behavior

The optional WP-022 consumer uses interface v7's auxiliary v2 records for bounded
native readiness/completion observations, metadata-only native task pages and
skill refresh. It works independently of Slack control attachments. The Hub
validates the actual successful canonical helper execution and a fresh current
challenge before a communication call. A late subscriber can challenge repeated
readiness and then authenticate completion. Reconnect discards pending
authorization contexts; historical completions do not replay writes.

Existing ordinary Radio command/event/binding records and consumers remain
unchanged. Collaboration uses empty-input turn/start toolOutput for a bounded
reference-only inbox event on the existing eligible task, never a user prompt.
It overrides no native settings, approvals or owner work. Active/approval-waiting
input queues through stock behavior; idle input may start work. Archive/delete
events and exact metadata checks support discussion retirement. Unloaded or
unavailable state alone cannot establish deletion. Unsupported auxiliary capabilities
fail that optional path visibly while supported native clients remain usable.


1. At G1R, identify one exact official Codex runtime version/digest and
   matching generated app-server schema digest in the reference cell. Prove
   direct start, resume, progress, final result, native steer, active-turn
   interrupt, stdio/no-listener behavior, and ordered same-thread reuse.
   Documentation claims alone do not accept a tuple.
2. Run the native Rust client only in the Radio Hub and exactly one official
   app-server inside each selected managed environment. The Hub has no engine
   endpoint, runtime-management credential, project workspace mount, or
   Runtime Controller authority. The app-server, environment-session endpoint,
   Codex runtime, and every model-generated tool remain in the environment; no
   Python or TypeScript SDK participates.
3. The Hub reaches the existing app-server only through the exact private
   authenticated environment session. Its connected-client authority follows
   FR-CODEX-005-TRANSPORT; cached lifecycle observations add no permission gate.
   That endpoint exposes
   documented app-server frames plus bounded attachment/result operations and
   no general shell, forwarding, lifecycle, provider credential, or runtime
   credential. Official `codex --remote` independently uses its authenticated
   host-loopback WebSocket path, while Desktop reaches the same environment
   socket through key-authenticated SSH and the official `codex app-server
   proxy`, with source-qualified second-server bootstrap suppressed. All bind
   the same exact Codex thread.
4. Start creates a new authoritative app-server thread without requiring an
   invented thread ref. Resume uses the exact stored thread ref. App-server
   thread state and the local Spacesuit journal are authoritative; Slack
   history never reconstructs either one. Disagreement blocks dispatch for
   explicit reconciliation.
5. Hold one current Radio-local fence for Radio-originated work and one active
   turn per thread. Ordinary
   later turns remain in Radio FIFO until terminal state. Steer and interrupt
   invoke only the accepted app-server method against the current opaque turn
   ref and generation. Radio cancels a queued job locally or uses that same
   interrupt method for the exact active job; the driver exposes no separate
   cancel operation.
6. Allow the native CLI, Codex Desktop, Codex Remote, and Radio to connect to
   the same app-server and thread without Spacesuit coordination, a prior
   disconnect, or a handoff ceremony. Do not track client presence or use it as
   an admission input. Upstream may keep clients connected concurrently or
   cleanly displace an existing client; reconnect a displaced client to the
   exact authoritative thread. Documented app-server state and methods
   arbitrate active turns, pending server requests, and stale controls. No
   direction creates a second app-server, agent container, or sidecar.
7. Translate only normalized driver commands and events. The native Rust client
   parses documented app-server JSON-RPC using generated types, but does not
   expose, serialize into public contracts, persist, log, replay, forward, or
   rewrite raw frames. It does not inject keystrokes or drive a TUI/PTY.
8. Accept only Hub-staged immutable read-only attachment descriptors already
   transferred through the exact environment session.
   Never resolve provider URLs, Slack credentials, host paths, or arbitrary
   export requests.
9. Map ordinary terminal output as a final result and never infer an approval
   or typed question state from natural-language text. A final response may ask
   for information; the owner's next ordinary message is a later resumed turn.
For an asynchronous assistant question, observe the completed native structured
item and its exact index in the active turn, including on history recovery.
Qualify the installed Desktop correlated user-input format and send it through
`turn/steer` with the exact expected turn and command identity. Re-read the
active turn before dispatch and consume authoritative native user items for
cross-client resolution. Keep ordinary conversation text and blocking request
responses on their respective native paths.

10. Preserve documented native app-server requests as normalized pending
    request events. For an inner approval, the Hub creates the only
    eligible Slack Block Kit actions with a signed opaque correlation bound to
    the provider tuple, bound owner, thread, turn, request, plan fingerprint,
    Radio fence, and expiry. Return an owner decision only to that exact current
    request. Before forwarding approval, revalidate that it cannot add outer
    configuration, capabilities, lifecycle, host, destructive, or other
    authority beyond the frozen plan; otherwise return a visible denial. Model
    text, model-authored UI, ordinary Slack text, stale/replayed interactions,
    and unbound principals cannot answer a server request.
11. Qualify native `item/tool/requestUserInput` in Default collaboration mode,
    including its request/response schema, actual feature availability, reconnect
    and failure behavior. Use the managed configuration's default-enabled
    `features.default_mode_request_user_input`, preserving explicit values.
    Already-loaded upstream threads may require ordinary environment relaunch
    to adopt changed configuration; do not force client eviction or report an
    ignored override as effective. Preserve text, labels, descriptions and
    `isOther` through the versioned question details. Reject malformed and secret
    questions. The Hub renders a signed modal and returns only the exact owner's
    validated answer to the still-pending request once. Opening or dismissing
    the form sends no response. An unqualified request ends the exact turn with
    `RAD_DRIVER_UNSUPPORTED`, without an empty answer. That failure is a safety
    disposition, not successful question qualification. A pending request is
    answerable only through its exact current route; client presence does not
    transfer request ownership. New tasks honor effective configured approvals
    and permissions, defaulting to YOLO; resume preserves the task's own choices.
12. Preserve stable command/idempotency identity, project/environment/session/
    app-server identities and generations, expected thread generation, Radio
    fence, and exact terminal outcome across retries. Reconcile uncertain
    upstream state before any repeated call and never automatically replay an
    uncertain turn.
13. If any required operation is absent, unstable under the frozen corpus, or
   accessible only through an unaccepted private/experimental surface, fail
   G1R and block production Radio rather than degrade or emulate it.

## Data contracts

- Compatibility and transport tuple, route/environment/session/app-server
  identities and generations, opaque thread/turn refs, Radio fence, commands,
  events, controls, attachments, and terminal results are
  frozen by the Radio driver IFC.
- Generated upstream types and raw JSON-RPC messages are Hub-client/session-
  private transient values and cannot enter durable Radio state or public
  Spacesuit interfaces.

## Error handling

- Stable `RAD_DRIVER_*` errors distinguish incompatible runtime/schema tuple,
  thread failure, stale target, unsupported capability, idempotency conflict,
  server-request authority rejection, outer enforcement loss,
  and terminal upstream failure.
- The app-server resolves actual thread, turn and request references. Client or
  environment age and lifecycle-observation differences do not reject a command
  on an authenticated connection. An uncertain retry cannot create a second turn.

## Failure modes and recovery

- Hub or session failure after upstream acceptance, lost event stream,
  environment/app-server replacement, runtime/schema mismatch, journal/thread
  disagreement, and uncertain cross-surface control require reconciliation
  through the connected app-server and stored thread reference. Cached lifecycle
  generations do not authorize or block further dispatch. Replacement compute
  for the same environment uses retained workspace and complete Codex storage;
  an uncertain active turn is reported and never automatically replayed.

## Security considerations

- The outer environment policy remains the security boundary. Codex retains
  full control only inside it. The Hub has provider/routing authority but no
  engine, runtime-management, project-mount, or outer-plan authority; the environment
  session has neither provider nor runtime authority; and the separately
  optional Runtime Controller is not part of app-server control. A native
  inner approval is scoped to authority already present in the unchanged plan.

## Observability

- Record runtime/schema versions and digests, Hub/session transport kind,
  project/environment/session/app-server identities and generations,
  normalized command/event kinds, opaque-ref digests, Radio-fence/client-attachment/
  server-request dispositions, and terminal status.
  Exclude raw refs, prompt/output bodies, attachment bytes, JSON-RPC frames,
  and uncontrolled stdout.

## Test hooks

- Exact-version app-server fake, generated-schema fixture, authenticated
  session and capability toggles, ordered event fixture, opaque-ref sentinels, crash and
  pending-request injection, signed-interaction forgery/replay, outer-plan
  approval denial, capability-gated request-user-input, stale
  generations/Radio fences, uncoordinated client attachment, upstream client
  coexistence/displacement, exact-thread reconnect journeys, and live accepted app-server
  corpus.
